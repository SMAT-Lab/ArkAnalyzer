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
use arkanalyzer_core::save::dump_file_to_dot;
use serde_json::Value;
use std::path::Path;

const GOLDEN: &str = include_str!("save_dot_expect/save_dots.json");
const LOCK: &str = include_str!("../../../oracle.lock.json");

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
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

#[test]
fn dot_dump_matches_mainline_oracle_for_every_save_fixture() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("valid save DOT oracle golden");
    assert_eq!(golden["oracleCommit"], locked_commit_short());
    assert_eq!(golden["fixture"], "tests/resources/save");
    assert_eq!(golden["config"]["enableLeadingComments"], false);
    assert_eq!(golden["config"]["inferTypes"], true);
    let files = golden["files"].as_array().expect("golden files");
    assert_eq!(files.len(), 14, "tests/resources/save holds fourteen DOT fixtures");
    let mut scene = build_scene();
    for entry in files {
        let name = entry["name"].as_str().expect("golden file name");
        let expected = entry["source"].as_str().expect("golden DOT source");
        let file = scene
            .get_files()
            .into_iter()
            .find(|file| file.get_name(&scene.registry) == name)
            .unwrap_or_else(|| panic!("Rust scene has no save file {name}"));
        let actual = dump_file_to_dot(&mut scene, &file);
        assert_eq!(actual, expected, "{name}: Rust DOT must match the mainline DotFilePrinter byte for byte");
        assert_eq!(entry["lines"].as_u64().expect("golden lines") as usize, actual.lines().count(), "{name}: line count");
    }
}

#[test]
fn dot_dump_separates_empty_cfg_methods_as_empty_subgraphs() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("valid save DOT oracle golden");
    let mut scene = build_scene();
    let files = golden["files"].as_array().expect("golden files");
    let throw_entry = files.iter().find(|entry| entry["name"].as_str() == Some("throw.ts")).expect("throw.ts golden");
    let expected = throw_entry["source"].as_str().expect("throw.ts DOT");
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "throw.ts").expect("throw.ts");
    let actual = dump_file_to_dot(&mut scene, &file);
    assert_eq!(actual, expected);
    assert!(actual.starts_with("digraph \"throw.ts\" {\nsubgraph \"cluster_"), "{actual}");
    assert!(
        actual.contains("\n  Node33580 [label=\"id:0\n      this = this: @save/throw.ts: %dflt\n      return\"];\n}\n"),
        "{actual}"
    );
    let classes_entry = files.iter().find(|entry| entry["name"].as_str() == Some("classes.ets")).expect("classes.ets golden");
    let classes_expected = classes_entry["source"].as_str().expect("classes.ets DOT");
    let classes_file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "classes.ets").expect("classes.ets");
    let classes_actual = dump_file_to_dot(&mut scene, &classes_file);
    assert_eq!(classes_actual, classes_expected);
    assert!(
        classes_actual.contains("subgraph \"cluster_@save/classes.ets: StringValidator.isAcceptable(string)\" {\n  label=\"@save/classes.ets: StringValidator.isAcceptable(string)\";\n}\n"),
        "methods without a CFG must still emit an empty subgraph: {classes_actual}"
    );
}
