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

use arkanalyzer_core::graph::call_graph::{CallEdgeKind, CallGraphNodeKind};
use arkanalyzer_core::scene::Scene as SceneModel;

#[test]
fn edges_carry_call_kind() {
    let scene = fixture_scene("rta_interface");
    let graph = build_call_graph(&scene);
    let main = method_id(&scene, "%dflt", "main");
    let make_sound = method_id(&scene, "%dflt", "makeSound");
    let animal_sound = method_id(&scene, "Animal", "sound");

    let direct = graph.get_callees(main).into_iter().find(|site| site.callee == make_sound).expect("main -> makeSound");
    assert_eq!(direct.kind, CallEdgeKind::Direct);

    let dispatch = graph.get_callees(make_sound).into_iter().find(|site| site.callee == animal_sound).expect("makeSound -> Animal.sound");
    assert_eq!(dispatch.kind, CallEdgeKind::Interface);
}

#[test]
fn instance_calls_are_classified_virtual() {
    let scene = fixture_scene("rta_constructor");
    let graph = build_call_graph(&scene);
    let use_base = method_id(&scene, "%dflt", "useBase");
    let base_greet = method_id(&scene, "Base", "greet");
    assert!(
        graph.get_callees(use_base).iter().any(|site| site.callee == base_greet && site.kind == CallEdgeKind::Virtual),
        "expected virtual edge useBase -> Base.greet"
    );
}

#[test]
fn call_sites_are_queryable_by_caller_and_stmt() {
    let scene = fixture_scene("rta_constructor");
    let graph = build_call_graph(&scene);
    let use_base = method_id(&scene, "%dflt", "useBase");
    let sites = graph.get_call_sites_of(use_base);
    assert!(!sites.is_empty(), "useBase must own call sites");
    let first = sites[0];
    assert_eq!(first.caller, use_base);
    assert!(graph.call_sites_at_stmt(first.stmt).iter().any(|site| site.caller == use_base && site.callee == first.callee));
    assert!(graph.get_invoke_stmts_of(use_base).contains(&first.stmt));
    assert!(graph.get_call_pairs().contains(&(use_base, first.callee)));
}

#[test]
fn entries_drive_reachability() {
    let scene = fixture_scene("rta_constructor");
    let mut graph = build_call_graph(&scene);
    let main = method_id(&scene, "%dflt", "main");
    let use_base = method_id(&scene, "%dflt", "useBase");
    graph.set_entries(vec![main]);
    assert_eq!(graph.entries(), &[main]);
    assert!(graph.detect_reachable(main, use_base));
    assert!(!graph.detect_reachable(use_base, main));
}

#[test]
fn dump_json_is_structured() {
    let scene = fixture_scene("rta_constructor");
    let graph = build_call_graph(&scene);
    let value: serde_json::Value = serde_json::from_str(&graph.dump_json()).expect("valid json");
    assert_eq!(value["nodes"].as_array().expect("nodes").len(), graph.get_node_count());
    assert_eq!(value["edges"].as_array().expect("edges").len(), graph.get_call_sites().len());
    for edge in value["edges"].as_array().expect("edges") {
        let kind = edge["kind"].as_str().expect("kind");
        assert!(["call", "virtual", "interface"].contains(&kind), "unexpected kind {kind}");
        assert!(edge["stmt"].as_u64().is_some());
    }
}

#[test]
fn dot_labels_edge_kinds() {
    let scene = fixture_scene("rta_constructor");
    let graph = build_call_graph(&scene);
    let dot = graph.dump_dot();
    assert!(dot.contains("[label=\"virtual\"]"), "{dot}");
    assert!(dot.contains("[shape=box"), "{dot}");
}

#[test]
fn unresolved_calls_are_kept_as_virtual_nodes() {
    let scene = fixture_scene("rta_unresolved");
    let graph = build_call_graph(&scene);
    let use_promise = method_id(&scene, "%dflt", "callUnknown");
    let sites = graph.get_call_sites_of(use_promise);
    assert!(!sites.is_empty(), "callUnknown must own call sites");
    let virtual_site = sites
        .iter()
        .find(|site| graph.get_node(site.callee).map(|node| node.kind == CallGraphNodeKind::Virtual).unwrap_or(false))
        .expect("unresolved call must produce a virtual node");
    let node = graph.get_node(virtual_site.callee).expect("node");
    assert!(node.sig_id < 0, "virtual node ids are negative");
    assert!(node.signature.contains("mystery"), "{}", node.signature);
}

#[test]
fn stats_summarize_nodes_and_edge_kinds() {
    let scene = fixture_scene("cha_rta_test");
    let graph = build_call_graph(&scene);
    let stats = graph.stats();
    assert_eq!(stats.node_count, graph.get_node_count());
    assert_eq!(stats.edge_count, graph.get_call_sites().len());
    assert_eq!(stats.direct_edges + stats.virtual_edges + stats.interface_edges, stats.edge_count);
    assert_eq!(stats.sdk_nodes, 0);
    assert_eq!(stats.virtual_nodes, 0);
}

#[test]
fn stats_count_virtual_nodes_for_unresolved_calls() {
    let scene = fixture_scene("rta_unresolved");
    let graph = build_call_graph(&scene);
    let stats = graph.stats();
    assert!(stats.virtual_nodes > 0, "{stats:?}");
    assert_eq!(stats.node_count, graph.get_node_count());
}

#[test]
fn dummy_main_links_every_entry() {
    let scene = fixture_scene("cha_rta_test");
    let mut graph = build_call_graph(&scene);
    let main = method_id(&scene, "%dflt", "main");
    let nodes_before = graph.get_node_count();
    let dummy = graph.add_dummy_main(&[main]);
    assert_eq!(graph.get_node_count(), nodes_before + 1);
    assert!(dummy < 0, "the synthetic root is a virtual node");
    let node = graph.get_node(dummy).expect("dummy node");
    assert_eq!(node.kind, CallGraphNodeKind::Virtual);
    assert!(node.signature.contains("@dummyMain"));
    assert!(graph.has_edge(dummy, main));
    let site = graph.get_callees(dummy).into_iter().find(|site| site.callee == main).expect("dummy -> main");
    assert_eq!(site.kind, CallEdgeKind::Direct);
    assert!(graph.detect_reachable(dummy, main));
}

fn fixture_scene(name: &str) -> Scene {
    let project = format!("{}/../../../tests/resources/callgraph/{}", env!("CARGO_MANIFEST_DIR"), name);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn method_id(scene: &SceneModel, class_name: &str, method_name: &str) -> i32 {
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            if class.get_name(&scene.registry) != class_name {
                continue;
            }
            if let Some(method_id) = class_method_id(scene, &class, method_name) {
                return method_id;
            }
        }
    }
    panic!("method not found: {class_name}.{method_name}");
}

fn class_method_id(scene: &SceneModel, class: &arkanalyzer_core::model::ark_class::ArkClass, method_name: &str) -> Option<i32> {
    for method in class.get_methods(&scene.registry, true) {
        if method.get_name(&scene.registry) == method_name {
            return Some(method.get_method_sig_id().expect("method sig id") as i32);
        }
    }
    None
}
