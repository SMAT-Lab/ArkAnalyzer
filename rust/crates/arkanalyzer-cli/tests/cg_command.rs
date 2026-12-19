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

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../tests/resources/callgraph/{name}"))
}

fn run_cg(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli")).args(args).output().expect("run the cg subcommand")
}

fn parse_json(output: &Output) -> serde_json::Value {
    assert!(output.status.success(), "cg must exit successfully: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("valid json")
}

#[test]
fn cg_json_reports_rta_edges_and_nodes() {
    let project = fixture("cha_rta_test");
    let value = parse_json(&run_cg(&["cg", project.to_str().expect("path"), "-f", "json"]));
    assert_eq!(value["algorithmUsed"], "rta");
    assert!(value["edgeCount"].as_u64().expect("edgeCount") > 0);
    assert!(!value["nodes"].as_array().expect("nodes").is_empty());
    let edges = value["edgesData"].as_array().expect("edgesData");
    assert!(!edges.is_empty());
    for edge in edges {
        let kind = edge["type"].as_str().expect("type");
        assert!(["call", "virtual", "interface"].contains(&kind), "unexpected edge kind {kind}");
        assert!(!edge["src"].as_str().unwrap_or_default().is_empty());
        assert!(!edge["dst"].as_str().unwrap_or_default().is_empty());
    }
}

#[test]
fn cg_rta_drops_declared_targets_that_cha_keeps() {
    let project = fixture("cha_rta_test");
    let path = project.to_str().expect("path");
    let cha = parse_json(&run_cg(&["cg", path, "-a", "cha", "-f", "json"]));
    let rta = parse_json(&run_cg(&["cg", path, "-a", "rta", "-f", "json"]));
    let mentions_animal_sound = |value: &serde_json::Value| {
        value["edgesData"]
            .as_array()
            .expect("edgesData")
            .iter()
            .any(|edge| edge["dst"].as_str().map(|dst| dst.contains("Animal.sound")).unwrap_or(false))
    };
    assert!(mentions_animal_sound(&cha), "CHA keeps the declared target");
    assert!(!mentions_animal_sound(&rta), "RTA only keeps instantiated targets");
}

#[test]
fn cg_reachability_restricts_nodes_and_edges() {
    let project = fixture("cha_rta_test");
    let value = parse_json(&run_cg(&["cg", project.to_str().expect("path"), "-f", "json", "-r", "%dflt.makeSound"]));
    let reachable = value["reachable"].as_array().expect("reachable");
    assert!(!reachable.is_empty(), "reachable set must not be empty");
    assert_eq!(value["reachableFrom"].as_array().expect("reachableFrom").len(), 1);
    let nodes: Vec<&str> = value["nodes"].as_array().expect("nodes").iter().filter_map(|node| node.as_str()).collect();
    for edge in value["edgesData"].as_array().expect("edgesData") {
        let src = edge["src"].as_str().expect("src");
        let dst = edge["dst"].as_str().expect("dst");
        assert!(nodes.contains(&src), "edge source must be a reported node: {src}");
        assert!(nodes.contains(&dst), "edge target must be a reported node: {dst}");
    }
    assert!(reachable.iter().any(|sig| sig.as_str().map(|sig| sig.contains("Cat.sound")).unwrap_or(false)));
}

#[test]
fn cg_supports_text_dot_and_csv_formats() {
    let project = fixture("cha_rta_test");
    let path = project.to_str().expect("path");
    let text = run_cg(&["cg", path, "-f", "text"]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("algorithm: rta"), "{text}");
    assert!(text.contains("edges-filter: all"), "{text}");

    let dot = run_cg(&["cg", path, "-f", "dot"]);
    assert!(dot.status.success());
    let dot = String::from_utf8_lossy(&dot.stdout);
    assert!(dot.starts_with("digraph CG {"), "{dot}");

    let csv = run_cg(&["cg", path, "-f", "csv"]);
    assert!(csv.status.success());
    let csv = String::from_utf8_lossy(&csv.stdout);
    assert!(csv.starts_with("src,dst,type"), "{csv}");
}

#[test]
fn cg_stats_reports_node_and_edge_counts() {
    let project = fixture("cha_rta_test");
    let value = parse_json(&run_cg(&["cg", project.to_str().expect("path"), "-f", "json", "--stats"]));
    let stats = &value["stats"];
    assert_eq!(stats["nodes"].as_u64(), Some(value["nodes"].as_array().expect("nodes").len() as u64));
    assert!(
        stats["edges"].as_u64().expect("edges") >= value["edgeCount"].as_u64().expect("edgeCount"),
        "call-site count must cover the deduplicated rows"
    );
    let direct = stats["directEdges"].as_u64().expect("directEdges");
    let virt = stats["virtualEdges"].as_u64().expect("virtualEdges");
    let iface = stats["interfaceEdges"].as_u64().expect("interfaceEdges");
    assert_eq!(direct + virt + iface, stats["edges"].as_u64().expect("edges"));
}

#[test]
fn cg_stats_prints_the_stage_statistics_report() {
    let project = fixture("cha_rta_test");
    let path = project.to_str().expect("path");
    let output = run_cg(&["cg", path, "-f", "json", "--stats"]);
    let value = parse_json(&output);
    assert!(value["stats"]["nodes"].as_u64().is_some(), "--stats keeps the graph stats payload");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("ArkAnalyzer Stage Statistics Report"), "missing stats report:\n{stderr}");
    assert!(stderr.contains("builderSdk"), "missing builderSdk stage:\n{stderr}");

    let plain_output = run_cg(&["cg", path, "-f", "json"]);
    let plain = parse_json(&plain_output);
    assert!(plain.get("stats").is_none(), "the graph stats payload must be opt-in");
    let plain_stderr = String::from_utf8_lossy(&plain_output.stderr);
    assert!(!plain_stderr.contains("ArkAnalyzer Stage Statistics Report"), "the stats report must be opt-in:\n{plain_stderr}");
}

#[test]
fn cg_writes_the_result_to_a_file() {
    let project = fixture("cha_rta_test");
    let out_dir = std::env::temp_dir().join(format!("arkanalyzer-cli-cg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    let output_path = out_dir.join("cg.json");
    let result = run_cg(&["cg", project.to_str().expect("path"), "-f", "json", "-o", output_path.to_str().expect("output path")]);
    assert!(result.status.success());
    let content = std::fs::read_to_string(&output_path).expect("cg output file");
    let value: serde_json::Value = serde_json::from_str(&content).expect("valid json");
    assert!(value["edgeCount"].as_u64().expect("edgeCount") > 0);
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn cg_rejects_unknown_options() {
    let project = fixture("cha_rta_test");
    let path = project.to_str().expect("path");
    let status = run_cg(&["cg", path, "-a", "nope"]).status;
    assert_eq!(status.code(), Some(2));
    let status = run_cg(&["cg", path, "--edges", "nope"]).status;
    assert_eq!(status.code(), Some(2));
    let status = run_cg(&["cg", path, "-r", "NoSuch.method"]).status;
    assert_eq!(status.code(), Some(2));
}

#[test]
fn cg_adds_the_dummy_main_root() {
    let project = fixture("cha_rta_test");
    let value = parse_json(&run_cg(&["cg", project.to_str().expect("path"), "-f", "json"]));
    let nodes: Vec<&str> = value["nodes"].as_array().expect("nodes").iter().filter_map(|node| node.as_str()).collect();
    assert!(nodes.iter().any(|node| node.contains("@dummyMain")), "{nodes:?}");
    let edges = value["edgesData"].as_array().expect("edgesData");
    let dummy_edges: Vec<&serde_json::Value> = edges.iter().filter(|edge| edge["src"].as_str().unwrap_or_default().contains("@dummyMain")).collect();
    assert!(!dummy_edges.is_empty(), "the dummy root must call the picked entries");
    assert!(dummy_edges.iter().all(|edge| edge["type"].as_str() == Some("call")));
    assert_eq!(value["entry"].as_array().expect("entry").len(), 1, "the entry field keeps the picked entry, not the root");
}
