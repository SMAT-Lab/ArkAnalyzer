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
use arkanalyzer_core::save::source_printer::{dump_file_to_source, dump_project_source};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const GOLDEN: &str = include_str!("save_source_expect/save_sources.json");
const GAPS: &str = include_str!("save_source_expect/save_source_gaps.json");
const LOCK: &str = include_str!("../../../oracle.lock.json");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn gaps_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/save_source_expect/save_source_gaps.json")
}

fn golden() -> Value {
    serde_json::from_str(GOLDEN).expect("valid save source oracle golden")
}

fn locked_commit_short() -> String {
    let lock: Value = serde_json::from_str(LOCK).expect("valid oracle lock");
    lock["commitShort"].as_str().expect("oracle lock commitShort").to_string()
}

fn gaps() -> Value {
    serde_json::from_str(GAPS).expect("valid save source gap manifest")
}

fn build_scene() -> Scene {
    build_scene_with(false, true)
}

fn build_scene_with(leading_comments: bool, infer_types: bool) -> Scene {
    let project = repo_root().join("tests/resources/save");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    config.options.enable_leading_comments = leading_comments;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    if infer_types {
        scene.infer_types(1);
    }
    scene
}

fn golden_files(golden: &Value) -> &[Value] {
    golden["files"].as_array().expect("golden files")
}

fn dump_rust_files(scene: &mut Scene, golden: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in golden_files(golden) {
        let name = entry["name"].as_str().expect("golden file name");
        let file = scene
            .get_files()
            .into_iter()
            .find(|file| file.get_name(&scene.registry) == name)
            .unwrap_or_else(|| panic!("Rust scene has no save file {name}"));
        out.insert(name.to_string(), dump_file_to_source(scene, &file));
    }
    out
}

fn dump_mainline_rust_files(golden: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut scenes: BTreeMap<(bool, bool), Scene> = BTreeMap::new();
    for expectation in golden["mainlineExpectations"].as_array().expect("mainline expectations") {
        let name = expectation["file"].as_str().expect("expectation file");
        let leading = expectation["leadingComments"].as_bool().expect("leadingComments");
        let infer = expectation["inferTypes"].as_bool().expect("inferTypes");
        let scene = scenes.entry((leading, infer)).or_insert_with(|| build_scene_with(leading, infer));
        let file = scene
            .get_files()
            .into_iter()
            .find(|file| file.get_name(&scene.registry) == name)
            .unwrap_or_else(|| panic!("Rust scene has no save file {name}"));
        out.insert(name.to_string(), dump_file_to_source(scene, &file));
    }
    out
}

fn first_diff(oracle: &str, rust: &str) -> Option<(usize, String, String)> {
    let oracle_lines: Vec<&str> = oracle.lines().collect();
    let rust_lines: Vec<&str> = rust.lines().collect();
    let count = oracle_lines.len().max(rust_lines.len());
    for index in 0..count {
        let oracle_line = oracle_lines.get(index).copied().unwrap_or("<missing>");
        let rust_line = rust_lines.get(index).copied().unwrap_or("<missing>");
        if oracle_line != rust_line {
            return Some((index + 1, oracle_line.to_string(), rust_line.to_string()));
        }
    }
    None
}

fn update_gaps(golden: &Value, rust: &BTreeMap<String, String>, mainline: &BTreeMap<String, String>) -> Value {
    let mut files = Map::new();
    for entry in golden_files(golden) {
        let name = entry["name"].as_str().expect("golden file name");
        let oracle = entry["source"].as_str().expect("golden source");
        let actual = rust.get(name).unwrap_or_else(|| panic!("missing Rust output for {name}"));
        if actual != oracle {
            files.insert(name.to_string(), Value::String(actual.clone()));
        }
    }
    let mut mainline_files = Map::new();
    for expectation in golden["mainlineExpectations"].as_array().expect("mainline expectations") {
        let name = expectation["file"].as_str().expect("expectation file");
        let oracle = expectation["source"].as_str().expect("expectation source");
        let actual = mainline.get(name).unwrap_or_else(|| panic!("missing Rust output for {name}"));
        if actual != oracle {
            mainline_files.insert(name.to_string(), Value::String(actual.clone()));
        }
    }
    json!({
        "note": "Files not listed here must match save_sources.json byte for byte. `files` pins the default-config dump (`enableLeadingComments:false`, inferTypes). `mainline` pins the comments-enabled EXPECT configs from `mainlineExpectations` (`leadingComments`/`inferTypes` per test). Regenerate both maps with SAVE_SOURCE_UPDATE_GAPS=1 after a reviewed output change, and delete entries that become exact.",
        "files": files,
        "mainline": mainline_files
    })
}

#[test]
fn save_source_dump_matches_oracle_with_only_documented_gaps() {
    let golden = golden();
    let mut scene = build_scene();
    let rust = dump_rust_files(&mut scene, &golden);

    if std::env::var("SAVE_SOURCE_UPDATE_GAPS").as_deref() == Ok("1") {
        let mainline = dump_mainline_rust_files(&golden);
        let updated = update_gaps(&golden, &rust, &mainline);
        std::fs::write(gaps_path(), format!("{}\n", serde_json::to_string_pretty(&updated).expect("pretty gaps"))).expect("write gap manifest");
        eprintln!("updated {}", gaps_path().display());
        return;
    }

    let gaps = gaps();
    let gap_files = gaps["files"].as_object().expect("gap files object");
    let mut exact = Vec::new();
    let mut pinned_gaps = Vec::new();
    for entry in golden_files(&golden) {
        let name = entry["name"].as_str().expect("golden file name");
        let oracle = entry["source"].as_str().expect("golden source");
        let actual = rust.get(name).unwrap_or_else(|| panic!("missing Rust output for {name}"));
        match gap_files.get(name) {
            Some(pinned) => {
                let pinned = pinned.as_str().expect("pinned gap output");
                assert_ne!(actual, oracle, "{name}: stale gap entry (Rust now matches the oracle; remove it from save_source_gaps.json)");
                assert_eq!(
                    actual, pinned,
                    "{name}: Rust output changed while it is still a documented gap; review the new diff and refresh save_source_gaps.json with SAVE_SOURCE_UPDATE_GAPS=1"
                );
                pinned_gaps.push(name.to_string());
            }
            None => {
                if let Some((line, oracle_line, rust_line)) = first_diff(oracle, actual) {
                    assert_eq!(
                        actual, oracle,
                        "{name}: Rust source output no longer matches the oracle and is not a pinned gap (first diff at line {line}: oracle {oracle_line:?} vs rust {rust_line:?})"
                    );
                }
                assert_eq!(actual, oracle, "{name}: Rust source output differs from the oracle");
                exact.push(name.to_string());
            }
        }
    }
    for name in gap_files.keys() {
        assert!(
            golden_files(&golden).iter().any(|entry| entry["name"].as_str() == Some(name.as_str())),
            "gap manifest references unknown golden file: {name}"
        );
    }
    assert_eq!(exact.len() + pinned_gaps.len(), golden_files(&golden).len(), "every golden file is either exact or a pinned gap");
    eprintln!("save source oracle: {}/{} files exact; {} pinned gaps", exact.len(), golden_files(&golden).len(), pinned_gaps.len());
}

#[test]
fn save_source_comments_enabled_mainline_expectations_match_oracle_with_only_documented_gaps() {
    let golden = golden();
    let rust = dump_mainline_rust_files(&golden);

    if std::env::var("SAVE_SOURCE_UPDATE_GAPS").as_deref() == Ok("1") {
        let mut scene = build_scene();
        let default_rust = dump_rust_files(&mut scene, &golden);
        let updated = update_gaps(&golden, &default_rust, &rust);
        std::fs::write(gaps_path(), format!("{}\n", serde_json::to_string_pretty(&updated).expect("pretty gaps"))).expect("write gap manifest");
        eprintln!("updated {}", gaps_path().display());
        return;
    }

    let gaps = gaps();
    let gap_files = gaps["mainline"].as_object().expect("mainline gap files object");
    let expectations = golden["mainlineExpectations"].as_array().expect("mainline expectations");
    let mut exact = Vec::new();
    let mut pinned_gaps = Vec::new();
    for expectation in expectations {
        let name = expectation["file"].as_str().expect("expectation file");
        let oracle = expectation["source"].as_str().expect("expectation source");
        let actual = rust.get(name).unwrap_or_else(|| panic!("missing Rust output for {name}"));
        match gap_files.get(name) {
            Some(pinned) => {
                let pinned = pinned.as_str().expect("pinned gap output");
                assert_ne!(
                    actual, oracle,
                    "{name}: stale mainline gap entry (Rust now matches the comments-enabled oracle; remove it from save_source_gaps.json)"
                );
                assert_eq!(
                    actual, pinned,
                    "{name}: comments-enabled Rust output changed while it is still a documented gap; review the new diff and refresh save_source_gaps.json with SAVE_SOURCE_UPDATE_GAPS=1"
                );
                pinned_gaps.push(name.to_string());
            }
            None => {
                if let Some((line, oracle_line, rust_line)) = first_diff(oracle, actual) {
                    assert_eq!(
                        actual, oracle,
                        "{name}: comments-enabled Rust source output no longer matches the oracle and is not a pinned gap (first diff at line {line}: oracle {oracle_line:?} vs rust {rust_line:?})"
                    );
                }
                assert_eq!(actual, oracle, "{name}: comments-enabled Rust source output differs from the oracle");
                exact.push(name.to_string());
            }
        }
    }
    for name in gap_files.keys() {
        assert!(
            expectations.iter().any(|expectation| expectation["file"].as_str() == Some(name.as_str())),
            "mainline gap manifest references unknown expectation file: {name}"
        );
    }
    assert_eq!(
        exact.len() + pinned_gaps.len(),
        expectations.len(),
        "every comments-enabled expectation is either exact or a pinned gap"
    );
    eprintln!(
        "save source comments-enabled mainline expectations: {}/{} exact; {} pinned gaps",
        exact.len(),
        expectations.len(),
        pinned_gaps.len()
    );
}

#[test]
fn project_source_dump_concatenates_every_file_in_rust_order() {
    let golden = golden();
    let mut scene = build_scene();
    let mut expected = String::new();
    let file_names: Vec<String> = scene.get_files().iter().map(|file| file.get_name(&scene.registry)).collect();
    for name in &file_names {
        let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == *name).expect("project file");
        expected.push_str(&format!("// {name}\n"));
        expected.push_str(&dump_file_to_source(&mut scene, &file));
        expected.push('\n');
    }
    let project = dump_project_source(&mut scene);
    assert_eq!(project, expected, "dump_project_source must concatenate the per-file dumps with // <name> headers");
    for entry in golden_files(&golden) {
        let name = entry["name"].as_str().expect("golden file name");
        assert!(project.contains(&format!("// {name}\n")), "project dump is missing {name}");
    }
    let expected_oracle_exact = ["throw.ts", "type_alias.ts"];
    for name in expected_oracle_exact {
        let entry = golden_files(&golden).iter().find(|entry| entry["name"].as_str() == Some(name)).expect("golden exact file");
        let oracle = entry["source"].as_str().expect("golden source");
        let header = format!("// {name}\n{oracle}\n");
        assert!(project.contains(&header), "project dump must carry the oracle body for {name}");
    }
}

#[test]
fn save_source_oracle_golden_replays_mainline_expectations() {
    let golden = golden();
    assert_eq!(golden["oracleCommit"], locked_commit_short());
    assert_eq!(golden["fixture"], "tests/resources/save");
    assert_eq!(golden["config"]["enableLeadingComments"], false);
    assert_eq!(golden["config"]["inferTypes"], true);
    let files = golden_files(&golden);
    assert_eq!(files.len(), 14, "tests/resources/save holds fourteen source fixtures");
    for entry in files {
        let source = entry["source"].as_str().expect("golden source");
        let name = entry["name"].as_str().expect("golden file name");
        assert_eq!(entry["lines"].as_u64().expect("lines") as usize, source.lines().count(), "{name}: line count");
        assert!(!source.is_empty(), "{name}: oracle source must not be empty");
    }
    let expectations = golden["mainlineExpectations"].as_array().expect("mainline expectations");
    assert_eq!(expectations.len(), 8, "eight mainline whole-file source expectations are replayed");
    let file_hashes: BTreeMap<&str, &str> = files.iter().map(|entry| (entry["name"].as_str().expect("name"), entry["sha256"].as_str().expect("sha256"))).collect();
    for expectation in expectations {
        let file = expectation["file"].as_str().expect("expectation file");
        let hash = expectation["sha256"].as_str().expect("expectation sha256");
        let source = expectation["source"].as_str().expect("expectation source");
        assert!(file_hashes.contains_key(file), "expectation references unknown file {file}");
        assert_eq!(
            expectation["lines"].as_u64().expect("expectation lines") as usize,
            source.lines().count(),
            "{file}: expectation line count"
        );
        assert!(!source.is_empty(), "{file}: expectation source must not be empty");
        let leading = expectation["leadingComments"].as_bool().expect("leadingComments");
        let infer = expectation["inferTypes"].as_bool().expect("inferTypes");
        if !leading && infer {
            assert_eq!(hash, file_hashes[file], "{file}: mainline expectation must equal the default-config oracle");
        }
    }
}
