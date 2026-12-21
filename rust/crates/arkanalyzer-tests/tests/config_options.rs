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

use arkanalyzer::{Scene, SceneConfig};
use common::{any_method, fixture_dir};

fn build_with(configure: impl FnOnce(&mut SceneConfig)) -> Scene {
    let mut config = SceneConfig::new(None);
    configure(&mut config);
    config.build_from_project_dir(fixture_dir(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn disabling_method_body_build_skips_default_class_bodies() {
    let scene = build_with(|config| config.options.enable_method_body_build = false);
    let file_default_classes: Vec<i32> = scene.get_files().iter().map(|file| file.default_class_id).collect();
    let default_methods: Vec<_> = scene
        .get_methods()
        .into_iter()
        .filter(|method| method.get_name(&scene.registry) == "%dflt" && file_default_classes.contains(&method.declaring_class_id))
        .collect();
    assert!(!default_methods.is_empty());
    assert!(default_methods.iter().all(|method| method.get_body().is_none()));
    assert!(any_method(&scene, "compute").get_body().is_some());

    let enabled = build_with(|_| {});
    assert!(enabled.cfgs.len() > scene.cfgs.len());
}

#[test]
fn disabling_built_in_skips_sdk_files() {
    let scene = build_with(|config| config.options.enable_built_in = false);
    assert!(scene.get_sdk_files().is_empty());
    assert_eq!(scene.get_files().len(), 2);
}
