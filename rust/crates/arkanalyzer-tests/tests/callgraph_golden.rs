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
use arkanalyzer_core::graph::call_graph::{CallGraph, ChaOptions, build_cha_call_graph};
use arkanalyzer_core::graph::rta::{RtaOptions, build_rta_call_graph};
use arkanalyzer_core::scene::Scene;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/callgraph")
}

fn golden() -> Value {
    serde_json::from_str(include_str!("cg_expect/call_graph.json")).expect("valid call graph oracle golden")
}

fn build_scene(fixture: &str) -> Scene {
    let project = fixture_root().join(fixture);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn resolve_entries(scene: &Scene, case: &Value) -> Vec<i32> {
    let mut ids = Vec::new();
    for expected in case["entries"].as_array().expect("golden entries") {
        let expected = expected.as_str().expect("golden entry signature");
        let mut matches = scene
            .get_methods()
            .into_iter()
            .filter(|method| method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).as_deref() == Some(expected));
        let method = matches.next().unwrap_or_else(|| panic!("entry method not found in Rust scene: {expected}"));
        assert!(matches.next().is_none(), "entry signature is ambiguous in Rust scene: {expected}");
        ids.push(method.get_method_sig_id().expect("entry method has a signature id") as i32);
    }
    ids
}

fn build_for_case(scene: &Scene, case: &Value) -> CallGraph {
    let algorithm = case["algorithm"].as_str().expect("golden algorithm");
    let mode = case["mode"].as_str().expect("golden mode");
    let entries = resolve_entries(scene, case);
    match (algorithm, mode) {
        ("cha", "entries") => build_cha_call_graph(scene, &ChaOptions::from_entries(entries)),
        ("cha", "whole") => build_cha_call_graph(scene, &ChaOptions::whole_project()),
        ("rta", "entries") => build_rta_call_graph(scene, &RtaOptions::from_entries(entries)),
        ("rta", "whole") => build_rta_call_graph(scene, &RtaOptions::whole_project()),
        _ => panic!("unexpected golden case: {algorithm} {mode}"),
    }
}

fn graph_nodes(graph: &CallGraph) -> BTreeSet<String> {
    graph.get_nodes().values().map(|node| node.signature.clone()).collect()
}

fn graph_edges(graph: &CallGraph) -> BTreeSet<(String, String)> {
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

fn golden_nodes(case: &Value) -> BTreeSet<String> {
    case["nodes"]
        .as_array()
        .expect("golden nodes")
        .iter()
        .map(|node| node.as_str().expect("golden node").to_string())
        .collect()
}

fn golden_edges(case: &Value) -> BTreeSet<(String, String)> {
    case["edges"]
        .as_array()
        .expect("golden edges")
        .iter()
        .map(|edge| {
            let pair = edge.as_array().expect("golden edge pair");
            (
                pair[0].as_str().expect("golden edge source").to_string(),
                pair[1].as_str().expect("golden edge destination").to_string(),
            )
        })
        .collect()
}

fn compare_sets<T: Ord>(label: &str, expected: &BTreeSet<T>, actual: &BTreeSet<T>, format: impl Fn(&T) -> String, report: &mut Vec<String>) {
    for missing in expected.difference(actual) {
        report.push(format!("  missing {label}: {}", format(missing)));
    }
    for extra in actual.difference(expected) {
        report.push(format!("  extra {label}: {}", format(extra)));
    }
}

fn compare_group(algorithm: &str) {
    let golden = golden();
    let cases = golden["cases"].as_array().expect("golden cases");
    let mut report = Vec::new();
    let mut compared = 0usize;
    let mut fixtures = BTreeSet::new();
    for case in cases {
        if case["algorithm"].as_str() != Some(algorithm) {
            continue;
        }
        let fixture = case["fixture"].as_str().expect("golden fixture");
        let mode = case["mode"].as_str().expect("golden mode");
        fixtures.insert(fixture.to_string());
        let scene = build_scene(fixture);
        let graph = build_for_case(&scene, case);
        let expected_nodes = golden_nodes(case);
        let actual_nodes = graph_nodes(&graph);
        let expected_edges = golden_edges(case);
        let actual_edges = graph_edges(&graph);
        let mut case_report = Vec::new();
        compare_sets("node", &expected_nodes, &actual_nodes, |node| node.clone(), &mut case_report);
        compare_sets("edge", &expected_edges, &actual_edges, |(caller, callee)| format!("{caller} -> {callee}"), &mut case_report);
        if !case_report.is_empty() {
            report.push(format!(
                "{fixture} {algorithm} {mode}: expected {} nodes / {} edges, got {} nodes / {} edges",
                expected_nodes.len(),
                expected_edges.len(),
                actual_nodes.len(),
                actual_edges.len()
            ));
            report.extend(case_report);
        }
        compared += 1;
    }
    assert_eq!(compared, 42, "golden should cover 42 {algorithm} cases");
    assert!(fixtures.len() >= 16, "golden should cover the representative fixture set, found {}", fixtures.len());
    assert!(report.is_empty(), "{algorithm} oracle mismatches ({compared} cases compared):\n{}", report.join("\n"));
}

#[test]
fn cha_call_graph_matches_ts_mainline_golden() {
    compare_group("cha");
}

#[test]
fn rta_call_graph_matches_ts_mainline_golden() {
    compare_group("rta");
}

#[test]
fn golden_covers_required_mainline_fixtures() {
    let golden = golden();
    let cases = golden["cases"].as_array().expect("golden cases");
    assert_eq!(cases.len(), 84, "golden should cover 84 CHA/RTA cases");
    let fixtures: BTreeSet<&str> = cases.iter().map(|case| case["fixture"].as_str().expect("fixture")).collect();
    for required in ["cha_rta_test", "rta_interface", "rta_typed_param", "rta_field_callback", "rta_sdk_gate", "rta_class_callback"] {
        assert!(fixtures.contains(required), "golden must cover {required}");
    }
    for algorithm in ["cha", "rta"] {
        for fixture in ["cha_rta_test", "rta_interface", "rta_typed_param", "rta_field_callback", "rta_sdk_gate", "rta_class_callback"] {
            for mode in ["entries", "whole"] {
                assert_golden_case(cases, algorithm, fixture, mode);
            }
        }
    }
}

fn assert_golden_case(cases: &[Value], algorithm: &str, fixture: &str, mode: &str) {
    assert!(
        cases
            .iter()
            .any(|case| { case["algorithm"].as_str() == Some(algorithm) && case["fixture"].as_str() == Some(fixture) && case["mode"].as_str() == Some(mode) }),
        "golden must cover {fixture} {algorithm} {mode}"
    );
}
