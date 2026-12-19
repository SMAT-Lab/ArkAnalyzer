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

use arkanalyzer::Scene;
use arkanalyzer_core::base::ir::StmtId;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::dataflow::reaching_def::ReachingDefResult;
use arkanalyzer_core::graph::dvfg::{Dvfg, DvfgBuilder, DvfgNodeKind, build_dvfg, build_for_method};
use arkanalyzer_core::model::ark_method::ArkMethod;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

fn project_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/reachingDef")
}

fn build_scene() -> Scene {
    let project = project_dir();
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn method_named(scene: &Scene, name: &str) -> ArkMethod {
    scene
        .get_methods()
        .into_iter()
        .find(|method| method.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("fixture method {name} not found"))
}

fn golden() -> Value {
    serde_json::from_str(include_str!("dvfg_expect/reaching_def.json")).expect("valid DVFG oracle golden")
}

fn golden_method<'a>(golden: &'a Value, name: &str) -> &'a Value {
    golden["methods"]
        .as_array()
        .expect("golden methods")
        .iter()
        .find(|method| method["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("golden method {name} not found"))
}

fn string_list(value: &Value) -> Vec<String> {
    value.as_array().expect("string array").iter().map(|item| item.as_str().expect("golden string").to_string()).collect()
}

fn golden_nodes(entry: &Value) -> BTreeSet<String> {
    string_list(&entry["nodes"]).into_iter().collect()
}

fn golden_edges(entry: &Value) -> BTreeSet<(String, String)> {
    entry["edges"]
        .as_array()
        .expect("golden edges")
        .iter()
        .map(|pair| {
            let pair = pair.as_array().expect("golden edge pair");
            (pair[0].as_str().expect("edge source").to_string(), pair[1].as_str().expect("edge destination").to_string())
        })
        .collect()
}

fn statement_text(scene: &Scene, stmt: StmtId) -> String {
    scene.ir_arena.stmt_to_string(&scene.registry, stmt, 0)
}

fn node_texts(scene: &Scene, graph: &Dvfg) -> BTreeSet<String> {
    graph.get_nodes().iter().map(|node| statement_text(scene, node.get_stmt())).collect()
}

fn edge_texts(scene: &Scene, graph: &Dvfg) -> BTreeSet<(String, String)> {
    graph
        .get_edges()
        .iter()
        .map(|edge| {
            let src = graph.get_node(edge.get_src_id()).expect("edge source node");
            let dst = graph.get_node(edge.get_dst_id()).expect("edge destination node");
            (statement_text(scene, src.get_stmt()), statement_text(scene, dst.get_stmt()))
        })
        .collect()
}

fn graph_for(scene: &Scene, name: &str) -> Dvfg {
    build_for_method(scene, &method_named(scene, name))
}

fn node_with_text(scene: &Scene, graph: &Dvfg, predicate: impl Fn(&str) -> bool) -> usize {
    graph
        .get_nodes()
        .iter()
        .find(|node| predicate(&statement_text(scene, node.get_stmt())))
        .unwrap_or_else(|| panic!("no DVFG node matches"))
        .get_id()
}

#[test]
fn dvfg_edges_match_the_typescript_oracle_for_test1_and_test2() {
    let scene = build_scene();
    let golden = golden();
    for name in ["test1", "test2"] {
        let entry = golden_method(&golden, name);
        let graph = graph_for(&scene, name);
        assert_eq!(graph.get_graph_name(), "Direct-VFG");
        assert_eq!(graph.node_count() as u64, entry["nodeCount"].as_u64().expect("nodeCount"), "{name} node count");
        assert_eq!(graph.edge_count() as u64, entry["edgeCount"].as_u64().expect("edgeCount"), "{name} edge count");
        assert_eq!(node_texts(&scene, &graph), golden_nodes(entry), "{name} node set");
        assert_eq!(edge_texts(&scene, &graph), golden_edges(entry), "{name} edge set");
    }

    let mut combined = Dvfg::new();
    {
        let mut builder = DvfgBuilder::new(&mut combined, &scene);
        for name in ["test1", "test2"] {
            let method = method_named(&scene, name);
            builder.build_for_method(&method);
        }
    }
    let expected_nodes: BTreeSet<String> = ["test1", "test2"].into_iter().flat_map(|name| golden_nodes(golden_method(&golden, name))).collect();
    let expected_edges: BTreeSet<(String, String)> = ["test1", "test2"].into_iter().flat_map(|name| golden_edges(golden_method(&golden, name))).collect();
    assert_eq!(combined.node_count(), 23);
    assert_eq!(combined.edge_count(), 24);
    assert_eq!(node_texts(&scene, &combined), expected_nodes);
    assert_eq!(edge_texts(&scene, &combined), expected_edges);
}

#[test]
fn statement_level_reaching_definitions_match_the_typescript_oracle() {
    let scene = build_scene();
    let golden = golden();
    for name in ["test1", "test2"] {
        let method = method_named(&scene, name);
        let body = method.get_body().expect("method body");
        let cfg = &scene.cfgs[body.get_cfg().expect("method cfg") as usize];
        let ordered = ReachingDefResult::statement_ids(cfg);
        let by_text: HashMap<String, usize> = ordered.iter().enumerate().map(|(index, &stmt)| (statement_text(&scene, stmt), index)).collect();
        assert_eq!(by_text.len(), ordered.len(), "{name} has duplicate statement text");
        let result = ReachingDefResult::compute_statement_level(&scene.ir_arena, &scene.registry, cfg);
        let table = golden_method(&golden, name)["reachingDefinitions"].as_array().expect("reachingDefinitions");
        assert_eq!(table.len(), ordered.len());
        let mut seen = HashSet::new();
        for row in table {
            let text = row["stmt"].as_str().expect("golden statement");
            assert!(seen.insert(text.to_string()), "duplicate golden row for {text}");
            let &index = by_text.get(text).unwrap_or_else(|| panic!("{name}: statement {text:?} missing from Rust CFG"));
            let block = (index as u32).into();
            let mut actual_in: Vec<String> = result.get_in(block).iter().map(|&stmt| statement_text(&scene, stmt)).collect();
            let mut actual_out: Vec<String> = result.get_out(block).iter().map(|&stmt| statement_text(&scene, stmt)).collect();
            actual_in.sort();
            actual_out.sort();
            let mut expected_in = string_list(&row["in"]);
            let mut expected_out = string_list(&row["out"]);
            expected_in.sort();
            expected_out.sort();
            assert_eq!(actual_in, expected_in, "{name}: in-set of {text:?}");
            assert_eq!(actual_out, expected_out, "{name}: out-set of {text:?}");
        }
    }
}

#[test]
fn get_or_new_node_reuses_statements_and_edges_are_deduplicated() {
    let scene = build_scene();
    let method = method_named(&scene, "test1");
    let body = method.get_body().expect("method body");
    let cfg = &scene.cfgs[body.get_cfg().expect("method cfg") as usize];
    let ordered = ReachingDefResult::statement_ids(cfg);
    let arena = &scene.ir_arena;
    let assign = ordered
        .iter()
        .copied()
        .find(|&stmt| statement_text(&scene, stmt).ends_with("A.foo(number)>(x)"))
        .expect("invoke assignment statement");
    let branch = ordered.iter().copied().find(|&stmt| statement_text(&scene, stmt).starts_with("if ")).expect("if statement");

    let mut graph = Dvfg::new();
    let first = graph.get_or_new_node(arena, assign);
    let second = graph.get_or_new_node(arena, assign);
    assert_eq!(first, second);
    assert_eq!(graph.node_count(), 1);
    assert_eq!(graph.get_node_id_by_stmt(assign), Some(first));
    let node = graph.get_node(first).expect("first node");
    assert_eq!(node.get_id(), first);
    assert_eq!(node.get_stmt(), assign);
    assert_eq!(node.get_kind(), DvfgNodeKind::Assign);
    assert_eq!(node.get_kind().as_u8(), 0);

    let branch_node = graph.get_or_new_node(arena, branch);
    assert_ne!(branch_node, first);
    assert_eq!(graph.node_count(), 2);
    assert_eq!(graph.get_node(branch_node).expect("branch node").get_kind(), DvfgNodeKind::Normal);
    assert_eq!(graph.get_node(branch_node).expect("branch node").get_stmt(), branch);

    assert!(graph.add_edge(first, branch_node));
    assert!(!graph.add_edge(first, branch_node), "duplicate edges are rejected");
    assert_eq!(graph.edge_count(), 1);
    assert!(graph.has_edge(first, branch_node));
    let edge = graph.get_edges()[0];
    assert_eq!(edge.get_src_id(), first);
    assert_eq!(edge.get_dst_id(), branch_node);
    assert_eq!(edge.get_kind(), 0);
    assert_eq!(graph.get_outgoing_edges(first).len(), 1);
    assert_eq!(graph.get_incoming_edges(branch_node).len(), 1);

    assert!(graph.add_edge(branch_node, branch_node), "mainline DVFG allows statement self-edges");
    assert_eq!(graph.edge_count(), 2);
    assert!(graph.has_edge(branch_node, branch_node));
    assert!(!graph.add_edge(branch_node, 99));
    assert!(!graph.add_edge(99, branch_node));
}

#[test]
fn dvfg_keeps_mainline_statement_selection_and_field_signature_keys() {
    let scene = build_scene();
    let test1 = graph_for(&scene, "test1");
    let nodes = node_texts(&scene, &test1);
    assert!(!nodes.iter().any(|text| text.starts_with("this = this:")), "the this-assignment has no value flow edge");
    assert!(!nodes.iter().any(|text| text.starts_with("%0 = new ")), "the new-expression assignment has no value flow edge");
    let edges = edge_texts(&scene, &test1);
    let field_set = nodes.iter().find(|text| text.ends_with("A.y> = 20")).expect("field assignment 20").clone();
    let field_reset = nodes.iter().find(|text| text.ends_with("A.y> = 40")).expect("field assignment 40").clone();
    let field_load = nodes.iter().find(|text| text.starts_with("%2 = a.")).expect("field load").clone();
    assert!(edges.contains(&(field_set, field_load.clone())), "a.y = 20 reaches the later field load");
    assert!(edges.contains(&(field_reset, field_load)), "a.y = 40 shares the field signature key with the load");

    let branch = node_with_text(&scene, &test1, |text| text.starts_with("if "));
    assert_eq!(test1.get_node(branch).expect("branch node").get_kind(), DvfgNodeKind::Normal);
    let assign = node_with_text(&scene, &test1, |text| text == "a = %0");
    assert_eq!(test1.get_node(assign).expect("assign node").get_kind(), DvfgNodeKind::Assign);

    let test2 = graph_for(&scene, "test2");
    assert!(
        edge_texts(&scene, &test2).contains(&("x = x + 1".to_string(), "x = x + 1".to_string())),
        "the loop makes x = x + 1 reach itself"
    );
}

#[test]
fn build_dvfg_walks_every_method_and_dot_matches_the_mainline_printer() {
    let scene = build_scene();
    let golden = golden();
    let graph = build_dvfg(&scene);
    assert!(graph.node_count() >= 23);
    assert!(graph.edge_count() >= 24);
    let edges = edge_texts(&scene, &graph);
    for name in ["test1", "test2"] {
        for edge in golden_edges(golden_method(&golden, name)) {
            assert!(edges.contains(&edge), "build_dvfg is missing {edge:?}");
        }
    }
    let dot = graph_for(&scene, "test1").dump_dot(&scene);
    assert!(dot.starts_with("digraph \"Direct-VFG\" {\n\n\tlabel=\"Direct-VFG\";\n\n"), "{dot}");
    assert!(dot.contains("[shape=recode,shape=box,label=\"ID: "), "{dot}");
    assert!(dot.contains(" -> Node"), "{dot}");
    assert!(dot.ends_with("}\n\n"), "{dot}");
}
