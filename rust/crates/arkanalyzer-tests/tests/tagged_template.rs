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

#[test]
fn tagged_template_lowers_to_arrays_and_call() {
    let mut scene = build("arkIRTransformer");
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).contains("LiteralExpressionTest.ts"))
        .expect("fixture file");
    let text = dump_file_to_ir(&mut scene, &file);
    assert!(text.contains("myTag(any, any[])"), "missing tagged call:\n{text}");
    assert!(text.contains("newarray (string)[3]"), "missing cooked string array:\n{text}");
    assert!(text.contains("newarray (any)[2]"), "missing expression array:\n{text}");
}

#[test]
fn enum_member_array_is_unknown() {
    let mut scene = build("save");
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry).contains("enums.ts")).expect("fixture file");
    let text = dump_file_to_ir(&mut scene, &file);
    assert!(text.contains("newarray (unknown)[3]"), "expected unknown enum array:\n{text}");
}
