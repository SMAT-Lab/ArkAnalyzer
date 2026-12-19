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

use arkanalyzer_core::base::ir::StmtKind;
use arkanalyzer_core::base::ir::ValueData;
use arkanalyzer_core::base::ir::local_str;
use arkanalyzer_core::base::r#type::TypeData;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

fn build_scene(tag: &str, files: &[(&str, &str)]) -> (Scene, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("ark_new_expr_it_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (relative, text) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }
    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    (scene, root)
}

fn class_display_name(scene: &Scene, class_sig_id: i32) -> Option<String> {
    let signature = scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize)?;
    let mut name = signature.class_name.clone();
    let mut namespace_id = signature.declaring_namespace_sig_id;
    while let Some(id) = namespace_id {
        let namespace = scene.registry.namespace_sig_canonicalizer.get_ref(id as usize)?;
        name = format!("{}.{name}", namespace.namespace_name);
        namespace_id = namespace.declaring_namespace_sig_id;
    }
    Some(name)
}

fn new_expr_class_names(scene: &Scene) -> Vec<String> {
    scene
        .ir_arena
        .values
        .iter()
        .filter_map(|value| match value {
            ValueData::NewExpr { class_type_id } => match scene.registry.type_canonicalizer.get_ref(*class_type_id) {
                Some(TypeData::Class { class_sig_id, .. }) if *class_sig_id > 0 => class_display_name(scene, *class_sig_id),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn constructor_declaring_classes(scene: &Scene) -> Vec<String> {
    scene
        .ir_arena
        .values
        .iter()
        .filter_map(|value| match value {
            ValueData::InstanceInvokeExpr { invoke, .. } => {
                let signature = invoke.signature.as_ref()?;
                if signature.method_sub_signature.method_name != "constructor" {
                    return None;
                }
                class_display_name(scene, signature.declaring_class_sig_id)
            }
            _ => None,
        })
        .collect()
}

fn constructor_declaring_class_for_local(scene: &Scene, local_name: &str) -> Vec<String> {
    scene
        .ir_arena
        .values
        .iter()
        .filter_map(|value| match value {
            ValueData::InstanceInvokeExpr { base, invoke } => {
                let Some(ValueData::Local(local)) = scene.ir_arena.values.get(base.get() as usize) else {
                    return None;
                };
                if local_str(&scene.ir_arena.strings, local) != local_name || invoke.method_name.as_deref() != Some("constructor") {
                    return None;
                }
                let signature = invoke.signature.as_ref()?;
                if signature.method_sub_signature.method_name != "constructor" {
                    return None;
                }
                class_display_name(scene, signature.declaring_class_sig_id)
            }
            _ => None,
        })
        .collect()
}

fn clear_constructor_method_names(scene: &mut Scene, clear_signature: bool) {
    for value in &mut scene.ir_arena.values {
        if let ValueData::InstanceInvokeExpr { invoke, .. } = value
            && invoke.method_name.as_deref() == Some("constructor")
        {
            invoke.method_name = None;
            if clear_signature {
                invoke.signature = None;
            }
        }
    }
}

#[test]
fn top_level_object_literal_constructor_retargets_to_anonymous_class() {
    let (mut scene, root) = build_scene("obj_retarget", &[("main.ts", "const top = { b: 2 };\n")]);
    scene.infer_types(1);
    assert_eq!(new_expr_class_names(&scene), vec!["%AC0$%dflt-%dflt".to_string()]);
    assert_eq!(constructor_declaring_classes(&scene), vec!["%AC0$%dflt-%dflt".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn repeated_inference_keeps_retargeted_constructor() {
    let (mut scene, root) = build_scene("obj_twice", &[("main.ts", "const top = { b: 2 };\n")]);
    scene.infer_types(2);
    assert_eq!(new_expr_class_names(&scene), vec!["%AC0$%dflt-%dflt".to_string()]);
    assert_eq!(constructor_declaring_classes(&scene), vec!["%AC0$%dflt-%dflt".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn constructor_name_falls_back_to_signature_method_name() {
    let (mut scene, root) = build_scene("sig_fallback", &[("main.ts", "const top = { b: 2 };\n")]);
    clear_constructor_method_names(&mut scene, false);
    scene.infer_types(1);
    assert_eq!(constructor_declaring_classes(&scene), vec!["%AC0$%dflt-%dflt".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn constructor_name_falls_back_to_canonicalizer_method_name() {
    let (mut scene, root) = build_scene("canon_fallback", &[("main.ts", "const top = { b: 2 };\n")]);
    clear_constructor_method_names(&mut scene, true);
    scene.infer_types(1);
    assert_eq!(constructor_declaring_classes(&scene), vec!["%AC0$%dflt-%dflt".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn imported_namespace_new_expression_resolves_to_member_class() {
    let (mut scene, root) = build_scene(
        "ns_member",
        &[
            ("mod.ts", "export namespace ns { export class C { constructor(x: number) {} } }\n"),
            ("main.ts", "import { ns } from './mod';\nlet c = new ns.C(1);\n"),
        ],
    );
    scene.infer_types(1);
    assert_eq!(new_expr_class_names(&scene), vec!["ns.C".to_string()]);
    assert_eq!(constructor_declaring_classes(&scene), vec!["ns.C".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn variable_class_new_expression_resolves_from_local_type() {
    let (mut scene, root) = build_scene("local_fallback", &[("main.ts", "class A { x: number = 1; }\nlet X = A;\nlet x = new X();\n")]);
    scene.infer_types(1);
    assert_eq!(new_expr_class_names(&scene), vec!["A".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn duplicate_target_local_keeps_first_target() {
    let (mut scene, root) = build_scene("duplicate_target", &[("main.ts", "const top = { b: 2 };\nconst other = { c: 3 };\n")]);
    let mut targets = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind
            && let ValueData::NewExpr { class_type_id } = &scene.ir_arena.values[right.get() as usize]
        {
            targets.push((*left, *class_type_id));
        }
    }
    assert_eq!(targets.len(), 2);
    let duplicate_new = scene.ir_arena.add_value(ValueData::NewExpr { class_type_id: targets[1].1 });
    scene.ir_arena.add_stmt(StmtKind::Assign {
        left: targets[0].0,
        right: duplicate_new,
    });
    scene.infer_types(1);
    assert_eq!(constructor_declaring_class_for_local(&scene, "%0"), vec!["%AC0$%dflt-%dflt".to_string()]);
    assert_eq!(constructor_declaring_class_for_local(&scene, "%1"), vec!["%AC1$%dflt-%dflt".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}
