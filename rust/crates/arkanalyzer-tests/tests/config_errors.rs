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

use arkanalyzer::{ArkError, Scene, SceneConfig};
use common::fixture_dir;

#[test]
fn defaults_are_project_ready() {
    let config = SceneConfig::new(None);
    assert!(config.options.enable_built_in);
    assert!(config.options.enable_method_body_build);
    assert!(config.options.support_file_exts.contains(&".ets".to_string()));
    assert!(config.options.support_file_exts.contains(&".ts".to_string()));
    assert!(config.get_target_project_name().is_empty());
    assert!(config.get_project_files().is_empty());
}

#[test]
fn build_from_project_dir_fills_config() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(fixture_dir(), &["extra".to_string()]);
    assert_eq!(config.get_target_project_name(), "scene");
    assert_eq!(config.get_project_files().len(), 2);
    assert_eq!(config.include_dirs, vec!["extra".to_string()]);
}

#[test]
fn json_config_builds_scene() {
    let dir = std::env::temp_dir().join(format!("arkanalyzer_config_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let config_path = dir.join("arkanalyzer.json");
    let project = serde_json::to_string(fixture_dir()).expect("project path");
    let body = format!(r#"{{"targetProjectName":"scene","targetProjectDirectory":{project},"options":{{"enableBuiltIn":true}}}}"#);
    std::fs::write(&config_path, body).expect("write config");

    let config = arkanalyzer::load_scene_config(config_path.to_str().expect("config path")).expect("load config");
    assert_eq!(config.get_target_project_name(), "scene");
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    assert_eq!(scene.get_files().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_project_reports_io_error() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir("/nonexistent/arkanalyzer-project", &[]);
    let mut scene = Scene::new();
    let error = scene.try_build_scene_from_project_dir(&config).expect_err("missing project");
    assert!(matches!(error, ArkError::Io(_)));
}

#[test]
fn empty_directory_reports_config_error() {
    let mut scene = Scene::new();
    let error = scene.try_build_scene_from_project_dir(&SceneConfig::new(None)).expect_err("empty directory");
    assert!(matches!(error, ArkError::Config(_)));
}

#[test]
fn missing_config_file_reports_io_error() {
    let error = arkanalyzer::load_scene_config("/nonexistent/arkanalyzer-config.json").expect_err("missing config");
    assert!(matches!(error, ArkError::Io(_)));
}
