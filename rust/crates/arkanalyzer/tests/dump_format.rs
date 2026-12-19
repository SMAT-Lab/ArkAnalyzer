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

use arkanalyzer::{DumpFormat, Scene, SceneConfig, dump_file, dump_project};

#[test]
fn dump_format_text_and_dot_are_available() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../arkanalyzer-core/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().next().expect("project file");

    let text = dump_file(&mut scene, &file, DumpFormat::Text).expect("text dump");
    assert!(text.contains("class %dflt"));
    let dot = dump_file(&mut scene, &file, DumpFormat::Dot).expect("dot dump");
    assert!(dot.starts_with("digraph"));
    let json = dump_project(&mut scene, DumpFormat::Json).expect("json dump");
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert!(value["files"].as_array().is_some_and(|files| !files.is_empty()));
}

#[test]
fn missing_paths_return_errors() {
    assert!(arkanalyzer::load_scene_config("/nonexistent/arkanalyzer-config.json").is_err());
    let config = SceneConfig::new(None);
    let mut scene = Scene::new();
    assert!(matches!(arkanalyzer::try_build_scene_from_project_dir(&mut scene, &config), Err(arkanalyzer::ArkError::Config(_))));
}
