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

use arkanalyzer_core::base::ids::MethodId;
use arkanalyzer_core::base::ir::ValueData;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::module_builder::discover_project_modules;
use arkanalyzer_core::registry::Registry;
use arkanalyzer_core::scene::Scene;
use std::collections::HashSet;

fn reference_method_ids(reg: &Registry, class: &ArkClass, generated: bool) -> Vec<MethodId> {
    let mut ids: indexmap::IndexSet<MethodId> = indexmap::IndexSet::new();
    for entry in class.method_name_index.values() {
        for &id in entry {
            ids.insert(id);
        }
    }
    for entry in class.static_method_name_index.values() {
        for &id in entry {
            ids.insert(id);
        }
    }
    let (archived_nonstatic, archived_static) = reg.archived_class_methods.ids(class.class_sig_id);
    for &raw in archived_nonstatic.iter().chain(archived_static.iter()) {
        if let Some(id) = MethodId::new(raw) {
            ids.insert(id);
        }
    }
    ids.into_iter()
        .filter(|id| match reg.method_sig_canonicalizer.get_model(id.get() as usize) {
            Some(method) => generated || !method.is_generated(),
            None => false,
        })
        .collect()
}

fn check_class(scene: &Scene, class: &ArkClass) {
    let reg = &scene.registry;
    for generated in [false, true] {
        let expected = reference_method_ids(reg, class, generated);
        assert_eq!(class.get_method_ids(reg, generated), expected);
        let methods: Vec<u32> = class.get_methods(reg, generated).iter().map(|method| method.get_method_sig_id().unwrap_or(u32::MAX)).collect();
        let expected_methods: Vec<u32> = expected
            .iter()
            .filter_map(|id| reg.method_sig_canonicalizer.get_model(id.get() as usize))
            .map(|method| method.get_method_sig_id().unwrap_or(u32::MAX))
            .collect();
        assert_eq!(methods, expected_methods);
    }
    let mut names: HashSet<String> = class.method_name_index.keys().chain(class.static_method_name_index.keys()).map(str::to_string).collect();
    for id in class.get_method_ids(reg, true) {
        if let Some(method) = reg.method_sig_canonicalizer.get_model(id.get() as usize) {
            if let Some(signature) = method.get_signature(reg) {
                names.insert(signature.method_sub_signature.method_name.clone());
            }
        }
    }
    names.insert("noSuchMethodName".to_string());
    for name in names {
        for generated in [false, true] {
            let expected: Vec<MethodId> = class
                .get_method_ids(reg, generated)
                .into_iter()
                .filter(|id| {
                    reg.method_sig_canonicalizer
                        .get_model(id.get() as usize)
                        .and_then(|method| method.get_signature(reg))
                        .is_some_and(|signature| signature.method_sub_signature.method_name == name)
                })
                .collect();
            assert_eq!(class.get_method_ids_with_name(reg, &name, generated), expected, "name={name} generated={generated}");
        }
    }
}

#[test]
fn method_ids_preserve_index_set_order() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let classes = scene.get_classes();
    assert!(!classes.is_empty());
    for class in &classes {
        check_class(&scene, class);
    }
}

#[test]
fn method_ids_with_name_match_archived_classes() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/modules/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    for module in discover_project_modules(std::path::Path::new(project)) {
        scene.register_module(module);
    }
    scene.build_module_dep_graph();
    scene.assign_files_to_modules();
    scene.dispose_all_modules();
    let mut archived = 0usize;
    let mut archived_method_ids = 0usize;
    scene.registry.class_sig_canonicalizer.for_each_archived_model(|class| {
        check_class(&scene, class);
        archived += 1;
        archived_method_ids += class.get_method_ids(&scene.registry, true).len();
    });
    assert!(archived > 0);
    assert!(archived_method_ids > 0);
}

#[test]
fn remove_method_keeps_remaining_index_order() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_method_index_remove_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "class K {\n  alpha(): void {}\n  beta(): void {}\n  gamma(): void {}\n  delta(): void {}\n}\n").unwrap();
    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let class = scene.get_class_with_name("K").expect("class K");
    let before = class.get_method_ids(&scene.registry, true);
    let beta = before
        .iter()
        .copied()
        .find(|id| {
            scene
                .registry
                .method_sig_canonicalizer
                .get_model(id.get() as usize)
                .is_some_and(|method| method.get_name(&scene.registry) == "beta")
        })
        .expect("beta method id");
    let expected: Vec<MethodId> = before.iter().copied().filter(|id| *id != beta).collect();
    assert!(scene.remove_method(beta.get()));
    let class = scene.get_class_with_name("K").expect("class K");
    assert_eq!(class.get_method_ids(&scene.registry, true), expected);
    assert!(class.get_method_ids_with_name(&scene.registry, "beta", true).is_empty());
    assert!(!class.get_method_ids_with_name(&scene.registry, "gamma", true).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn overload_selection_resolves_declared_signatures() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_overload_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("main.ts"),
        "class C {\n  pick(x: number): number;\n  pick(x: string): string;\n  pick(x: number | string): number | string {\n    return x;\n  }\n}\nfunction main(c: C): number {\n  let s: string = c.pick('a');\n  let n: number = c.pick(1);\n  return n;\n}\n",
    )
    .unwrap();
    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let number_type = scene.registry.number_type_id();
    let string_type = scene.registry.string_type_id();
    let mut return_types = Vec::new();
    for value in &scene.ir_arena.values {
        let ValueData::InstanceInvokeExpr { invoke, .. } = value else {
            continue;
        };
        if invoke.method_name.as_deref() != Some("pick") {
            continue;
        }
        let signature = invoke.signature.as_ref().expect("pick signature resolved");
        return_types.push(signature.method_sub_signature.return_type_id);
    }
    return_types.sort_unstable();
    let mut expected = vec![number_type, string_type];
    expected.sort_unstable();
    assert_eq!(return_types, expected);
    let _ = std::fs::remove_dir_all(&root);
}
