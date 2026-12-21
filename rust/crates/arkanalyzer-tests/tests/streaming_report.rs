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

use arkanalyzer::{BudgetOutcome, ModuleBuildOptions, Scene, SceneBuildReport};
use arkanalyzer_core::config::SceneConfig;
use std::path::Path;

fn config_for(project: &Path) -> SceneConfig {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    config
}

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

fn assert_report_matches_scene(scene: &Scene, report: &SceneBuildReport) {
    let live = scene.memory_usage();
    assert_eq!(
        (report.live.values, report.live.stmts, report.live.cfgs, report.live.models, report.live.strings),
        (live.values, live.stmts, live.cfgs, live.models, live.strings),
        "report live counts must equal the scene's final memory usage"
    );
    assert!(report.peak_rss_bytes >= report.live.rss_bytes);
    assert!(report.elapsed_ms > 0.0);
    assert!(
        report.elapsed_ms >= report.per_module.iter().map(|module| module.elapsed_ms).sum::<f64>() - 1.0,
        "total elapsed must cover the per-module elapsed times"
    );
    assert!(
        report.per_module.iter().all(|module| module.elapsed_ms > 0.0 && module.peak_rss_bytes >= module.rss_bytes),
        "every module report carries elapsed, peak and live counts"
    );
    assert!(
        report.peak_rss_bytes >= report.per_module.iter().map(|module| module.peak_rss_bytes).max().unwrap_or(0),
        "the scene peak covers every module peak"
    );
}

#[test]
fn streaming_budget_report_on_medium_fixture() {
    let base = std::env::temp_dir().join(format!("arkanalyzer-streaming-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    write_medium_two_module_fixture(&base, 40, 12);
    let project = std::fs::canonicalize(&base).expect("canonical fixture path");
    let config = config_for(&project);

    let mut exceeded_scene = Scene::new();
    let mut exceeded_names = Vec::new();
    let exceeded = exceeded_scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            memory_budget_bytes: Some(1),
            ..Default::default()
        },
        |_, module| exceeded_names.push(module.module_name.clone()),
    );
    assert_eq!(exceeded.budget_bytes, Some(1));
    assert_eq!(exceeded.budget_outcome, BudgetOutcome::Exceeded);
    assert_eq!(exceeded.modules, 1);
    assert_eq!(exceeded.skipped_modules, 1);
    assert_eq!(exceeded_names, ["alib"]);
    assert_eq!(exceeded.files_built, 41);
    assert_eq!(exceeded.ir_released, 41);
    assert_eq!(exceeded.per_module.len(), 1);
    assert_eq!(exceeded.per_module[0].files_built, 41);
    assert_eq!(exceeded.per_module[0].ir_released, 41);
    assert_eq!(exceeded.per_module[0].budget_outcome, BudgetOutcome::Exceeded);
    assert_report_matches_scene(&exceeded_scene, &exceeded);
    drop(exceeded_scene);

    let mut within_scene = Scene::new();
    let mut within_names = Vec::new();
    let within = within_scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            memory_budget_bytes: Some(1 << 40),
            ..Default::default()
        },
        |_, module| within_names.push(module.module_name.clone()),
    );
    assert_eq!(within.budget_outcome, BudgetOutcome::Within);
    assert_eq!(within.modules, 2);
    assert_eq!(within.skipped_modules, 0);
    assert_eq!(within_names, ["alib", "entry"]);
    assert_eq!(within.files_built, 42);
    assert_eq!(within.ir_released, 0);
    assert_eq!(within.per_module.len(), 2);
    assert!(within.per_module.iter().all(|module| module.budget_outcome == BudgetOutcome::Within));
    assert!(within.per_module.iter().any(|module| module.elapsed_ms > 0.0));
    assert_report_matches_scene(&within_scene, &within);
    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn streaming_attributes_files_through_symlinked_project_root() {
    let base = std::env::temp_dir().join(format!("arkanalyzer-streaming-symlink-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let real = base.join("real");
    let link = base.join("link");
    write_medium_two_module_fixture(&real, 4, 3);
    std::os::unix::fs::symlink(&real, &link).expect("project symlink");
    let config = config_for(&link);

    let mut scene = Scene::new();
    let mut per_module = Vec::new();
    let report = scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            memory_budget_bytes: Some(1 << 40),
            ..Default::default()
        },
        |_, module| per_module.push((module.module_name.clone(), module.files_built)),
    );
    assert_eq!(per_module, [("alib".to_string(), 5), ("entry".to_string(), 1)]);
    assert_eq!(report.files_built, 6);
    assert_eq!(report.files_disposed, 0);
    assert_eq!(report.budget_outcome, BudgetOutcome::Within);
    assert_eq!(report.per_module.iter().map(|module| module.files_built).sum::<usize>(), 6);
    assert!(report.per_module.iter().map(|module| module.elapsed_ms).sum::<f64>() > 0.0);
    assert_report_matches_scene(&scene, &report);
    let _ = std::fs::remove_dir_all(&base);
}
