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

mod common;

use common::{build_scene, class, file};

#[test]
fn builds_project_files_and_sdk_declarations() {
    let scene = build_scene();
    assert_eq!(arkanalyzer::project_file_names(&scene), vec!["helper.ts", "main.ts"]);
    assert_eq!(scene.get_files().len(), 2);
    assert!(!scene.get_sdk_files().is_empty());
    assert!(arkanalyzer::file_count(&scene) > scene.get_files().len());
}

#[test]
fn exposes_classes_interfaces_and_namespaces() {
    let scene = build_scene();
    let names: Vec<String> = scene.get_classes().iter().map(|class| class.get_name(&scene.registry)).collect();
    for expected in ["Helper", "Shape", "Base", "Derived"] {
        assert!(names.contains(&expected.to_string()), "missing class {expected}");
    }
    assert_eq!(class(&scene, "Shape").get_category(), 2);
    let namespaces = scene.get_namespaces();
    assert_eq!(namespaces.len(), 1);
    assert_eq!(namespaces[0].get_name(&scene.registry), "Ns");
    assert_eq!(namespaces[0].get_classes(&scene.registry).len(), 2);
}

#[test]
fn default_class_holds_top_level_functions() {
    let scene = build_scene();
    let default_class = scene
        .get_classes()
        .into_iter()
        .find(|class| class.is_default_ark_class(&scene.registry) && class.get_methods(&scene.registry, true).iter().any(|method| method.get_name(&scene.registry) == "compute"))
        .expect("default class of main.ts");
    let methods: Vec<String> = default_class.get_methods(&scene.registry, true).iter().map(|method| method.get_name(&scene.registry)).collect();
    assert!(methods.contains(&"compute".to_string()));
    assert!(methods.contains(&"main".to_string()));
}

#[test]
fn records_imports_and_exports() {
    let scene = build_scene();
    let main = file(&scene, "main.ts");
    let imports = main.get_import_infos();
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].import_clause_name, "Helper");
    assert_eq!(imports[0].import_from.as_deref(), Some("./helper"));
    assert!(main.get_export_infos().len() >= 4);
}

#[test]
fn inheritance_and_interfaces_are_exposed() {
    let scene = build_scene();
    let derived = class(&scene, "Derived");
    assert_eq!(derived.get_super_class_name(), "Base");
    assert_eq!(derived.get_implemented_interface_names(), vec!["Shape".to_string()]);
    assert!(derived.heritage_classes.contains_key("Base"));
}

#[test]
fn clear_resets_scene() {
    let mut scene = build_scene();
    assert!(!scene.get_classes().is_empty());
    scene.clear();
    assert!(scene.get_files().is_empty());
    assert!(scene.get_classes().is_empty());
    assert!(scene.get_methods().is_empty());
}
