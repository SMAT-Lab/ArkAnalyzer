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
use std::path::{Path, PathBuf};

fn resource(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources").join(relative)
}

#[test]
fn builds_a_scene_from_a_single_file() {
    let single_file = resource("inferType/Target.ets");
    let project_dir = single_file.parent().expect("parent directory");
    let mut config = SceneConfig::new(None);
    config.build_config("must", &project_dir.to_string_lossy(), Vec::new(), Some(&[single_file.to_string_lossy().to_string()]));
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let names: Vec<String> = scene.get_files().into_iter().map(|file| file.get_name(&scene.registry)).collect();
    assert!(names.iter().any(|name| name == "Target.ets"), "{names:?}");
}

#[test]
fn builds_a_project_scene_with_anonymous_classes() {
    let project = resource("anonymous");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    assert_eq!(scene.get_classes().len(), 2);
    assert_eq!(scene.get_methods().len(), 6);
}
