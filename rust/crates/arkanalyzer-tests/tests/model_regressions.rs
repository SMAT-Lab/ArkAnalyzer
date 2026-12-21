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
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;
use std::path::Path;

fn build(fixture: &str) -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources").join(fixture);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn dump(scene: &mut Scene, file_name: &str) -> String {
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry).contains(file_name)).expect("fixture file");
    dump_file_to_ir(scene, &file)
}

#[test]
fn enum_lowercase_member_access_is_synthesised() {
    let mut scene = build("save");
    let enums = dump(&mut scene, "enums.ts");
    assert!(enums.contains("newarray (unknown)[3]"), "enum array element type:\n{enums}");
    assert!(enums.contains("ViewTreeNodeType.<@save/enums.ts: ViewTreeNodeType.systemComponent>"), "enum member access:\n{enums}");
}

#[test]
fn parameter_property_defaults_and_optional_order() {
    let mut scene = build("model");
    let text = dump(&mut scene, "ClassWithConstructor.ts");
    assert!(text.contains("ClassWithParamProperty.a> = 123"), "default initialiser:\n{text}");
    let constructor = text.split("constructor(a?: number").nth(1).expect("constructor");
    let label2 = constructor.split("label2:").nth(1).expect("merge block");
    assert!(
        label2.trim_start().starts_with("this.<@model/class/ClassWithConstructor.ts: ClassWithParamProperty.d> = d"),
        "optional assignment order:\n{label2}"
    );
}
