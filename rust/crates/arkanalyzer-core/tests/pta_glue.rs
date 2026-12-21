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

use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::call_graph::build_call_graph;
use arkanalyzer_core::graph::pta::PointerAnalysis;
use arkanalyzer_core::graph::pta::config::PointerAnalysisConfig;
use arkanalyzer_core::graph::pta::glue::{pointer_analysis_for_method, pointer_analysis_for_whole_project};
use arkanalyzer_core::graph::pta::pag::PagValue;
use arkanalyzer_core::scene::Scene;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pta/project");

fn build_scene() -> Scene {
    build_scene_from(FIXTURE)
}

fn build_scene_from(dir: &str) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(dir, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn entry_signature(scene: &Scene) -> i32 {
    let cg = build_call_graph(scene);
    *cg.get_nodes()
        .iter()
        .find(|(_, node)| node.signature.contains("entry()"))
        .map(|(id, _)| id)
        .expect("entry method in the call graph")
}

#[test]
fn method_entry_solves_the_copy_chain() {
    let scene = build_scene();
    let signature = entry_signature(&scene);
    let out_dir = std::env::temp_dir().join(format!("pta-glue-{}", std::process::id()));
    let config = PointerAnalysisConfig::create(2, out_dir.clone()).expect("config");
    let outcome = pointer_analysis_for_method(&scene, &build_call_graph(&scene), signature, &config).expect("analysis");
    let analysis = &outcome.analysis;

    let method = scene.get_method(outcome.entry_func_id).expect("entry method");
    let locals = method.body.as_ref().expect("body").get_locals();
    let a_id = *locals.get(&scene.ir_arena.strings, "a").expect("local a");
    let b_id = *locals.get(&scene.ir_arena.strings, "b").expect("local b");
    let a_value = PagValue::Local {
        value_id: a_id,
        name: "a".to_string(),
    };
    let b_value = PagValue::Local {
        value_id: b_id,
        name: "b".to_string(),
    };
    let nodes_a = analysis.pag().get_nodes_by_value(&a_value).expect("a node");
    let nodes_b = analysis.pag().get_nodes_by_value(&b_value).expect("b node");
    let pts_a = nodes_a.values().next().copied().expect("a id");
    let pts_b = nodes_b.values().next().copied().expect("b id");
    let pts_a = analysis.pag().get_node(pts_a).expect("a node").get_point_to().iter_items();
    let pts_b = analysis.pag().get_node(pts_b).expect("b node").get_point_to().iter_items();
    assert!(!pts_a.is_empty(), "the new expression reaches a");
    assert_eq!(pts_a, pts_b, "the copy edge propagates to b");
    assert_eq!(analysis.processed_addr(), 1);
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn whole_project_solves_across_calls() {
    let scene = build_scene();
    let cg = build_call_graph(&scene);
    let out_dir = std::env::temp_dir().join(format!("pta-glue-whole-{}", std::process::id()));
    let config = PointerAnalysisConfig::create(2, out_dir.clone()).expect("config");
    let outcome = pointer_analysis_for_whole_project(&scene, &cg, &config).expect("analysis");
    assert!(!outcome.entries.is_empty());

    let main_id = scene
        .get_all_methods()
        .into_iter()
        .find(|method| method.get_name(&scene.registry) == "main" && method.body.as_ref().and_then(|body| body.get_cfg()).is_some())
        .and_then(|method| method.get_method_sig_id())
        .expect("main method");
    let method = scene.get_method(main_id).expect("main");
    let locals = method.body.as_ref().expect("body").get_locals();
    let b_id = *locals.get(&scene.ir_arena.strings, "b").expect("local b");
    let b_value = PagValue::Local {
        value_id: b_id,
        name: "b".to_string(),
    };
    let node = outcome.analysis.pag().get_nodes_by_value(&b_value).expect("b node").values().next().copied().expect("b id");
    let pts = outcome.analysis.pag().get_node(node).expect("node").get_point_to().iter_items();
    assert!(!pts.is_empty(), "the returned new expression reaches b across the call");
    assert!(outcome.analysis.processed_copy() >= 1);
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn whole_project_matches_the_recorded_pts_counts() {
    let trace: serde_json::Value = serde_json::from_str(include_str!("fixtures/pta/solve_trace.json")).expect("solve trace");
    let mut failures: Vec<String> = Vec::new();
    for fixture in trace["fixtures"].as_array().expect("fixtures") {
        let project = fixture["project"].as_str().expect("project");
        let dir = if let Some(relative) = project.strip_prefix("rust/crates/arkanalyzer-core/") {
            format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative)
        } else {
            format!("{}/../../../{}", env!("CARGO_MANIFEST_DIR"), project)
        };
        let scene = build_scene_from(&dir);
        if !fixture["parity"].as_bool().unwrap_or(true) {
            continue;
        }

        let cg = build_call_graph(&scene);
        let out_dir = std::env::temp_dir().join(format!("pta-glue-trace-{}", std::process::id()));
        let config = PointerAnalysisConfig::create(2, out_dir.clone()).expect("config");
        let outcome = pointer_analysis_for_whole_project(&scene, &cg, &config).expect("analysis");
        for entry in fixture["results"].as_array().expect("results") {
            let func = entry["func"].as_str().expect("func");
            check_entry_locals(&scene, &outcome.analysis, project, func, entry, &mut failures);
        }
        let _ = std::fs::remove_dir_all(&out_dir);
    }
    assert!(failures.is_empty(), "{} fixture/locals still at 0:\n{}", failures.len(), failures.join("\n"));
}

fn check_entry_locals(scene: &Scene, analysis: &PointerAnalysis, project: &str, func: &str, entry: &serde_json::Value, failures: &mut Vec<String>) {
    for (local, recorded) in entry["locals"].as_object().expect("locals") {
        if local == "this" || recorded.as_u64().unwrap_or(0) == 0 {
            continue;
        }
        let rust = local_points_count(scene, analysis, func, local);
        if rust == 0 {
            failures.push(format!("{project}: {func}.{local} (TS pts {recorded})"));
        }
    }
}

fn local_points_count(scene: &Scene, analysis: &PointerAnalysis, func: &str, local: &str) -> u64 {
    let mut rust = 0u64;
    for method in scene.get_all_methods().into_iter().filter(|method| method.get_name(&scene.registry) == func && method.body.is_some()) {
        let Some(local_id) = method.body.as_ref().expect("body").get_locals().get(&scene.ir_arena.strings, local).copied() else {
            continue;
        };
        let value = PagValue::Local {
            value_id: local_id,
            name: local.to_string(),
        };
        rust += analysis
            .pag()
            .get_nodes_by_value(&value)
            .map(|nodes| nodes.values().map(|id| analysis.pag().get_node(*id).expect("node").get_point_to().count() as u64).sum::<u64>())
            .unwrap_or(0);
    }
    rust
}

#[test]
fn method_entry_follows_static_calls_and_constructors() {
    let scene = build_scene();
    let cg = build_call_graph(&scene);
    let main_id = scene
        .get_all_methods()
        .into_iter()
        .find(|method| method.get_name(&scene.registry) == "main")
        .and_then(|method| method.get_method_sig_id())
        .expect("main method") as i32;
    let out_dir = std::env::temp_dir().join(format!("pta-glue-method-calls-{}", std::process::id()));
    let config = PointerAnalysisConfig::create(2, out_dir.clone()).expect("config");
    let outcome = pointer_analysis_for_method(&scene, &cg, main_id, &config).expect("analysis");

    let main = scene.get_method(main_id as u32).expect("main");
    let locals = main.body.as_ref().expect("body").get_locals();
    let mut points_to = Vec::new();
    for name in ["a", "b"] {
        let value = PagValue::Local {
            value_id: *locals.get(&scene.ir_arena.strings, name).expect("local"),
            name: name.to_string(),
        };
        let node = outcome.analysis.pag().get_nodes_by_value(&value).expect("locals node").values().next().copied().expect("node id");
        let targets = outcome.analysis.pag().get_node(node).expect("node").get_point_to().iter_items();
        assert!(!targets.is_empty(), "main.{name} must reach the new Foo returned by make()");
        points_to.push(targets);
    }
    assert_eq!(points_to[0], points_to[1], "main.a and main.b share the make() result");

    let constructor = scene
        .get_all_methods()
        .into_iter()
        .find(|method| method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).as_deref() == Some("@project/main.ts: Foo.constructor()"))
        .expect("Foo constructor");
    let body = constructor.body.as_ref().expect("constructor body");
    let this_id = *body.get_locals().get(&scene.ir_arena.strings, "this").expect("this local");
    let this_value = PagValue::Local {
        value_id: this_id,
        name: "this".to_string(),
    };
    let this_points_to = outcome
        .analysis
        .pag()
        .get_nodes_by_value(&this_value)
        .map(|nodes| nodes.values().map(|id| outcome.analysis.pag().get_node(*id).expect("node").get_point_to().count()).sum::<usize>())
        .unwrap_or(0);
    assert!(this_points_to > 0, "method-mode PTA must reach the Foo constructor invoked by new Foo()");
    let _ = std::fs::remove_dir_all(&out_dir);
}
