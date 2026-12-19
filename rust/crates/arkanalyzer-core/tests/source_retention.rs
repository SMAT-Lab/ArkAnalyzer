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

fn build(retain_source: bool) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    config.options.save_source_code_by_default = retain_source;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn source_is_dropped_by_default_and_reloaded_on_demand() {
    let scene = build(false);
    let file = scene.get_file_by_name("project.ts").expect("file");
    assert!(file.get_source_code().is_none(), "the build must not retain the source text");
    let code = file.load_code().expect("lazy code");
    assert!(code.contains("class Foo"));
    assert!(file.get_line_starts().is_some(), "line starts stay for positions");
}

#[test]
fn models_can_still_slice_source_after_the_file_cache_is_dropped() {
    let scene = build(false);
    let class = scene.get_class_with_name("Foo").expect("class");
    assert!(class.get_code(&scene.registry).expect("class code").contains("class Foo"));
    let method = scene.get_method_with_name("bar").expect("method");
    assert!(method.get_code(&scene.registry).expect("method code").contains("return this.field"));
}

#[test]
fn retaining_source_keeps_the_cached_text() {
    let scene = build(true);
    let file = scene.get_file_by_name("project.ts").expect("file");
    assert!(file.get_source_code().is_some());
    assert_eq!(file.load_code().as_deref(), file.get_source_code());
}
