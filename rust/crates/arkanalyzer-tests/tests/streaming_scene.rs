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
use arkanalyzer_core::graph::call_graph::{CallGraph, ChaOptions, build_cha_call_graph};
use arkanalyzer_core::model::ark_module::LOAD_STATE_NOT_LOADED;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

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

#[test]
fn streaming_invokes_callbacks_in_dependency_order() {
    let project = module_main_entry();
    let config = config_for(&project);
    let mut scene = Scene::new();
    let mut callback_names = Vec::new();
    let mut callback_files = Vec::new();
    let mut callback_models = Vec::new();
    let report = scene.build_scene_streaming(&config, &ModuleBuildOptions::default(), |callback_scene, module| {
        callback_names.push(module.module_name.clone());
        callback_files.push(module.files_built);
        callback_models.push(module.models);
        let registered = callback_scene.get_module(module.module_id).expect("callback module is registered");
        assert_eq!(registered.get_file_count(), module.files_built, "module files must still be attached at callback time");
        assert_eq!(module.budget_outcome, BudgetOutcome::Within);
    });
    assert_eq!(callback_names, ["alib", "entry"], "dependencies are streamed before their dependents");
    assert_eq!(callback_files, [2, 1]);
    assert!(callback_models.iter().all(|&models| models > 0));
    assert_eq!(report.modules, 2);
    assert_eq!(report.skipped_modules, 0);
    assert_eq!(report.files_built, 3);
    assert_eq!(report.files_disposed, 0);
    assert_eq!(report.ir_released, 0);
    assert_eq!(report.budget_bytes, None);
    assert_eq!(report.budget_outcome, BudgetOutcome::Within);
    assert_eq!(report.per_module.iter().map(|module| module.module_name.as_str()).collect::<Vec<_>>(), ["alib", "entry"]);
    assert_eq!(report.per_module.iter().map(|module| module.files_built).sum::<usize>(), 3);
    assert!(report.per_module.iter().all(|module| module.budget_outcome == BudgetOutcome::Within));
    assert!(report.baseline_rss_bytes > 0);
    assert!(report.peak_rss_bytes >= report.baseline_rss_bytes);
    assert!(report.elapsed_ms >= report.per_module.iter().map(|module| module.elapsed_ms).sum::<f64>() - 1.0);
    assert!(report.per_module.iter().all(|module| module.elapsed_ms >= 0.0 && module.peak_rss_bytes >= module.rss_bytes));
    assert!(report.peak_rss_bytes >= report.per_module.iter().map(|module| module.peak_rss_bytes).max().unwrap_or(0));
    let live = scene.memory_usage();
    assert_eq!(
        (report.live.values, report.live.stmts, report.live.cfgs, report.live.models, report.live.strings),
        (live.values, live.stmts, live.cfgs, live.models, live.strings),
        "the report carries the final live counts"
    );
    assert_eq!(scene.get_files().len(), 3);
    assert_eq!(scene.get_module_count(), 2);
}

fn write_two_module_fixture(root: &Path) {
    std::fs::create_dir_all(root.join("alib")).expect("alib dir");
    std::fs::create_dir_all(root.join("entry")).expect("entry dir");
    std::fs::write(
        root.join("build-profile.json5"),
        "{\"modules\":[{\"name\":\"entry\",\"srcPath\":\"./entry\"},{\"name\":\"alib\",\"srcPath\":\"./alib\"}]}\n",
    )
    .expect("profile");
    std::fs::write(root.join("alib/oh-package.json5"), "{\"name\":\"alib\",\"main\":\"Index.ets\"}\n").expect("alib package");
    std::fs::write(root.join("entry/oh-package.json5"), "{\"name\":\"entry\",\"main\":\"index.ets\"}\n").expect("entry package");
    std::fs::write(root.join("alib/Util.ets"), "export class Util {\n  static twice(x: number): number {\n    return x * 2;\n  }\n}\n").expect("Util.ets");
    std::fs::write(
        root.join("alib/Base.ets"),
        "import { Util } from './Util';\nexport class Base {\n  compute(x: number): number {\n    let u = new Util();\n    return u.twice(x) + this.extra(x);\n  }\n  extra(x: number): number {\n    return x + 1;\n  }\n}\n",
    )
    .expect("Base.ets");
    std::fs::write(root.join("alib/Index.ets"), "export { Base } from './Base';\nexport { Util } from './Util';\n").expect("alib index");
    std::fs::write(
        root.join("entry/index.ets"),
        "import { Base } from 'alib';\nexport class Host {\n  run(): number {\n    let b = new Base();\n    return b.compute(2);\n  }\n}\n",
    )
    .expect("entry index");
}

#[test]
fn streaming_per_module_cha_edges_match_full_scene_baseline() {
    let base = std::env::temp_dir().join(format!("arkanalyzer-streaming-scene-cha-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    write_two_module_fixture(&base);
    let project = std::fs::canonicalize(&base).expect("canonical fixture path");
    let config = config_for(&project);

    let mut baseline = Scene::new();
    baseline.build_scene_from_project_dir(&config);
    let baseline_edges = call_graph_edges(&baseline);
    assert!(!baseline_edges.is_empty(), "fixture must produce CHA edges");
    let mut by_module = Scene::new();
    by_module.build_scene_by_module(&config, &ModuleBuildOptions::default());
    assert_eq!(call_graph_edges(&by_module), baseline_edges, "full-scene builds must agree on CHA edges");

    let mut scene = Scene::new();
    let mut union = BTreeSet::new();
    let mut per_module = Vec::new();
    let report = scene.build_scene_streaming(&config, &ModuleBuildOptions::default(), |callback_scene, module| {
        let edges = caller_module_edges(callback_scene, module.module_id);
        per_module.push((module.module_name.clone(), edges.clone()));
        union.extend(edges);
    });
    assert_eq!(report.modules, 2);
    assert_eq!(report.budget_outcome, BudgetOutcome::Within);
    let alib = per_module.iter().find(|(name, _)| name == "alib").expect("alib callback").1.clone();
    let entry = per_module.iter().find(|(name, _)| name == "entry").expect("entry callback").1.clone();
    assert!(
        alib.iter().any(|(caller, callee)| caller.contains("Base.compute(") && callee.contains("Base.extra(")),
        "alib callback: {alib:#?}"
    );
    assert!(
        entry.iter().any(|(caller, callee)| caller.contains("Host.run(") && callee.contains("Base.compute(")),
        "entry callback: {entry:#?}"
    );
    let expected: BTreeSet<(String, String)> = union.clone();
    assert_eq!(
        expected,
        baseline_edges,
        "per-module CHA edges differ from full-scene baseline: missing {:?}, extra {:?}",
        baseline_edges.difference(&expected).collect::<Vec<_>>(),
        expected.difference(&baseline_edges).collect::<Vec<_>>()
    );
    assert_eq!(call_graph_edges(&scene), baseline_edges, "the final streaming scene must keep the full CHA edge set");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn streaming_matches_full_scene_text_ir_and_counts() {
    let project = module_main_entry();
    let config = config_for(&project);
    let mut baseline = Scene::new();
    baseline.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let baseline_usage = baseline.memory_usage();
    let baseline_text = arkanalyzer::dump_project_text(&mut baseline);

    let mut scene = Scene::new();
    let report = scene.build_scene_streaming(&config, &ModuleBuildOptions::default(), |_, _| {});
    let usage = scene.memory_usage();
    assert_eq!(report.files_built, 3);
    assert_eq!(
        (report.live.values, report.live.stmts, report.live.cfgs, report.live.models, report.live.strings),
        (usage.values, usage.stmts, usage.cfgs, usage.models, usage.strings)
    );
    assert!(report.elapsed_ms > 0.0);
    assert_eq!(
        (usage.values, usage.stmts, usage.cfgs, usage.models),
        (baseline_usage.values, baseline_usage.stmts, baseline_usage.cfgs, baseline_usage.models)
    );
    assert_eq!(arkanalyzer::dump_project_text(&mut scene), baseline_text, "streaming build must match the full-scene text IR");
}

#[test]
fn streaming_disposes_each_module_after_its_callback() {
    let project = module_main_entry();
    let config = config_for(&project);
    let mut scene = Scene::new();
    let mut seen_files = Vec::new();
    let mut seen_load_state = Vec::new();
    let report = scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
        |callback_scene, module| {
            let registered = callback_scene.get_module(module.module_id).expect("callback module is registered");
            seen_files.push(registered.get_file_count());
            seen_load_state.push(registered.get_load_state());
        },
    );
    assert_eq!(seen_files, [2, 1], "module files are still present while its callback runs");
    assert_eq!(seen_load_state.len(), 2);
    assert_eq!(report.modules, 2);
    assert_eq!(report.files_built, 3);
    assert_eq!(report.files_disposed, 3);
    assert_eq!(report.ir_released, 0);
    assert_eq!(report.budget_outcome, BudgetOutcome::Within);
    assert_eq!(report.per_module.iter().map(|module| module.files_disposed).collect::<Vec<_>>(), [2, 1]);
    let live = scene.memory_usage();
    assert_eq!(
        (report.live.values, report.live.stmts, report.live.cfgs, report.live.models, report.live.strings),
        (live.values, live.stmts, live.cfgs, live.models, live.strings)
    );
    assert!(report.per_module.iter().all(|module| module.peak_rss_bytes >= module.rss_bytes));
    assert_eq!(scene.get_files().len(), 0, "every module is disposed after its callback");
    assert!(scene.modules.iter().all(|module| module.get_load_state() == LOAD_STATE_NOT_LOADED));
}
