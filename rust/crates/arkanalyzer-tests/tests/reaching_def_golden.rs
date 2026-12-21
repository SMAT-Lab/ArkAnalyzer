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
use arkanalyzer_core::graph::dvfg::build_for_method;
use arkanalyzer_core::model::ark_method::ArkMethod;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

fn reaching_def_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/reachingDef")
}

fn build_scene(fixture: &str) -> Scene {
    let project = reaching_def_root().join(fixture);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn golden() -> Value {
    serde_json::from_str(include_str!("reaching_def_expect/reaching_definitions.json")).expect("valid reaching-def oracle golden")
}

fn string_list(value: &Value) -> Vec<String> {
    value.as_array().expect("string array").iter().map(|item| item.as_str().expect("golden string").to_string()).collect()
}

fn method_in_file(scene: &Scene, file_name: &str, method_name: &str) -> ArkMethod {
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).ends_with(file_name))
        .unwrap_or_else(|| panic!("fixture file {file_name} not found"));
    let class = file.get_default_class(&scene.registry).unwrap_or_else(|| panic!("{file_name} has no default class"));
    class
        .get_methods(&scene.registry, true)
        .into_iter()
        .find(|method| method.get_name(&scene.registry) == method_name)
        .unwrap_or_else(|| panic!("fixture method {file_name}::{method_name} not found"))
}

fn statement_text(scene: &Scene, stmt: StmtId, string_type_id: u32) -> String {
    scene.ir_arena.stmt_to_string(&scene.registry, stmt, string_type_id)
}

fn sorted_statement_texts(scene: &Scene, definitions: &HashSet<StmtId>, string_type_id: u32) -> Vec<String> {
    let mut texts: Vec<String> = definitions.iter().map(|&stmt| statement_text(scene, stmt, string_type_id)).collect();
    texts.sort();
    texts
}

#[test]
fn statement_level_reaching_definitions_match_the_typescript_oracle_for_all_mainline_fixtures() {
    let golden = golden();
    let groups = golden["groups"].as_array().expect("golden groups");
    assert_eq!(groups.len(), 4, "mainline ReachingDefiniton.test.ts covers four fixtures");
    let mut method_count = 0usize;
    let mut row_count = 0usize;

    for group in groups {
        let fixture = group["fixture"].as_str().expect("fixture name");
        let file_name = group["file"].as_str().expect("fixture file");
        let mut scene = build_scene(fixture);
        let string_type_id = scene.registry.string_type_id();
        let methods = group["methods"].as_array().expect("fixture methods");
        for method_entry in methods {
            let method_name = method_entry["name"].as_str().expect("method name");
            let method = method_in_file(&scene, file_name, method_name);
            let body = method.get_body().unwrap_or_else(|| panic!("{fixture}.{method_name} has no body"));
            let cfg = &scene.cfgs[body.get_cfg().unwrap_or_else(|| panic!("{fixture}.{method_name} has no cfg")) as usize];
            let ordered = ReachingDefResult::statement_ids(cfg);
            let rows = method_entry["reachingDefinitions"].as_array().expect("reachingDefinitions");
            assert_eq!(rows.len(), ordered.len(), "{fixture}.{method_name}: statement count");
            assert_eq!(
                method_entry["statementCount"].as_u64().expect("statementCount") as usize,
                ordered.len(),
                "{fixture}.{method_name}: golden statementCount"
            );

            let mut occurrences: HashMap<String, usize> = HashMap::new();
            let mut rust_key_by_index: Vec<(String, usize)> = Vec::with_capacity(ordered.len());
            for &stmt in &ordered {
                let text = statement_text(&scene, stmt, string_type_id);
                let occurrence = *occurrences.get(&text).unwrap_or(&0);
                occurrences.insert(text.clone(), occurrence + 1);
                rust_key_by_index.push((text, occurrence));
            }
            let mut golden_keys = HashSet::new();
            for (index, row) in rows.iter().enumerate() {
                let stmt = row["stmt"].as_str().expect("golden statement");
                let occurrence = row["occurrence"].as_u64().expect("golden occurrence") as usize;
                assert_eq!(row["index"].as_u64().expect("golden index") as usize, index, "{fixture}.{method_name}: row index");
                assert_eq!(
                    rust_key_by_index[index],
                    (stmt.to_string(), occurrence),
                    "{fixture}.{method_name}: statement {index} differs from the TypeScript oracle"
                );
                assert!(golden_keys.insert((stmt.to_string(), occurrence)), "{fixture}.{method_name}: duplicate golden row for {stmt:?}");
            }

            let result = ReachingDefResult::compute_statement_level(&scene.ir_arena, &scene.registry, cfg);
            for (index, row) in rows.iter().enumerate() {
                let block = (index as u32).into();
                let label = format!("{fixture}.{method_name}: statement {index} {:?}", row["stmt"].as_str().unwrap_or_default());
                assert_eq!(sorted_statement_texts(&scene, &result.get_in(block), string_type_id), string_list(&row["in"]), "{label} in-set");
                assert_eq!(sorted_statement_texts(&scene, &result.get_out(block), string_type_id), string_list(&row["out"]), "{label} out-set");
                row_count += 1;
            }
            method_count += 1;
        }
    }
    assert_eq!(method_count, 13, "all mainline reaching-definition methods must be covered");
    assert_eq!(row_count, 365, "all mainline reaching-definition statements must be covered");
}

// Mainline `DVFG.getOrNewDVFGNode` looks up an existing node with
// `let node = this.stmtToVFGMap.get(stmt); if (node) return this.getNode(node);`.
// Node id 0 is falsy, so the first node created for each of these methods is
// duplicated whenever the same statement is requested again as a definition.
// Rust's `get_or_new_node` reuses the statement instead; these four rows pin the
// exact oracle-only extra node. Every DVFG edge still matches, and the remaining
// nine methods match node-for-node.
const ORACLE_DUPLICATE_NODE_GAPS: &[(&str, &str, u32)] = &[("conditionalOperator", "case1", 1), ("loop", "forLoopCase", 5), ("switch", "case1", 1), ("tryCatch", "case1", 1)];

#[test]
fn dvfg_nodes_and_edges_match_the_typescript_oracle_for_all_mainline_fixtures() {
    let golden = golden();
    let groups = golden["groups"].as_array().expect("golden groups");
    let mut node_count = 0usize;
    let mut edge_count = 0usize;
    let mut method_count = 0usize;
    let mut exact_method_count = 0usize;
    let mut gap_count = 0usize;

    for group in groups {
        let fixture = group["fixture"].as_str().expect("fixture name");
        let file_name = group["file"].as_str().expect("fixture file");
        let scene = build_scene(fixture);
        for method_entry in group["methods"].as_array().expect("fixture methods") {
            let method_name = method_entry["name"].as_str().expect("method name");
            let method = method_in_file(&scene, file_name, method_name);
            let body = method.get_body().unwrap_or_else(|| panic!("{fixture}.{method_name} has no body"));
            let cfg = &scene.cfgs[body.get_cfg().unwrap_or_else(|| panic!("{fixture}.{method_name} has no cfg")) as usize];
            let ordered = ReachingDefResult::statement_ids(cfg);
            let index_of: HashMap<StmtId, u32> = ordered
                .iter()
                .enumerate()
                .map(|(index, &stmt)| (stmt, u32::try_from(index).expect("statement count exceeds u32")))
                .collect();
            assert_eq!(index_of.len(), ordered.len(), "{fixture}.{method_name}: duplicate statement ids");
            let rows = method_entry["reachingDefinitions"].as_array().expect("reachingDefinitions");
            assert_eq!(rows.len(), ordered.len(), "{fixture}.{method_name}: statement count");

            let dvfg_entry = &method_entry["dvfg"];
            let expected_node_count = dvfg_entry["nodeCount"].as_u64().expect("nodeCount") as usize;
            let expected_edge_count = dvfg_entry["edgeCount"].as_u64().expect("edgeCount") as usize;
            let mut expected_nodes: Vec<u32> = dvfg_entry["nodes"]
                .as_array()
                .expect("dvfg nodes")
                .iter()
                .map(|node| u32::try_from(node.as_u64().expect("node index")).expect("node index fits u32"))
                .collect();
            assert_eq!(expected_nodes.len(), expected_node_count, "{fixture}.{method_name}: golden node count");
            expected_nodes.sort_unstable();
            let expected_edges: BTreeSet<(u32, u32)> = dvfg_entry["edges"]
                .as_array()
                .expect("dvfg edges")
                .iter()
                .map(|edge| {
                    let pair = edge.as_array().expect("dvfg edge pair");
                    (
                        u32::try_from(pair[0].as_u64().expect("edge source index")).expect("edge source fits u32"),
                        u32::try_from(pair[1].as_u64().expect("edge destination index")).expect("edge destination fits u32"),
                    )
                })
                .collect();
            assert_eq!(expected_edges.len(), expected_edge_count, "{fixture}.{method_name}: golden edge count");

            let graph = build_for_method(&scene, &method);
            let mut actual_nodes: Vec<u32> = graph
                .get_nodes()
                .iter()
                .map(|node| {
                    *index_of
                        .get(&node.get_stmt())
                        .unwrap_or_else(|| panic!("{fixture}.{method_name}: DVFG node statement is not in the method CFG"))
                })
                .collect();
            actual_nodes.sort_unstable();
            let actual_edges: BTreeSet<(u32, u32)> = graph
                .get_edges()
                .iter()
                .map(|edge| {
                    let src = graph.get_node(edge.get_src_id()).expect("edge source node");
                    let dst = graph.get_node(edge.get_dst_id()).expect("edge destination node");
                    (
                        *index_of.get(&src.get_stmt()).expect("edge source statement in CFG"),
                        *index_of.get(&dst.get_stmt()).expect("edge destination statement in CFG"),
                    )
                })
                .collect();

            let gap = ORACLE_DUPLICATE_NODE_GAPS
                .iter()
                .find(|(gap_fixture, gap_method, _)| *gap_fixture == fixture && *gap_method == method_name);
            if let Some((_, _, duplicate_node)) = gap {
                let oracle_node_count = expected_nodes.len();
                let position = expected_nodes
                    .binary_search(duplicate_node)
                    .unwrap_or_else(|_| panic!("{fixture}.{method_name}: pinned duplicate node {duplicate_node} missing from golden"));
                expected_nodes.remove(position);
                assert_eq!(
                    oracle_node_count,
                    actual_nodes.len() + 1,
                    "{fixture}.{method_name}: oracle must have exactly one extra copy of node {duplicate_node}"
                );
                assert_eq!(&expected_nodes[..], &actual_nodes[..], "{fixture}.{method_name}: DVFG node indices minus the pinned oracle duplicate");
                gap_count += 1;
            } else {
                assert_eq!(actual_nodes, expected_nodes, "{fixture}.{method_name}: DVFG node indices");
                exact_method_count += 1;
            }
            assert_eq!(actual_edges, expected_edges, "{fixture}.{method_name}: DVFG edge indices");
            assert_eq!(graph.node_count(), actual_nodes.len(), "{fixture}.{method_name}: DVFG node count");
            assert_eq!(graph.edge_count(), expected_edges.len(), "{fixture}.{method_name}: DVFG edge count");
            node_count += actual_nodes.len();
            edge_count += actual_edges.len();
            method_count += 1;
        }
    }
    assert_eq!(method_count, 13, "all mainline reaching-definition methods must be covered");
    assert_eq!(exact_method_count, 9, "nine methods must match node-for-node");
    assert_eq!(gap_count, 4, "four methods carry the pinned mainline node-id-0 duplicate");
    assert_eq!(node_count, 290, "Rust DVFG nodes cover the oracle nodes minus the four pinned duplicates");
    assert_eq!(edge_count, 369, "all mainline DVFG edges must be covered");
}
