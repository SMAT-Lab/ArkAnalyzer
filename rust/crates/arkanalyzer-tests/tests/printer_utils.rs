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
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::registry::Registry;
use std::path::Path;

#[test]
fn renders_primitive_and_unknown_types() {
    let mut registry = Registry::new();
    let string_id = registry.string_type_id();
    let void_id = registry.void_type_id();
    let unknown_id = registry.unknown_type_id();
    assert_eq!(type_to_string(&registry, string_id), "string");
    assert_eq!(type_to_string(&registry, void_id), "void");
    assert_eq!(type_to_string(&registry, unknown_id), "unknown");
}

#[test]
fn renders_array_dimensions() {
    let mut registry = Registry::new();
    let string_id = registry.string_type_id();
    let unknown_id = registry.unknown_type_id();
    let single = registry.array_type_id(string_id, 1, None);
    let double = registry.array_type_id(unknown_id, 2, None);
    assert_eq!(type_to_string(&registry, single), "string[]");
    assert_eq!(type_to_string(&registry, double), "unknown[][]");
}

#[test]
fn renders_a_class_type_by_name() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/cfg/increment");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().next().expect("project file");
    let class = file.get_classes(&scene.registry).into_iter().next().expect("class");
    let signature = class.get_signature(&scene.registry).clone();
    let type_id = scene.registry.class_type_id(&signature, None);
    let text = type_to_string(&scene.registry, type_id);
    assert!(text.contains(&class.get_name(&scene.registry)), "class type must render its name, got {text}");
}

#[test]
fn joins_type_lists_with_the_requested_separator() {
    let mut registry = Registry::new();
    let void_id = registry.void_type_id();
    let string_id = registry.string_type_id();
    let unknown_id = registry.unknown_type_id();
    let types = [void_id, string_id, unknown_id];
    let joined = types.iter().map(|&id| type_to_string(&registry, id)).collect::<Vec<String>>();
    assert_eq!(joined.join(", "), "void, string, unknown");
    assert_eq!(joined.join("@"), "void@string@unknown");
}
