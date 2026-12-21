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
use arkanalyzer_core::graph::call_graph::{CallGraph, ChaOptions, build_cha_call_graph};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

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

fn write_three_module_fixture(root: &Path) {
    for module in ["alib", "mid", "entry"] {
        std::fs::create_dir_all(root.join(module)).expect("module dir");
    }
    std::fs::write(
        root.join("build-profile.json5"),
        "{\"modules\":[{\"name\":\"entry\",\"srcPath\":\"./entry\"},{\"name\":\"mid\",\"srcPath\":\"./mid\"},{\"name\":\"alib\",\"srcPath\":\"./alib\"}]}\n",
    )
    .expect("profile");
    std::fs::write(root.join("alib/oh-package.json5"), "{\"name\":\"alib\",\"main\":\"Index.ets\"}\n").expect("alib package");
    std::fs::write(root.join("mid/oh-package.json5"), "{\"name\":\"mid\",\"main\":\"index.ets\"}\n").expect("mid package");
    std::fs::write(root.join("entry/oh-package.json5"), "{\"name\":\"entry\",\"main\":\"index.ets\"}\n").expect("entry package");
    std::fs::write(
        root.join("alib/Base.ets"),
        "export class Base {\n  value: number = 1;\n  compute(x: number): number {\n    let delta = x + 1;\n    let add = (y: number): number => {\n      return y + delta + this.value;\n    };\n    return add(x) + this.extra(x);\n  }\n  extra(x: number): number {\n    return x + 1;\n  }\n}\nexport class Worker {\n  run(f: (n: number) => number): number {\n    return f(2);\n  }\n}\n",
    )
    .expect("Base.ets");
    std::fs::write(root.join("alib/Util.ets"), "export class Util {\n  static twice(x: number): number {\n    return x * 2;\n  }\n}\n").expect("Util.ets");
    std::fs::write(root.join("alib/Index.ets"), "export { Base as RenamedBase, Worker } from './Base';\nexport { Util } from './Util';\n").expect("alib index");
    std::fs::write(
        root.join("mid/index.ets"),
        "import { RenamedBase, Util, Worker } from 'alib';\nexport class Mid extends RenamedBase {\n  extra(x: number): number {\n    return x + Util.twice(2);\n  }\n  go(x: number): number {\n    let w = new Worker();\n    let base = new RenamedBase();\n    return w.run((n: number): number => n + base.value) + this.compute(x);\n  }\n}\n",
    )
    .expect("mid index");
    std::fs::write(
        root.join("entry/index.ets"),
        "import { Mid } from 'mid';\nimport { RenamedBase, Worker } from 'alib';\nexport class Host {\n  run(x: number): number {\n    let m = new Mid();\n    let b: RenamedBase = m;\n    let w = new Worker();\n    return w.run((n: number): number => n * 2) + b.compute(x) + m.go(x) + b.extra(x);\n  }\n}\n",
    )
    .expect("entry index");
}

fn fixture_root(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("arkanalyzer-streaming-incremental-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    write_three_module_fixture(&base);
    std::fs::canonicalize(&base).expect("canonical fixture path")
}

#[test]
fn streaming_incremental_passes_match_full_scene_across_three_modules() {
    let project = fixture_root("parity");
    let config = config_for(&project);
    let mut baseline = Scene::new();
    baseline.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let baseline_edges = call_graph_edges(&baseline);
    assert!(!baseline_edges.is_empty(), "fixture must produce CHA edges");
    assert!(
        baseline_edges.iter().any(|(caller, callee)| caller.contains("Base.compute(") && callee.contains("Base.extra(")),
        "closure/inheritance fixture must keep Base.compute -> Base.extra: {baseline_edges:#?}"
    );
    let baseline_text = arkanalyzer::dump_project_text(&mut baseline);
    let baseline_usage = baseline.memory_usage();

    let mut scene = Scene::new();
    let mut union = BTreeSet::new();
    let mut callback_names = Vec::new();
    let report = scene.build_scene_streaming(&config, &ModuleBuildOptions::default(), |callback_scene, module| {
        callback_names.push(module.module_name.clone());
        match module.module_name.as_str() {
            "alib" => {
                assert!(
                    callback_scene.class_ids_by_name("Base").is_some_and(|ids| !ids.is_empty()),
                    "alib callback must see Base in the incremental name index"
                );
                assert!(callback_scene.class_ids_by_name("RenamedBase").is_none(), "export aliases must not become class names in the index");
                assert!(callback_scene.method_ids_by_name("compute").is_some_and(|ids| !ids.is_empty()));
            }
            "mid" => {
                assert!(
                    callback_scene.class_ids_by_name("Mid").is_some_and(|ids| !ids.is_empty()),
                    "mid callback must see Mid in the incremental name index"
                );
            }
            "entry" => {
                assert!(
                    callback_scene.class_ids_by_name("Host").is_some_and(|ids| !ids.is_empty()),
                    "entry callback must see Host in the incremental name index"
                );
            }
            other => panic!("unexpected module {other}"),
        }
        union.extend(caller_module_edges(callback_scene, module.module_id));
    });
    assert_eq!(callback_names, ["alib", "mid", "entry"]);
    assert_eq!(report.modules, 3);
    assert_eq!(union, baseline_edges, "per-module CHA union differs from full baseline");
    assert_eq!(call_graph_edges(&scene), baseline_edges);
    let usage = scene.memory_usage();
    assert_eq!(
        (usage.values, usage.stmts, usage.cfgs, usage.models),
        (baseline_usage.values, baseline_usage.stmts, baseline_usage.cfgs, baseline_usage.models),
        "streaming counts must equal the full-scene baseline"
    );
    assert_eq!(arkanalyzer::dump_project_text(&mut scene), baseline_text, "streaming text IR must equal the full-scene baseline");
    let _ = std::fs::remove_dir_all(&project);
}

#[test]
fn streaming_incremental_dispose_keeps_per_module_cha_union() {
    let project = fixture_root("dispose");
    let config = config_for(&project);
    let mut baseline = Scene::new();
    baseline.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let baseline_edges = call_graph_edges(&baseline);

    let mut scene = Scene::new();
    let mut union = BTreeSet::new();
    let report = scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
        |callback_scene, module| {
            union.extend(caller_module_edges(callback_scene, module.module_id));
        },
    );
    assert_eq!(report.modules, 3);
    assert_eq!(report.files_disposed, report.files_built);
    assert_eq!(union, baseline_edges, "dispose compaction must not change per-module CHA edges");
    assert_eq!(scene.get_files().len(), 0);
    let _ = std::fs::remove_dir_all(&project);
}
