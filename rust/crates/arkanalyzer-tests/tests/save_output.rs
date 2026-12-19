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

mod common;

use common::{build_scene, file};

#[test]
fn text_dump_contains_model_elements() {
    let mut scene = build_scene();
    let main = file(&scene, "main.ts");
    let text = arkanalyzer::dump_file_to_ir(&mut scene, &main);
    assert!(text.contains("class Derived"));
    assert!(text.contains("compute(x: number): number"));
    assert!(text.contains("label0:"));
}

#[test]
fn dot_dump_is_graphviz() {
    let mut scene = build_scene();
    let main = file(&scene, "main.ts");
    let dot = arkanalyzer::dump_file_to_dot(&mut scene, &main);
    assert!(dot.starts_with("digraph"));
    assert!(dot.trim_end().ends_with('}'));
}

#[test]
fn json_dump_is_valid_and_structured() {
    let mut scene = build_scene();
    let main = file(&scene, "main.ts");
    let json = arkanalyzer::dump_file_to_json(&mut scene, &main);
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(value["signature"]["fileName"], "main.ts");
    assert!(value["namespaces"].as_array().is_some_and(|namespaces| !namespaces.is_empty()));
}

#[test]
fn project_dumps_cover_all_project_files() {
    let mut scene = build_scene();
    let text = arkanalyzer::dump_project_text(&mut scene);
    assert!(text.contains("class Helper"));
    assert!(text.contains("class Derived"));
    let json = arkanalyzer::dump_project(&mut scene, arkanalyzer::DumpFormat::Json).expect("json dump");
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert!(value["files"].as_array().is_some_and(|files| files.len() >= 2));
}
