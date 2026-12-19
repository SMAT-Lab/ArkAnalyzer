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

#![allow(dead_code)]

use arkanalyzer::{ArkClass, ArkFile, ArkMethod, Scene, SceneConfig};

pub fn fixture_dir() -> &'static str {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene")
}

pub fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(fixture_dir(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

pub fn file(scene: &Scene, name: &str) -> ArkFile {
    scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("file {name} not found"))
}

pub fn class(scene: &Scene, name: &str) -> ArkClass {
    scene
        .get_classes()
        .into_iter()
        .find(|class| class.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("class {name} not found"))
}

pub fn method(scene: &Scene, class_name: &str, method_name: &str) -> ArkMethod {
    class(scene, class_name)
        .get_methods(&scene.registry, true)
        .into_iter()
        .find(|method| method.get_name(&scene.registry) == method_name)
        .unwrap_or_else(|| panic!("method {class_name}::{method_name} not found"))
}

pub fn any_method(scene: &Scene, method_name: &str) -> ArkMethod {
    scene
        .get_methods()
        .into_iter()
        .find(|method| method.get_name(&scene.registry) == method_name)
        .unwrap_or_else(|| panic!("method {method_name} not found"))
}
