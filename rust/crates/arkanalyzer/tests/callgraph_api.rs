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

use arkanalyzer::{CallEdgeKind, Scene, SceneConfig, call_graph_dot, call_graph_json, cha_call_graph, pick_entries, rta_call_graph, rta_call_graph_from_entries};

fn build_scene() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/cha_rta_test");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn rta_call_graph_is_queryable_from_the_facade() {
    let scene = build_scene();
    let graph = rta_call_graph(&scene);
    assert!(graph.get_node_count() > 0);
    assert!(!graph.get_call_sites().is_empty());
    assert!(graph.get_call_sites().iter().any(|site| site.kind == CallEdgeKind::Virtual));
    assert!(graph.get_call_sites().iter().any(|site| site.kind == CallEdgeKind::Direct));
}

#[test]
fn cha_graph_keeps_declared_targets_that_rta_drops() {
    let scene = build_scene();
    let cha = cha_call_graph(&scene);
    let rta = rta_call_graph(&scene);
    let has_callee = |graph: &arkanalyzer::CallGraph, needle: &str| {
        graph
            .get_call_sites()
            .iter()
            .any(|site| graph.signature_of(site.callee).map(|text| text.contains(needle)).unwrap_or(false))
    };
    assert!(has_callee(&cha, "Animal.sound"), "CHA keeps the declared target");
    assert!(has_callee(&cha, "Pig.sound"), "CHA expands the hierarchy to the uninstantiated subclass");
    assert!(!has_callee(&rta, "Animal.sound"), "RTA only keeps instantiated targets");
    assert!(!has_callee(&rta, "Pig.sound"), "RTA drops the uninstantiated subclass");
}

#[test]
fn call_graph_exports_json_and_dot() {
    let scene = build_scene();
    let graph = rta_call_graph(&scene);
    let value: serde_json::Value = serde_json::from_str(&call_graph_json(&graph)).expect("valid json");
    assert_eq!(value["edges"].as_array().expect("edges").len(), graph.get_call_sites().len());
    let dot = call_graph_dot(&graph);
    assert!(dot.starts_with("digraph \"CallGraph\" {"), "{dot}");
    assert!(dot.contains("[label=\"virtual\"]"), "{dot}");
}

#[test]
fn call_graph_stats_are_exposed_by_the_facade() {
    let scene = build_scene();
    let graph = rta_call_graph(&scene);
    let stats = arkanalyzer::call_graph_stats(&graph);
    assert_eq!(stats.node_count, graph.get_node_count());
    assert_eq!(stats.edge_count, graph.get_call_sites().len());
    assert_eq!(stats.direct_edges + stats.virtual_edges + stats.interface_edges, stats.edge_count);
    assert!(stats.direct_edges > 0 && stats.virtual_edges > 0, "{stats:?}");
}

#[test]
fn entries_drive_entry_scoped_rta() {
    let scene = build_scene();
    let whole = rta_call_graph(&scene);
    let entries = pick_entries(&scene);
    assert!(!entries.is_empty());
    let scoped = rta_call_graph_from_entries(&scene, entries);
    assert!(scoped.get_call_sites().len() <= whole.get_call_sites().len());
    assert!(!scoped.entries().is_empty());
}
