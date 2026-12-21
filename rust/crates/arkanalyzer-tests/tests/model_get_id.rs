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
use std::path::Path;

fn game_class(scene: &Scene) -> arkanalyzer_core::model::ark_class::ArkClass {
    scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "TestClass").expect("TestClass")
}

fn class_scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/model/class");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn file_and_class_ids_match_their_signature_ids() {
    let scene = class_scene();
    let file = scene.get_files().into_iter().next().expect("project file");
    assert_eq!(file.get_id(), file.get_file_sig_id());
    let class = game_class(&scene);
    assert_eq!(class.get_id(), class.get_class_sig_id());
    assert!(class.get_id() > 0);
}

#[test]
fn ids_resolve_back_to_the_same_model_instance() {
    let scene = class_scene();
    let file = scene.get_files().into_iter().next().expect("project file");
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "TestClass").expect("TestClass");
    let by_id = scene.registry.class_sig_canonicalizer.get_model(class.get_id() as usize).expect("class model");
    assert_eq!(by_id.get_class_sig_id(), class.get_class_sig_id());
    assert_eq!(scene.get_class(class.get_id()).map(|c| c.get_class_sig_id()), Some(class.get_class_sig_id()));
    assert_eq!(scene.get_file(file.get_id()).map(|f| f.get_file_sig_id()), Some(file.get_file_sig_id()));
}

#[test]
fn fields_and_methods_expose_signature_backed_ids() {
    let scene = class_scene();
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "TestClass").expect("TestClass");
    let mut field_count = 0;
    for field in class.get_fields(&scene.registry) {
        assert_eq!(field.get_id(), field.get_field_sig_id());
        assert!(scene.registry.field_sig_canonicalizer.get_model(field.get_id().max(0) as usize).is_some());
        field_count += 1;
    }
    let mut method_count = 0;
    for method in class.get_methods(&scene.registry, false) {
        if let Some(id) = method.get_method_sig_id() {
            assert!(scene.registry.method_sig_canonicalizer.get_model(id as usize).is_some());
            method_count += 1;
        }
    }
    assert!(field_count > 0 || method_count > 0);
}
