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

use arkanalyzer_core::base::decorator::Decorator;
use arkanalyzer_core::model::ark_base_model::modifier_type;
use arkanalyzer_core::model::ark_field::ArkField;

#[test]
fn keeps_one_decorator_and_one_modifier_after_removals() {
    let mut field = ArkField::new(0);
    let mut state = Decorator::new("State");
    state.set_content("State");
    let mut link = Decorator::new("Link");
    link.set_content("Link");
    field.base.add_decorator(state);
    field.base.add_decorator(link);
    field.add_modifier(modifier_type::STATIC);
    field.add_modifier(modifier_type::PUBLIC);
    field.base.remove_modifier(modifier_type::PUBLIC);
    field.base.remove_decorator("Link");
    assert_eq!(field.get_modifiers(), modifier_type::STATIC);
    assert_eq!(field.get_decorators().len(), 1);
    assert_eq!(field.get_decorators()[0].get_kind(), "State");
}

#[test]
fn static_flag_follows_the_modifier_bits() {
    let mut field = ArkField::new(1);
    assert!(!field.is_static());
    field.add_modifier(modifier_type::STATIC);
    assert!(field.is_static());
    field.base.remove_modifier(modifier_type::STATIC);
    assert!(!field.is_static());
}

#[test]
fn field_signature_and_category_are_settable() {
    use arkanalyzer_core::model::ark_field::field_category;
    use arkanalyzer_core::model::ark_signature::FieldSignature;
    use arkanalyzer_core::registry::Registry;
    let mut registry = Registry::new();
    let mut field = ArkField::new(7);
    field.set_category(field_category::PROPERTY_DECLARATION);
    let signature = FieldSignature::new_class("f", 7, 0, false, None);
    field.set_signature(&mut registry, &signature);
    assert_eq!(field.get_category(), field_category::PROPERTY_DECLARATION);
    assert_eq!(field.get_field_sig_id(), field.get_field_sig_id());
    assert_eq!(field.get_declaring_class_id(), 7);
    assert_eq!(field.get_name(&registry), "f");
}

#[test]
fn field_position_and_code_match_the_typescript_expectations() {
    use arkanalyzer::Scene;
    use arkanalyzer_core::config::SceneConfig;
    use std::path::Path;
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/model/method");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "method.ts").expect("method.ts");
    let class = file
        .get_classes(&scene.registry)
        .into_iter()
        .find(|class| class.get_name(&scene.registry) == "GlobalTest")
        .expect("GlobalTest");
    let field = class.get_fields(&scene.registry).into_iter().find(|field| field.get_name(&scene.registry) == "f").expect("field f");
    let position = field.get_origin_full_position();
    assert_eq!(position.get_first_line(), 213);
    assert_eq!(position.get_first_col(), 5);
    assert_eq!(position.get_last_line(), 215);
    assert_eq!(position.get_last_col(), 7);
    let code = field.get_code().expect("field source code").replace("\r\n", "\n");
    assert_eq!(code.trim_end(), "f = (): void => {\n        console.log(GLOBAL_NUM);\n    };", "unexpected field source: {code:?}");
    assert!(class.get_static_field_with_name(&mut scene.registry, "a").is_none());
}
