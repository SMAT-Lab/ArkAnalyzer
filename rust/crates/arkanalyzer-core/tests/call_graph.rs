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

use arkanalyzer_core::scene::Scene;

use arkanalyzer_core::graph::call_graph::{CallEdgeKind, CallGraph, CallGraphNodeKind};

#[test]
fn call_graph_records_calls_and_edges() {
    let scene = build();
    let graph = build_call_graph(&scene);
    assert!(graph.get_node_count() > 0);
    assert!(!graph.get_call_sites().is_empty());
    for site in graph.get_call_sites() {
        assert!(graph.get_nodes().contains_key(&site.caller));
        assert!(graph.get_nodes().contains_key(&site.callee));
    }
}

#[test]
fn call_graph_answers_callees_and_callers() {
    let scene = build();
    let graph = build_call_graph(&scene);
    let site = graph.get_call_sites().first().expect("at least one call").clone();
    let callees = graph.get_callees(site.caller);
    assert!(callees.iter().any(|candidate| candidate.callee == site.callee));
    let callers = graph.get_callers(site.callee);
    assert!(callers.iter().any(|candidate| candidate.caller == site.caller));
    assert!(graph.has_edge(site.caller, site.callee));
    assert!(!graph.has_edge(site.callee, i32::MAX));
}

#[test]
fn call_graph_dumps_dot() {
    let scene = build();
    let graph = build_call_graph(&scene);
    let dot = graph.dump_dot();
    assert!(dot.starts_with("digraph \"CallGraph\" {"), "{dot}");
    assert!(dot.contains("->"), "{dot}");
    assert!(dot.trim_end().ends_with('}'));
}

#[test]
fn empty_scene_has_empty_call_graph() {
    let scene = Scene::new();
    let graph = build_call_graph(&scene);
    assert_eq!(graph.get_node_count(), 0);
    assert!(graph.get_call_sites().is_empty());
}

#[test]
fn node_model_exposes_kind_and_sdk() {
    let mut graph = CallGraph::new();
    graph.add_node(1, "A.f()");
    graph.add_node_with(2, "@sdk/lib: Box.push()", CallGraphNodeKind::Virtual, true);
    assert_eq!(graph.get_node(1).expect("node 1").kind, CallGraphNodeKind::Real);
    assert!(!graph.get_node(1).expect("node 1").is_sdk);
    assert!(graph.get_node(2).expect("node 2").is_sdk);
    assert_eq!(graph.sdk_node_count(), 1);
    assert_eq!(graph.signature_of(1), Some("A.f()"));
    assert_eq!(graph.edge_kind_counts(), (0, 0, 0));
}

#[test]
fn duplicate_call_sites_are_deduplicated_per_kind() {
    let mut graph = CallGraph::new();
    graph.add_call_site(1, 2, 3, CallEdgeKind::Direct);
    graph.add_call_site(1, 2, 3, CallEdgeKind::Direct);
    graph.add_call_site(1, 2, 3, CallEdgeKind::Virtual);
    assert_eq!(graph.get_call_sites().len(), 2);
    assert_eq!(graph.edge_kind_counts(), (1, 1, 0));
    assert!(graph.has_edge(1, 2));
}

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}
