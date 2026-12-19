// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use arkanalyzer::{ModuleBuildOptions, Scene};
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::dfx::statistics::current_rss_peak_bytes;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use arkanalyzer_measure::page_alloc;

#[cfg(unix)]
#[global_allocator]
static GLOBAL: page_alloc::PageAllocator = page_alloc::PageAllocator;

static MEASURE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(unix)]
fn mapped_mb() -> f64 {
    page_alloc::mapped_bytes() as f64 / 1024.0 / 1024.0
}

#[cfg(not(unix))]
fn mapped_mb() -> f64 {
    0.0
}

#[cfg(unix)]
fn allocator_stats() -> String {
    page_alloc::debug_stats()
}

#[cfg(not(unix))]
fn allocator_stats() -> String {
    String::new()
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1024.0 / 1024.0
}

fn percent_drop(before: u64, after: u64) -> f64 {
    100.0 * (1.0 - after as f64 / before as f64)
}

fn build_scene(project: &Path) -> (Scene, usize) {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    let stats = scene.build_scene_by_module(
        &config,
        &ModuleBuildOptions {
            dispose_modules: false,
            ..Default::default()
        },
    );
    let files = stats.iter().map(|entry| entry.files_built).sum();
    (scene, files)
}

fn report_dispose(
    label: &str,
    before_usage: &arkanalyzer::MemoryUsage,
    before_objects: &arkanalyzer::MemoryObjects,
    after_usage: &arkanalyzer::MemoryUsage,
    after_objects: &arkanalyzer::MemoryObjects,
) {
    println!("=== {label} ===");
    println!(
        "before: rss {:.1} MB, peak {:.1} MB, live {:.1} MB, values {}, stmts {}, cfgs {}, models {}",
        mb(before_usage.rss_bytes),
        mb(current_rss_peak_bytes().unwrap_or(0)),
        mb(before_objects.accounted_bytes()),
        before_usage.values,
        before_usage.stmts,
        before_usage.cfgs,
        before_usage.models
    );
    println!(
        "after:  rss {:.1} MB, live {:.1} MB, values {}, stmts {}, cfgs {}, models {}",
        mb(after_usage.rss_bytes),
        mb(after_objects.accounted_bytes()),
        after_usage.values,
        after_usage.stmts,
        after_usage.cfgs,
        after_usage.models
    );
    println!(
        "rss drop: {:.1}% ({:.1} -> {:.1} MB)",
        percent_drop(before_usage.rss_bytes, after_usage.rss_bytes),
        mb(before_usage.rss_bytes),
        mb(after_usage.rss_bytes)
    );
    println!(
        "live drop: {:.1}% ({:.1} -> {:.1} MB)",
        percent_drop(before_objects.accounted_bytes(), after_objects.accounted_bytes()),
        mb(before_objects.accounted_bytes()),
        mb(after_objects.accounted_bytes())
    );
}

#[test]
fn measure_dispose_rss() {
    let _guard = MEASURE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let project = match std::env::var("ARK_DISPOSE_PROJECT") {
        Ok(path) => PathBuf::from(path),
        Err(_) => repo_root().join("tests/resources/dependency/exampleProject/MyApplication4Files"),
    };
    let mode = std::env::var("ARK_DISPOSE_MODE").unwrap_or_else(|_| "all".to_string());
    let report = std::env::var_os("ARK_DISPOSE_REPORT").is_some();
    let (mut scene, built_files) = build_scene(&project);
    let before = scene.memory_usage();
    let before_objects = scene.memory_objects();
    let mapped_before = mapped_mb();
    println!("built files: {built_files}, dispose mode: {mode}");
    if report {
        println!("{}", before_objects.report_text());
        println!("allocator:\n{}", allocator_stats());
    }
    let released = if mode == "each" {
        let module_ids: Vec<i32> = (0..scene.get_module_count() as i32).collect();
        let mut released = 0usize;
        for module_id in module_ids {
            let count = scene.dispose_module(module_id);
            if count > 0 || std::env::var_os("ARK_DISPOSE_TRACE").is_some() {
                println!("  module {module_id}: released {count} files, rss {:.1} MB", mb(scene.memory_usage().rss_bytes));
            }
            released += count;
        }
        released
    } else {
        scene.dispose_all_modules()
    };
    let after = scene.memory_usage();
    let after_objects = scene.memory_objects();
    println!("released files: {released}");
    if report {
        println!("{}", after_objects.report_text());
        println!("allocator:\n{}", allocator_stats());
    }
    report_dispose("measure_dispose_rss", &before, &before_objects, &after, &after_objects);
    println!("mapped by measurement allocator: {mapped_before:.1} MB -> {:.1} MB", mapped_mb());

    assert!(after.values < before.values, "values must shrink: {before:?} -> {after:?}");
    assert!(after.stmts < before.stmts, "statements must shrink: {before:?} -> {after:?}");
    assert!(after.cfgs < before.cfgs, "cfgs must shrink: {before:?} -> {after:?}");
    assert!(
        after_objects.accounted_bytes() < before_objects.accounted_bytes(),
        "live allocations must shrink: {} -> {}",
        before_objects.accounted_bytes(),
        after_objects.accounted_bytes()
    );
    if std::env::var_os("ARK_DISPOSE_RSS_GATE").is_some() {
        let drop = percent_drop(before.rss_bytes, after.rss_bytes);
        assert!(drop >= 60.0, "current RSS must fall at least 60% after dispose, got {drop:.1}%");
    }
}

const MEDIUM_FILES: usize = 400;
const MEDIUM_METHODS: usize = 50;

fn write_medium_two_module_fixture(root: &Path) {
    std::fs::create_dir_all(root.join("alib")).unwrap();
    std::fs::create_dir_all(root.join("entry")).unwrap();
    std::fs::write(
        root.join("build-profile.json5"),
        "{\"modules\":[{\"name\":\"entry\",\"srcPath\":\"./entry\"},{\"name\":\"alib\",\"srcPath\":\"./alib\"}]}\n",
    )
    .unwrap();
    std::fs::write(root.join("entry/oh-package.json5"), "{\"name\":\"entry\",\"main\":\"index.ets\"}\n").unwrap();
    std::fs::write(root.join("alib/oh-package.json5"), "{\"name\":\"alib\",\"main\":\"Index.ets\"}\n").unwrap();
    let mut index = String::new();
    for file in 0..MEDIUM_FILES {
        let class = format!("C{file:04}");
        index.push_str(&format!("export {{ {class} }} from './Mod{file:04}'\n"));
        let mut source = format!("export class {class} {{\n  base: number = 1;\n");
        for method in 0..MEDIUM_METHODS {
            source.push_str(&format!(
                "  m{method}(a: number): number {{\n    let x = a + this.base;\n    let y = x * 3 + 7;\n    if (y > 10) {{\n      y = y - 1;\n    }} else {{\n      y = y + 2;\n    }}\n    let arr: number[] = [1, 2, 3];\n    arr[0] = y;\n    let s = `v${{y}}`;\n    return arr[0] + y + s.length;\n  }}\n"
            ));
        }
        source.push_str("}\n");
        std::fs::write(root.join(format!("alib/Mod{file:04}.ets")), source).unwrap();
    }
    std::fs::write(root.join("alib/Index.ets"), index).unwrap();
    std::fs::write(
        root.join("entry/index.ets"),
        "import { C0000 } from 'alib';\nexport class Host {\n  run(): number {\n    let c = new C0000();\n    return c.m0(1) + c.m1(2);\n  }\n}\n",
    )
    .unwrap();
}

#[test]
#[cfg_attr(not(unix), ignore = "the RSS gate needs the page-returning measurement allocator")]
fn dispose_rss_falls_sixty_percent_on_two_module_medium_fixture() {
    let _guard = MEASURE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let base = std::env::temp_dir().join(format!("arkanalyzer-dispose-medium-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    write_medium_two_module_fixture(&base);
    let project = std::fs::canonicalize(&base).expect("canonical fixture path");
    let (mut scene, built_files) = build_scene(&project);
    assert_eq!(built_files, MEDIUM_FILES + 2, "two-module fixture should build alib files plus the two index files");
    let before = scene.memory_usage();
    let before_objects = scene.memory_objects();
    let released = scene.dispose_all_modules();
    assert_eq!(released, MEDIUM_FILES + 2, "every fixture file should be released");
    let after = scene.memory_usage();
    let after_objects = scene.memory_objects();
    println!("medium two-module fixture: built {built_files}, released {released}");
    for (name, count) in before_objects.rows.iter().map(|row| (row.name, row.count)).take(6) {
        println!("  before row {name}: {count}");
    }
    println!(
        "medium fixture: rss {:.1} -> {:.1} MB ({:.1}%), live {:.1} -> {:.1} MB ({:.1}%), values {} -> {}, stmts {} -> {}, cfgs {} -> {}",
        mb(before.rss_bytes),
        mb(after.rss_bytes),
        percent_drop(before.rss_bytes, after.rss_bytes),
        mb(before_objects.accounted_bytes()),
        mb(after_objects.accounted_bytes()),
        percent_drop(before_objects.accounted_bytes(), after_objects.accounted_bytes()),
        before.values,
        after.values,
        before.stmts,
        after.stmts,
        before.cfgs,
        after.cfgs
    );
    println!("mapped by measurement allocator after dispose: {:.1} MB", mapped_mb());
    assert!(scene.get_files().is_empty(), "dispose_all_modules must remove every fixture file");
    assert!(before.values > MEDIUM_FILES * MEDIUM_METHODS, "fixture should carry a meaningful amount of IR");
    assert!(after.values < before.values / 10, "dispose should remove nearly all project IR: {} -> {}", before.values, after.values);
    assert!(
        after.stmts < before.stmts / 10,
        "dispose should remove nearly all project statements: {} -> {}",
        before.stmts,
        after.stmts
    );
    assert!(after.cfgs < before.cfgs / 10, "dispose should remove nearly all project CFGs: {} -> {}", before.cfgs, after.cfgs);
    assert!(
        after_objects.accounted_bytes() < before_objects.accounted_bytes() * 3 / 10,
        "live allocations should fall by at least 70%"
    );
    let after_budget = (before.rss_bytes * 4 / 10).max(48 * 1024 * 1024);
    assert!(
        after.rss_bytes <= after_budget,
        "current RSS after dispose must be at most 48 MB or fall at least 60%: {:.1} -> {:.1} MB ({:.1}%)",
        mb(before.rss_bytes),
        mb(after.rss_bytes),
        percent_drop(before.rss_bytes, after.rss_bytes)
    );
    let _ = std::fs::remove_dir_all(&base);
}
