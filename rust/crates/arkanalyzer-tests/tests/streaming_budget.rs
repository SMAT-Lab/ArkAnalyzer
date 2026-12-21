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

use arkanalyzer::{BudgetOutcome, ModuleBuildOptions, Scene};
use arkanalyzer_core::config::SceneConfig;
#[cfg(unix)]
use arkanalyzer_core::graph::call_graph::{CallGraph, ChaOptions, build_cha_call_graph};
#[cfg(unix)]
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[cfg(unix)]
use arkanalyzer_measure::page_alloc;

#[cfg(unix)]
#[global_allocator]
static GLOBAL: page_alloc::PageAllocator = page_alloc::PageAllocator;

fn module_main_entry() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/resources/moduleMainEntry")
        .canonicalize()
        .expect("moduleMainEntry fixture")
}

fn config_for(project: &Path) -> SceneConfig {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    config
}

fn assert_live_counts(report: &arkanalyzer::SceneBuildReport, scene: &Scene, context: &str) {
    let live = scene.memory_usage();
    assert_eq!(
        (report.live.values, report.live.stmts, report.live.cfgs, report.live.models, report.live.strings),
        (live.values, live.stmts, live.cfgs, live.models, live.strings),
        "{context}"
    );
}

#[cfg(unix)]
fn call_graph_edges(scene: &Scene) -> BTreeSet<(String, String)> {
    let graph = build_cha_call_graph(scene, &ChaOptions::whole_project());
    graph
        .get_call_sites()
        .iter()
        .map(|site| {
            (
                graph.signature_of(site.caller).unwrap_or_default().to_string(),
                graph.signature_of(site.callee).unwrap_or_default().to_string(),
            )
        })
        .collect()
}

#[cfg(unix)]
fn caller_module_edges(scene: &Scene, module_id: i32) -> BTreeSet<(String, String)> {
    let module = scene.get_module(module_id).expect("callback module is registered");
    let file_ids: HashSet<i32> = module.get_file_sig_ids().iter().copied().collect();
    let graph: CallGraph = build_cha_call_graph(scene, &ChaOptions::whole_project());
    let mut edges = BTreeSet::new();
    for site in graph.get_call_sites() {
        let Some(caller) = scene.get_method(site.caller as u32) else {
            continue;
        };
        let Some(class) = scene.get_class(caller.declaring_class_id) else {
            continue;
        };
        if !file_ids.contains(&class.get_declaring_file_id()) {
            continue;
        }
        edges.insert((
            graph.signature_of(site.caller).unwrap_or_default().to_string(),
            graph.signature_of(site.callee).unwrap_or_default().to_string(),
        ));
    }
    edges
}

#[cfg(unix)]
fn write_medium_two_module_fixture(root: &Path, files: usize, methods: usize) {
    std::fs::create_dir_all(root.join("alib")).expect("alib dir");
    std::fs::create_dir_all(root.join("entry")).expect("entry dir");
    std::fs::write(
        root.join("build-profile.json5"),
        "{\"modules\":[{\"name\":\"entry\",\"srcPath\":\"./entry\"},{\"name\":\"alib\",\"srcPath\":\"./alib\"}]}\n",
    )
    .expect("profile");
    std::fs::write(root.join("alib/oh-package.json5"), "{\"name\":\"alib\",\"main\":\"Index.ets\"}\n").expect("alib package");
    std::fs::write(root.join("entry/oh-package.json5"), "{\"name\":\"entry\",\"main\":\"index.ets\"}\n").expect("entry package");
    let mut index = String::new();
    for file in 0..files {
        let class = format!("C{file:04}");
        index.push_str(&format!("export {{ {class} }} from './Mod{file:04}'\n"));
        let mut source = format!("export class {class} {{\n  base: number = 1;\n");
        for method in 0..methods {
            source.push_str(&format!(
                "  m{method}(a: number): number {{\n    let x = a + this.base;\n    let y = x * 3 + 7;\n    if (y > 10) {{\n      y = y - 1;\n    }} else {{\n      y = y + 2;\n    }}\n    let arr: number[] = [1, 2, 3];\n    arr[0] = y;\n    let s = `v${{y}}`;\n    return arr[0] + y + s.length;\n  }}\n"
            ));
        }
        source.push_str("}\n");
        std::fs::write(root.join(format!("alib/Mod{file:04}.ets")), source).expect("module file");
    }
    std::fs::write(root.join("alib/Index.ets"), index).expect("alib index");
    std::fs::write(
        root.join("entry/index.ets"),
        "import { C0000 } from 'alib';\nexport class Host {\n  run(): number {\n    let c = new C0000();\n    return c.m0(1) + c.m1(2);\n  }\n}\n",
    )
    .expect("entry index");
}

#[test]
fn streaming_budget_outcomes_are_within_evicted_or_exceeded() {
    let project = module_main_entry();
    let config = config_for(&project);

    let mut exceeded_callbacks = Vec::new();
    let mut exceeded_scene = Scene::new();
    let exceeded = exceeded_scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            memory_budget_bytes: Some(1),
            ..Default::default()
        },
        |_, module| exceeded_callbacks.push(module.module_name.clone()),
    );
    assert_eq!(exceeded.budget_outcome, BudgetOutcome::Exceeded);
    assert_eq!(exceeded.budget_bytes, Some(1));
    assert_eq!(exceeded.modules, 1);
    assert_eq!(exceeded.skipped_modules, 1);
    assert_eq!(exceeded_callbacks, ["alib"], "the build stops at the module boundary");
    assert_eq!(exceeded.per_module.len(), 1);
    assert_eq!(exceeded.per_module[0].budget_outcome, BudgetOutcome::Exceeded);
    assert_eq!(exceeded.per_module[0].files_built, 2);
    assert_eq!(exceeded.per_module[0].ir_released, 2);
    assert_eq!(exceeded.ir_released, 2);
    assert_eq!(exceeded.files_built, 2);
    assert_eq!(exceeded.files_disposed, 0);
    assert!(exceeded.elapsed_ms > 0.0);
    assert!(exceeded.per_module[0].elapsed_ms > 0.0);
    assert!(exceeded.per_module[0].peak_rss_bytes >= exceeded.baseline_rss_bytes);
    assert_live_counts(&exceeded, &exceeded_scene, "the exceeded report carries final live counts");
    assert_eq!(exceeded_scene.get_files().len(), 2, "budget eviction releases IR but keeps file and class models");
    assert!(exceeded.peak_rss_bytes >= exceeded.baseline_rss_bytes);
    drop(exceeded_scene);

    let mut within_scene = Scene::new();
    let within = within_scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            memory_budget_bytes: Some(1 << 40),
            ..Default::default()
        },
        |_, _| {},
    );
    assert_eq!(within.budget_outcome, BudgetOutcome::Within);
    assert_eq!(within.budget_bytes, Some(1 << 40));
    assert_eq!(within.modules, 2);
    assert_eq!(within.skipped_modules, 0);
    assert_eq!(within.files_built, 3);
    assert_eq!(within.ir_released, 0);
    assert!(within.per_module.iter().all(|module| module.budget_outcome == BudgetOutcome::Within));
    assert!(within.peak_rss_bytes >= within.baseline_rss_bytes);
    assert_live_counts(&within, &within_scene, "the within report carries final live counts");
    assert!(within.per_module.iter().all(|module| module.peak_rss_bytes >= module.rss_bytes));
    drop(within_scene);

    #[cfg(unix)]
    {
        let base = std::env::temp_dir().join(format!("arkanalyzer-streaming-budget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        write_medium_two_module_fixture(&base, 120, 30);
        let project = std::fs::canonicalize(&base).expect("canonical fixture path");
        let config = config_for(&project);
        let mut baseline = Scene::new();
        baseline.build_scene_by_module(&config, &ModuleBuildOptions::default());
        let baseline_edges = call_graph_edges(&baseline);
        drop(baseline);

        let mut scene = Scene::new();
        let mut union = BTreeSet::new();
        let report = scene.build_scene_streaming(
            &config,
            &ModuleBuildOptions {
                memory_budget_bytes: Some(18 * 1024 * 1024),
                ..Default::default()
            },
            |callback_scene, module| {
                union.extend(caller_module_edges(callback_scene, module.module_id));
            },
        );
        let evicted = match report.budget_outcome {
            BudgetOutcome::Evicted(count) => count,
            other => panic!("expected Evicted after the soft budget threshold, got {other:?}"),
        };
        assert!(evicted >= 1, "at least one module IR must be released under budget pressure");
        assert_eq!(report.modules, 2);
        assert_eq!(report.skipped_modules, 0);
        assert_eq!(report.files_built, 122);
        assert!(report.ir_released > 0);
        assert_eq!(report.files_disposed, 0);
        assert!(report.peak_rss_bytes > report.baseline_rss_bytes);
        assert!(report.elapsed_ms > 0.0);
        assert!(report.per_module.iter().all(|module| module.elapsed_ms > 0.0));
        assert!(report.per_module.iter().all(|module| module.peak_rss_bytes >= module.rss_bytes));
        assert_live_counts(&report, &scene, "live counts are the post-eviction scene");
        assert!(report.peak_rss_bytes >= report.live.rss_bytes);
        let evicted_modules = report.per_module.iter().filter(|module| module.ir_released > 0).count();
        assert_eq!(evicted, evicted_modules, "the outcome count matches the modules whose IR was released");
        assert!(report.live.values < report.per_module.iter().map(|module| module.values).sum::<usize>());
        assert_eq!(scene.get_files().len(), 122, "evicted modules keep their models for cross-module signatures");
        assert_eq!(union, baseline_edges, "budget eviction must not change per-module CHA edges");
        let _ = std::fs::remove_dir_all(&base);
    }
}
