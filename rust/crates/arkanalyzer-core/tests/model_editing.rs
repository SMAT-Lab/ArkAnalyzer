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
use arkanalyzer_core::scene::Scene;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn remove_method_unlinks_the_class_index_and_the_registry() {
    let mut scene = build_scene();
    let method = scene.get_method_with_name("bar").expect("method bar");
    let method_id = method.get_method_sig_id().expect("method id");

    assert!(scene.remove_method(method_id));
    assert!(scene.get_method(method_id).is_none());
    let class = scene.get_class_with_name("Foo").expect("class");
    assert!(class.get_method_with_name(&scene.registry, "bar").is_none());
    assert!(!scene.remove_method(method_id));
}

#[test]
fn remove_static_method_uses_the_static_index() {
    let mut scene = build_scene();
    let method = scene.get_static_method_with_name("create").expect("static method");
    let method_id = method.get_method_sig_id().expect("method id");

    assert!(scene.remove_method(method_id));
    let class = scene.get_class_with_name("Foo").expect("class");
    assert!(class.get_static_method_with_name(&scene.registry, "create").is_none());
}

#[test]
fn remove_field_unlinks_the_class_and_the_registry() {
    let mut scene = build_scene();
    let class = scene.get_class_with_name("Foo").expect("class");
    let field = class.get_fields(&scene.registry).into_iter().next().expect("field");
    let field_id = field.get_field_sig_id();

    assert!(scene.remove_field(field_id));
    assert!(scene.registry.field_sig_canonicalizer.get_model(field_id as usize).is_none());
    let class = scene.get_class_with_name("Foo").expect("class");
    assert!(class.get_fields(&scene.registry).is_empty());
    assert!(!scene.remove_field(field_id));
}

#[test]
fn remove_class_unlinks_the_file_and_the_registry() {
    let mut scene = build_scene();
    let class = scene.get_class_with_name("Baz").expect("class Baz");
    let class_id = class.get_class_sig_id();
    let file = scene.get_file_by_name("project.ts").expect("file");
    assert!(file.get_classes(&scene.registry).iter().any(|candidate| candidate.get_class_sig_id() == class_id));

    assert!(scene.remove_class(class_id));
    assert!(scene.get_class(class_id).is_none());
    let file = scene.get_file_by_name("project.ts").expect("file");
    assert!(file.get_classes(&scene.registry).iter().all(|candidate| candidate.get_class_sig_id() != class_id));
}

#[test]
fn remove_file_drops_it_from_the_registry_and_the_build_order() {
    let mut scene = build_scene();
    let file = scene.get_file_by_name("project.ts").expect("file");
    let file_id = file.get_file_sig_id();

    assert!(scene.remove_file(file_id));
    assert!(scene.get_file(file_id).is_none());
    assert!(scene.get_files().is_empty());
    assert!(!scene.remove_file(file_id));
}

#[test]
fn compact_keeps_the_models_queryable() {
    let mut scene = build_scene();
    scene.compact_occupied_memory();
    assert!(scene.get_class_with_name("Foo").is_some());
    assert!(scene.get_method_with_name("bar").is_some());
    assert!(scene.get_file_by_name("project.ts").is_some());

    let method_id = scene.get_method_with_name("bar").expect("method").get_method_sig_id().expect("id");
    assert!(scene.remove_method(method_id));
    scene.compact_occupied_memory();
    assert!(scene.get_method(method_id).is_none());
}
