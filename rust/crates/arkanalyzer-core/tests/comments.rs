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

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/comments/project");

fn build(enable: bool) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    config.options.enable_leading_comments = enable;
    config.options.enable_trailing_comments = enable;
    config.options.enable_jsdoc = enable;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn comments_are_off_by_default() {
    let scene = build(false);
    let class = scene.get_class_with_name("Calculator").expect("class");
    assert!(class.get_comments().is_empty());
    assert!(class.get_jsdoc().is_empty());
}

#[test]
fn leading_comments_are_attached_to_models() {
    let scene = build(true);
    let class = scene.get_class_with_name("Calculator").expect("class");
    let class_comment = class
        .get_comments()
        .into_iter()
        .find(|comment| comment.content.contains("Calculator accumulates values."))
        .expect("class comment");
    assert!(class_comment.content.contains("Calculator accumulates values."), "{}", class_comment.content);

    let method = scene.get_method_with_name("add").expect("method");
    let method_comment = method.get_comments().first().cloned().expect("method comment");
    assert!(method_comment.content.contains("Adds a value to the total."), "{}", method_comment.content);

    let field = class.get_fields(&scene.registry).into_iter().next().expect("field");
    let field_comment = field.get_comments().first().cloned().expect("field comment");
    assert!(field_comment.content.contains("The running total."), "{}", field_comment.content);
}

#[test]
fn jsdoc_is_parsed_into_description_params_and_returns() {
    let scene = build(true);
    let method = scene.get_method_with_name("add").expect("method");
    let blocks = method.get_jsdoc();
    let block = blocks.first().expect("jsdoc");
    assert!(block.description.contains("Adds a value to the total."), "{}", block.description);
    assert_eq!(block.params.len(), 1);
    assert_eq!(block.params[0].name, "value");
    assert_eq!(block.params[0].type_.as_deref(), Some("number"));
    assert!(block.params[0].description.contains("the value to add"));
    assert_eq!(block.returns.len(), 1);
    assert_eq!(block.returns[0].type_.as_deref(), Some("number"));
}

#[test]
fn comments_respect_the_per_option_switches() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    config.options.enable_leading_comments = true;
    config.options.enable_jsdoc = false;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let method = scene.get_method_with_name("add").expect("method");
    assert!(!method.get_comments().is_empty());
    assert!(method.get_jsdoc().is_empty());
}
