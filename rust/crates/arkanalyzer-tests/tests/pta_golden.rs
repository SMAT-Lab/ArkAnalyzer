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

use arkanalyzer_core::base::ir::ValueData;
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::config::{SceneConfig, Sdk};
use arkanalyzer_core::graph::call_graph::build_call_graph;
use arkanalyzer_core::graph::pta::config::{ContextType, PointerAnalysisConfig, PtaAnalysisScale, PtaFlags};
use arkanalyzer_core::graph::pta::glue::pointer_analysis_for_method;
use arkanalyzer_core::graph::pta::pag::{PagNode, PagNodeData, PagValue};
use arkanalyzer_core::graph::pta::pts_ds::PtsCollectionType;
use arkanalyzer_core::scene::Scene;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const GOLDEN: &str = include_str!("pta_expect/pta_golden.json");
const GAPS: &str = include_str!("pta_expect/pta_gaps.json");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn golden() -> Value {
    serde_json::from_str(GOLDEN).expect("valid PTA oracle golden")
}

fn gaps_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pta_expect/pta_gaps.json")
}

fn golden_cases(golden: &Value) -> &[Value] {
    golden["cases"].as_array().expect("golden cases")
}

fn build_scene(case: &Value) -> Scene {
    let fixture = repo_root().join(case["fixture"].as_str().expect("golden fixture"));
    let mut config = SceneConfig::new(None);
    match case["sdk"].as_str() {
        Some(sdk) => {
            let sdks = vec![Sdk {
                name: "etsSdk".to_string(),
                path: repo_root().join(sdk).to_string_lossy().to_string(),
                module_name: String::new(),
            }];
            let name = fixture.file_name().expect("fixture name").to_string_lossy().to_string();
            config.build_config(&name, &fixture.to_string_lossy(), sdks, None);
        }
        None => config.build_from_project_dir(&fixture.to_string_lossy(), &[]),
    }
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn resolve_entry(scene: &Scene, case: &Value) -> i32 {
    let expected = case["entrySignature"].as_str().expect("golden entry signature");
    let mut matches = scene
        .get_all_methods()
        .into_iter()
        .filter(|method| method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).as_deref() == Some(expected));
    let method = matches.next().unwrap_or_else(|| panic!("PTA entry method not found in Rust scene: {expected}"));
    assert!(matches.next().is_none(), "PTA entry signature is ambiguous in Rust scene: {expected}");
    method.get_method_sig_id().expect("PTA entry method has a signature id") as i32
}

fn pta_config(case: &Value) -> PointerAnalysisConfig {
    let context = match case["context"].as_str().expect("golden context") {
        "callsite" => ContextType::CallSite,
        "func" => ContextType::Func,
        "obj" => ContextType::Obj,
        other => panic!("unexpected golden context: {other}"),
    };
    let pts = match case["ptsCollection"].as_str().expect("golden pts collection") {
        "set" => PtsCollectionType::Set,
        "bitvector" => PtsCollectionType::BitVector,
        other => panic!("unexpected golden points-to collection: {other}"),
    };
    let out_dir = std::env::temp_dir().join(format!("pta-golden-{}-{}", std::process::id(), case["id"].as_str().expect("golden case id")));
    PointerAnalysisConfig::new(
        case["kLimit"].as_u64().expect("golden kLimit") as usize,
        context,
        out_dir,
        PtaFlags::default(),
        PtaAnalysisScale::WholeProgram,
        pts,
    )
    .expect("valid PTA config")
}

fn target_descriptor(scene: &Scene, node: &PagNode) -> String {
    match &node.value {
        PagValue::NewExpr { value_id } => match scene.ir_arena.values.get(*value_id as usize) {
            Some(ValueData::NewExpr { class_type_id }) => format!("new:{}", type_to_string(&scene.registry, *class_type_id)),
            other => format!("new:<unresolved:{other:?}>"),
        },
        PagValue::SyntheticNewExpr { type_name, .. } => format!("new:{type_name}"),
        PagValue::NewArrayExpr { value_id } => match scene.ir_arena.values.get(*value_id as usize) {
            Some(ValueData::NewArrayExpr { base_type_id, .. }) => format!("newarray:{}", type_to_string(&scene.registry, *base_type_id)),
            other => format!("newarray:<unresolved:{other:?}>"),
        },
        _ => match &node.data {
            PagNodeData::Func(func) => match func.method_sig_id.and_then(|id| scene.get_method(id as u32)) {
                Some(method) => format!(
                    "fn:{}",
                    method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).unwrap_or_default()
                ),
                None => format!("fn-unknown:{:?}", node.value),
            },
            _ => format!("other:{:?}", node.value),
        },
    }
}

fn actual_locals(scene: &Scene, analysis: &arkanalyzer_core::graph::pta::pointer_analysis::PointerAnalysis) -> BTreeMap<(String, String), Vec<String>> {
    let pag = analysis.pag();
    let mut rows: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for method in scene.get_all_methods() {
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let Some(signature) = method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)) else {
            continue;
        };
        for (name, local_id) in body.get_locals().iter(&scene.ir_arena.strings) {
            let value = PagValue::Local {
                value_id: *local_id,
                name: name.to_string(),
            };
            let Some(nodes) = pag.get_nodes_by_value(&value) else {
                continue;
            };
            let mut target_ids: Vec<i32> = Vec::new();
            target_ids.extend(nodes.values().filter_map(|node_id| pag.get_node(*node_id)).flat_map(|node| node.get_point_to().iter_items()));
            target_ids.sort_unstable();
            target_ids.dedup();
            let mut targets: Vec<String> = target_ids
                .into_iter()
                .filter_map(|target| pag.get_node(target as usize))
                .map(|node| target_descriptor(scene, node))
                .collect();
            targets.sort();
            if !targets.is_empty() {
                rows.insert((signature.clone(), name.to_string()), targets);
            }
        }
    }
    rows
}

fn run_case(case: &Value) -> BTreeMap<(String, String), Vec<String>> {
    let scene = build_scene(case);
    let cg = build_call_graph(&scene);
    let entry = resolve_entry(&scene, case);
    let config = pta_config(case);
    let outcome = pointer_analysis_for_method(&scene, &cg, entry, &config).expect("PTA analysis for golden case");
    actual_locals(&scene, &outcome.analysis)
}

fn oracle_locals(case: &Value) -> BTreeMap<(String, String), Vec<String>> {
    let mut rows = BTreeMap::new();
    for entry in case["locals"].as_array().expect("golden locals") {
        let key = (
            entry["method"].as_str().expect("golden local method").to_string(),
            entry["local"].as_str().expect("golden local name").to_string(),
        );
        let targets: Vec<String> = entry["targets"]
            .as_array()
            .expect("golden local targets")
            .iter()
            .map(|target| target.as_str().expect("golden target descriptor").to_string())
            .collect();
        assert_eq!(targets.len() as u64, entry["count"].as_u64().expect("golden local count"), "golden count must equal target list length");
        assert!(rows.insert(key, targets).is_none(), "duplicate golden local row");
    }
    rows
}

fn string_list(value: &Value, field: &str) -> Vec<String> {
    value[field]
        .as_array()
        .unwrap_or_else(|| panic!("gap row missing {field}"))
        .iter()
        .map(|item| item.as_str().expect("gap descriptor").to_string())
        .collect()
}

fn compare_case(case: &Value, gap_rows: &[Value], report: &mut Vec<String>, exact: &mut usize) -> usize {
    let id = case["id"].as_str().expect("golden case id");
    let mut expected = oracle_locals(case);
    for row in gap_rows {
        let key = (row["method"].as_str().expect("gap method").to_string(), row["local"].as_str().expect("gap local").to_string());
        let oracle = string_list(row, "oracle");
        let rust = string_list(row, "rust");
        assert_ne!(oracle, rust, "{id}: stale known gap for {} {} (oracle and rust agree)", key.0, key.1);
        match expected.get(&key) {
            Some(current) => assert_eq!(current, &oracle, "{id}: gap oracle list must equal golden targets for {} {}", key.0, key.1),
            None => assert!(oracle.is_empty(), "{id}: gap lists oracle targets for {} {} that are not in golden", key.0, key.1),
        }
        if rust.is_empty() {
            expected.remove(&key);
        } else {
            expected.insert(key, rust);
        }
    }
    let actual = run_case(case);
    for key in expected.keys().chain(actual.keys()).collect::<std::collections::BTreeSet<_>>() {
        let want = expected.get(key);
        let got = actual.get(key);
        if want != got {
            report.push(format!("{id}: {} {} expected {:?}, got {:?}", key.0, key.1, want, got));
        }
    }
    if gap_rows.is_empty() {
        *exact += 1;
    }
    actual.len()
}

#[test]
fn pta_mainline_golden_matches_rust_with_documented_gaps() {
    let golden = golden();
    let gaps: Value = serde_json::from_str(GAPS).expect("valid PTA gap manifest");
    let gap_cases = gaps["cases"].as_object().expect("gap cases object");
    let known_ids: std::collections::BTreeSet<&str> = golden_cases(&golden).iter().map(|case| case["id"].as_str().expect("golden case id")).collect();
    for id in gap_cases.keys() {
        assert!(known_ids.contains(id.as_str()), "gap manifest references unknown golden case: {id}");
    }
    let mut report = Vec::new();
    let mut exact = 0usize;
    let mut locals = 0usize;
    for case in golden_cases(&golden) {
        let id = case["id"].as_str().expect("golden case id");
        let gap_rows = gap_cases.get(id).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        locals += compare_case(case, gap_rows, &mut report, &mut exact);
    }
    assert!(
        report.is_empty(),
        "Rust PTA differs from the TS mainline golden and the known-gap manifest ({} cases compared, {} exact, {} non-empty locals):\n{}",
        golden_cases(&golden).len(),
        exact,
        locals,
        report.join("\n")
    );
    assert!(
        exact >= 3,
        "at least project-entry, project-main and AVMetadataLiteral must match the oracle exactly, found {exact} exact cases"
    );
}

#[test]
fn pta_golden_covers_required_mainline_fixtures() {
    let golden = golden();
    let ids: std::collections::BTreeSet<&str> = golden_cases(&golden).iter().map(|case| case["id"].as_str().expect("golden case id")).collect();
    for required in [
        "project-entry",
        "project-main",
        "ArrayFieldOut",
        "Container",
        "Foreach",
        "closure",
        "ExportNew-bitvector",
        "ExportNew-set",
        "ExportNew2-bitvector",
        "ExportNew3-bitvector",
        "FunctionType",
        "AVMetadataLiteral",
    ] {
        assert!(ids.contains(required), "golden must cover {required}");
    }
    let fixtures: std::collections::BTreeSet<&str> = golden_cases(&golden).iter().map(|case| case["fixture"].as_str().expect("golden fixture")).collect();
    for required in [
        "tests/resources/pta/ArrayFieldOut",
        "tests/resources/pta/Container",
        "tests/resources/pta/Foreach",
        "tests/resources/pta/closure",
        "tests/resources/pta/ExportNew",
        "tests/resources/pta/ExportNew2",
        "tests/resources/pta/ExportNew3",
        "tests/resources/pta/FunctionType",
        "tests/resources/pta/AVMetadataLiteral",
        "rust/crates/arkanalyzer-core/tests/fixtures/pta/project",
    ] {
        assert!(fixtures.contains(required), "golden must cover fixture {required}");
    }
}

#[test]
fn pta_golden_schema_is_consistent() {
    let golden = golden();
    assert_eq!(golden["schema"].as_str(), Some("arkanalyzer/pta-oracle-golden@1"));
    assert_eq!(golden["oracle"]["legacyTs"].as_bool(), Some(true));
    assert!(golden["oracle"]["commit"].as_str().is_some_and(|commit| commit.len() >= 12));
    for case in golden_cases(&golden) {
        let id = case["id"].as_str().expect("golden case id");
        assert_eq!(case["mode"].as_str(), Some("method"), "{id}: only pointerAnalysisForMethod cases are recorded");
        assert!(case["entrySignature"].as_str().is_some_and(|signature| !signature.is_empty()), "{id}: entry signature");
        let locals = case["locals"].as_array().expect("golden locals");
        assert!(!locals.is_empty(), "{id}: golden has no locals");
        let mut previous: Option<(String, String)> = None;
        for entry in locals {
            let key = (entry["method"].as_str().expect("method").to_string(), entry["local"].as_str().expect("local").to_string());
            assert!(previous.as_ref().is_none_or(|previous| previous < &key), "{id}: locals must be sorted and unique");
            previous = Some(key);
            let targets = entry["targets"].as_array().expect("targets");
            assert_eq!(targets.len() as u64, entry["count"].as_u64().expect("count"), "{id}: count must equal targets length");
            assert!(targets.windows(2).all(|pair| pair[0].as_str().unwrap() <= pair[1].as_str().unwrap()), "{id}: targets must be sorted");
        }
    }
}

#[test]
fn export_new_set_and_bitvector_targets_agree() {
    let golden = golden();
    let mut maps = Vec::new();
    for id in ["ExportNew-bitvector", "ExportNew-set"] {
        let case = golden_cases(&golden).iter().find(|case| case["id"].as_str() == Some(id)).unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(
            oracle_locals(case),
            oracle_locals(
                golden_cases(&golden)
                    .iter()
                    .find(|case| case["id"].as_str() == Some(if id.ends_with("bitvector") { "ExportNew-set" } else { "ExportNew-bitvector" }))
                    .expect("other ExportNew case")
            )
        );
        maps.push(run_case(case));
    }
    assert_eq!(maps[0], maps[1], "ExportNew Set and BitVector analyses must produce the same points-to targets");
}

#[test]
#[ignore = "rewrites tests/pta_expect/pta_gaps.json from the current Rust PTA results"]
fn regenerate_pta_gaps() {
    let golden = golden();
    let existing: Value = serde_json::from_str(GAPS).expect("valid PTA gap manifest");
    let notes = existing["notes"].clone();
    let mut cases = serde_json::Map::new();
    for case in golden_cases(&golden) {
        let id = case["id"].as_str().expect("golden case id");
        let oracle = oracle_locals(case);
        let actual = run_case(case);
        let mut rows = Vec::new();
        for key in oracle.keys().chain(actual.keys()).collect::<std::collections::BTreeSet<_>>() {
            let want = oracle.get(key).cloned().unwrap_or_default();
            let got = actual.get(key).cloned().unwrap_or_default();
            if want != got {
                rows.push(json!({ "method": key.0, "local": key.1, "oracle": want, "rust": got }));
            }
        }
        cases.insert(id.to_string(), Value::Array(rows));
    }
    let manifest = json!({ "schema": "arkanalyzer/pta-known-gaps@1", "notes": notes, "cases": cases });
    std::fs::write(gaps_path(), format!("{}\n", serde_json::to_string_pretty(&manifest).expect("serialize gaps"))).expect("write pta_gaps.json");
}
