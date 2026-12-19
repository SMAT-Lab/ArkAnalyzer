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

#[test]
fn facade_exposes_scene_and_config() {
    let config = arkanalyzer::SceneConfig::new(None);
    assert!(config.get_target_project_name().is_empty());
    let _scene = arkanalyzer::Scene::new();
}

#[test]
fn facade_exposes_source_and_view_tree_printers() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../arkanalyzer-core/tests/fixtures/query");
    let mut config = arkanalyzer::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer::Scene::new();
    scene.build_scene_from_project_dir(&config);

    let source = arkanalyzer::dump_project_source(&mut scene);
    assert!(source.contains("class Foo"), "{source}");

    let file = scene.get_file_by_name("project.ts").expect("file");
    assert!(arkanalyzer::dump_file_to_source(&mut scene, &file).contains("class Foo"));

    let class = scene.get_class_with_name("Foo").expect("class");
    let tree = arkanalyzer::graph::view_tree_builder::build_view_tree_for_class(&scene, &class);
    let json: serde_json::Value = serde_json::from_str(&arkanalyzer::dump_view_tree_to_json(&tree)).expect("json");
    assert!(json.get("root").is_some());
    assert!(json["root"].is_null(), "a plain class has no ArkUI tree");
    assert!(arkanalyzer::dump_view_tree_to_dot(&tree).is_empty());
}

#[test]
fn facade_exposes_the_columnar_scene_snapshot() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../arkanalyzer-core/tests/fixtures/query");
    let mut config = arkanalyzer::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer::Scene::new();
    scene.build_scene_from_project_dir(&config);

    let snapshot: serde_json::Value = serde_json::from_str(&arkanalyzer::dump_scene_snapshot(&scene, false)).expect("json");
    assert_eq!(snapshot["version"], 1);
    assert_eq!(snapshot["counts"]["files"], scene.get_files().len());
    assert!(snapshot["methods"]["signature"].as_array().unwrap().iter().any(|value| value.as_str().unwrap_or("").contains("bar(")));
}
