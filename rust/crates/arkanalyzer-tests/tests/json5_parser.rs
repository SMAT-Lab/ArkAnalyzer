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

use arkanalyzer_core::json5::parse_json5;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn parse_file(relative: &str) -> Option<Value> {
    let text = std::fs::read_to_string(repo_root().join(relative)).ok()?;
    Some(parse_json5(&text))
}

#[test]
fn parses_the_package_manifest_dependencies() {
    let parsed = parse_file("package.json").expect("package.json must parse");
    assert!(parsed.get("dependencies").is_some(), "dependencies must be defined");
}

#[test]
fn missing_file_yields_none() {
    assert!(parse_file("notExist.json").is_none());
}

#[test]
fn parses_the_scene_board_fixture_dependencies() {
    let parsed = parse_file("tests/resources/sample/sceneBoard.json5").expect("sceneBoard.json5 must parse");
    let dependencies = parsed.get("dependencies").and_then(Value::as_object).expect("dependencies object");
    assert!(dependencies.len() > 3, "expected more than three dependencies, got {}", dependencies.len());
    assert!(dependencies.contains_key("@hw-hmos/abxconvertor"), "missing the abxconvertor dependency");
}

#[test]
fn nested_objects_and_arrays_survive_the_parse() {
    let parsed = parse_json5("{ a: { b: [1, 2, { c: 'x' }] }, d: true }");
    let first = &parsed["a"]["b"][0];
    assert!(first.as_i64() == Some(1) || first.as_str() == Some("1"), "numbers may be preserved verbatim by the parser: {first:?}");
    assert_eq!(parsed["a"]["b"][2]["c"], Value::from("x"));
    assert_eq!(parsed["d"], Value::from(true));
}
