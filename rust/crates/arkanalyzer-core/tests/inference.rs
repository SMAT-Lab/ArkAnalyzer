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

use arkanalyzer_core::base::r#type::predicates::is_unclear;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

#[test]
fn infers_unknown_local_and_method_return() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_infer_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "class C {\n  m() {\n    let x: unknown;\n    x = 1;\n    return x;\n  }\n}\n").unwrap();

    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);

    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "C").expect("class C");
    let method = class.get_method_with_name(&scene.registry, "m").expect("method m");
    let return_type = method.get_signature(&scene.registry).expect("signature").method_sub_signature.return_type_id;
    assert!(!is_unclear(return_type));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn infers_untyped_field_from_assignment() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_infer_field_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "class C {\n  f;\n  m() {\n    this.f = 1;\n    return this.f;\n  }\n}\n").unwrap();

    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let number_type = scene.registry.number_type_id();
    scene.infer_types(1);

    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "C").expect("class C");
    let field = class.get_field_with_name(&mut scene.registry, "f").expect("field f");
    assert_eq!(field.get_type_id(&scene.registry), number_type);
    let method = class.get_method_with_name(&scene.registry, "m").expect("method m");
    assert_eq!(method.get_signature(&scene.registry).expect("signature").method_sub_signature.return_type_id, number_type);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn infers_instance_invoke_return_type() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_infer_invoke_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("main.ts"),
        "class A {\n  m() {\n    return 1;\n  }\n}\nclass B {\n  n() {\n    let a = new A();\n    return a.m();\n  }\n}\n",
    )
    .unwrap();

    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let number_type = scene.registry.number_type_id();
    scene.infer_types(1);

    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "B").expect("class B");
    let method = class.get_method_with_name(&scene.registry, "n").expect("method n");
    assert_eq!(method.get_signature(&scene.registry).expect("signature").method_sub_signature.return_type_id, number_type);
    let _ = std::fs::remove_dir_all(&root);
}
