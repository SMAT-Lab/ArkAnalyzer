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
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::json::dump_file_to_json;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MANIFEST: &str = include_str!("save_json_expect/oracle_manifest.json");
const GAPS: &str = include_str!("save_json_expect/save_json_gaps.json");
const LOCK: &str = include_str!("../../../oracle.lock.json");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn expect_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/save_json_expect")
}

fn gaps_path() -> PathBuf {
    expect_dir().join("save_json_gaps.json")
}

fn build_scene() -> Scene {
    let project = repo_root().join("tests/resources/save");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn locked_commit_short() -> String {
    let lock: Value = serde_json::from_str(LOCK).expect("valid oracle lock");
    lock["commitShort"].as_str().expect("oracle lock commitShort").to_string()
}

fn escape_pointer_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn diff_json(oracle: &Value, rust: &Value, path: &str, out: &mut Vec<Value>) {
    match (oracle, rust) {
        (Value::Object(oracle_map), Value::Object(rust_map)) => {
            let keys: BTreeSet<&String> = oracle_map.keys().chain(rust_map.keys()).collect();
            for key in keys {
                let child = format!("{path}/{}", escape_pointer_segment(key));
                match (oracle_map.get(key), rust_map.get(key)) {
                    (Some(oracle_value), Some(rust_value)) => diff_json(oracle_value, rust_value, &child, out),
                    (Some(oracle_value), None) => out.push(json!({"path": child, "kind": "missing-rust", "oracle": oracle_value})),
                    (None, Some(rust_value)) => out.push(json!({"path": child, "kind": "missing-oracle", "rust": rust_value})),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(oracle_items), Value::Array(rust_items)) => {
            if oracle_items.len() != rust_items.len() {
                out.push(json!({"path": path, "kind": "len", "oracle": oracle_items.len(), "rust": rust_items.len()}));
            }
            for (index, (oracle_item, rust_item)) in oracle_items.iter().zip(rust_items.iter()).enumerate() {
                diff_json(oracle_item, rust_item, &format!("{path}/{index}"), out);
            }
        }
        _ => {
            if oracle != rust {
                out.push(json!({"path": path, "kind": "value", "oracle": oracle, "rust": rust}));
            }
        }
    }
}

fn dump_rust_json(scene: &mut Scene, name: &str) -> String {
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("Rust scene has no save file {name}"));
    dump_file_to_json(scene, &file)
}

fn gap_entries(manifest: &Value) -> BTreeMap<String, Value> {
    manifest["files"]
        .as_array()
        .expect("gap manifest files")
        .iter()
        .map(|entry| {
            (
                entry["name"].as_str().expect("gap manifest file name").to_string(),
                json!({"exact": entry["exact"].as_bool().expect("gap manifest exact"), "gaps": entry["gaps"].clone()}),
            )
        })
        .collect()
}

#[test]
fn sample_json_matches_mainline_expected_json_exactly() {
    let expected_text = std::fs::read_to_string(repo_root().join("tests/resources/save/expected_sample.json")).expect("read expected_sample.json");
    let expected: Value = serde_json::from_str(&expected_text).expect("valid mainline expected_sample.json");
    let mut scene = build_scene();
    let actual_text = dump_rust_json(&mut scene, "sample.ts");
    let actual: Value = serde_json::from_str(&actual_text).expect("Rust JSON output must parse");
    let mut diffs = Vec::new();
    diff_json(&expected, &actual, "", &mut diffs);
    assert!(diffs.is_empty(), "sample.ts must match the mainline expected_sample.json with no gaps: {diffs:?}");
    assert_eq!(actual_text, expected_text, "sample.ts JSON must be byte-identical to the mainline expected_sample.json");

    let mut sorted_top: Vec<&str> = actual.as_object().expect("object").keys().map(String::as_str).collect();
    let mut sorted_expected: Vec<&str> = expected.as_object().expect("object").keys().map(String::as_str).collect();
    sorted_top.sort_unstable();
    sorted_expected.sort_unstable();
    assert_eq!(sorted_top, sorted_expected, "top-level JSON keys must match the mainline golden");
}

#[test]
fn every_save_fixture_json_matches_mainline_oracle_with_documented_gaps() {
    let manifest: Value = serde_json::from_str(MANIFEST).expect("valid save JSON oracle manifest");
    let locked_commit = locked_commit_short();
    assert_eq!(manifest["oracleCommit"], locked_commit);
    assert_eq!(manifest["fixture"], "tests/resources/save");
    assert_eq!(manifest["config"]["enableLeadingComments"], false);
    assert_eq!(manifest["config"]["inferTypes"], true);
    let oracle_files = manifest["files"].as_array().expect("oracle files");
    assert_eq!(oracle_files.len(), 14, "tests/resources/save holds fourteen JSON fixtures");

    let mut scene = build_scene();
    let mut observed: Vec<Value> = Vec::new();
    let mut exact_files = 0usize;
    let mut leaf_diffs = 0usize;
    for entry in oracle_files {
        let name = entry["name"].as_str().expect("oracle file name");
        let oracle_text = std::fs::read_to_string(expect_dir().join("oracle").join(format!("{name}.json"))).unwrap_or_else(|error| panic!("read oracle JSON for {name}: {error}"));
        assert_eq!(entry["bytes"].as_u64().expect("oracle bytes") as usize, oracle_text.len(), "{name}: oracle byte count");
        let oracle: Value = serde_json::from_str(&oracle_text).unwrap_or_else(|error| panic!("parse oracle JSON for {name}: {error}"));
        let actual_text = dump_rust_json(&mut scene, name);
        let actual: Value = serde_json::from_str(&actual_text).unwrap_or_else(|error| panic!("parse Rust JSON for {name}: {error}"));
        let mut diffs = Vec::new();
        diff_json(&oracle, &actual, "", &mut diffs);
        if diffs.is_empty() {
            assert_eq!(actual_text, oracle_text, "{name}: no documented gaps, so Rust JSON must be byte-identical to the oracle");
            exact_files += 1;
        }
        leaf_diffs += diffs.len();
        observed.push(json!({"name": name, "exact": diffs.is_empty(), "gaps": diffs}));
    }

    if std::env::var("SAVE_JSON_UPDATE_GAPS").as_deref() == Ok("1") {
        let updated = json!({
            "note": "Exact JSON-path gaps between the mainline TS JsonPrinter oracle and Rust dump_file_to_json for tests/resources/save. Regenerate with SAVE_JSON_UPDATE_GAPS=1 cargo test -p arkanalyzer-tests --test save_json_golden; remove entries as Rust matches the oracle at those paths.",
            "generator": "rust/scripts/gen-save-json-expect.mjs",
            "oracleCommit": locked_commit,
            "fixture": "tests/resources/save",
            "config": {"enableLeadingComments": false, "inferTypes": true},
            "totals": {"files": observed.len(), "exactFiles": exact_files, "leafDiffs": leaf_diffs},
            "files": observed,
        });
        std::fs::write(gaps_path(), format!("{}\n", serde_json::to_string_pretty(&updated).expect("pretty gaps"))).expect("write JSON gap manifest");
        eprintln!("updated {}", gaps_path().display());
        return;
    }

    let gaps_manifest: Value = serde_json::from_str(GAPS).expect("valid save JSON gap manifest");
    assert_eq!(gaps_manifest["totals"]["files"], oracle_files.len());
    assert_eq!(gaps_manifest["totals"]["exactFiles"], exact_files, "exact-file count in the pinned manifest is stale");
    assert_eq!(gaps_manifest["totals"]["leafDiffs"], leaf_diffs, "leaf-diff count in the pinned manifest is stale");
    let pinned = gap_entries(&gaps_manifest);
    assert_eq!(pinned.len(), observed.len(), "pinned gap manifest must list every oracle fixture");
    for entry in &observed {
        let name = entry["name"].as_str().expect("observed file name");
        let expected = pinned.get(name).unwrap_or_else(|| panic!("missing pinned gaps for {name}"));
        assert_eq!(entry["exact"], expected["exact"], "{name}: exactness changed; review and refresh with SAVE_JSON_UPDATE_GAPS=1");
        assert_eq!(
            entry["gaps"], expected["gaps"],
            "{name}: Rust JSON differs from the mainline oracle in a different way than the pinned gap manifest; review and refresh with SAVE_JSON_UPDATE_GAPS=1"
        );
    }
}
