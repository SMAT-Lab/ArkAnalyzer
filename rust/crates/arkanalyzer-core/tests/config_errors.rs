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
use arkanalyzer_core::error::ArkError;
use arkanalyzer_core::scene::Scene;

#[test]
fn invalid_config_reports_errors() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_config_errors_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let missing = root.join("missing.json");
    let mut config = SceneConfig::new(None);
    assert!(matches!(config.try_build_from_json(missing.to_str().unwrap()), Err(ArkError::Io(_))));

    let invalid = root.join("invalid.json");
    std::fs::write(&invalid, "{ not-json").unwrap();
    assert!(matches!(config.try_build_from_json(invalid.to_str().unwrap()), Err(ArkError::Config(_))));

    let empty = root.join("empty.json");
    std::fs::write(&empty, "{}").unwrap();
    assert!(matches!(config.try_build_from_json(empty.to_str().unwrap()), Err(ArkError::Config(_))));

    let mut scene = Scene::new();
    let empty_config = SceneConfig::new(None);
    assert!(matches!(scene.try_build_scene_from_project_dir(&empty_config), Err(ArkError::Config(_))));

    let mut unreadable = SceneConfig::new(None);
    unreadable.build_from_project_dir(root.to_str().unwrap(), &[]);
    let canonical_root = std::fs::canonicalize(&root).unwrap();
    unreadable.project_files.push(canonical_root.join("missing.ts").to_string_lossy().to_string());
    let mut scene = Scene::new();
    assert!(matches!(scene.try_build_scene_from_project_dir(&unreadable), Err(ArkError::Io(_))));

    std::fs::write(root.join("main.ts"), "const x = ;").unwrap();
    let mut syntax = SceneConfig::new(None);
    syntax.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    assert!(matches!(scene.try_build_scene_from_project_dir(&syntax), Err(ArkError::Parse(_))));
    let _ = std::fs::remove_dir_all(&root);
}
