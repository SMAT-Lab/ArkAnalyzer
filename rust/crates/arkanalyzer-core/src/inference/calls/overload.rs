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

use super::super::closures::is_anonymous_function_type;
use super::super::values::method::is_unknown_type;
use crate::base::ir::InvokeExprData;
use crate::base::ir::SharedStr;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::predicates::is_unclear;
use crate::model::ark_class::ArkClass;
use crate::model::ark_file::ArkFile;
use crate::scene::Scene;

pub(in crate::inference) fn resolve_function_reference_locals(scene: &mut Scene) {
    let updates = collect_function_reference_updates(scene);
    let assigned = apply_function_reference_updates(scene, updates);
    if assigned.is_empty() {
        return;
    }
    apply_function_reference_annotation_types(scene, &assigned);
}

fn collect_function_reference_updates(scene: &Scene) -> Vec<(ValueId, u32, i32)> {
    let files = scene.get_files();
    let threads = scene.options.resolved_parse_threads();
    if threads <= 1 || files.len() < 2 {
        return collect_function_reference_updates_for_files(scene, &files);
    }
    let chunk_size = files.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || collect_function_reference_updates_for_files(scene, chunk)))
            .collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("function reference worker panicked")).collect()
    })
}

fn collect_function_reference_updates_for_files(scene: &Scene, files: &[ArkFile]) -> Vec<(ValueId, u32, i32)> {
    let mut updates: Vec<(ValueId, u32, i32)> = Vec::new();
    for file in files {
        let functions = file_function_signatures(scene, file);
        if functions.is_empty() {
            continue;
        }
        let mut scan_classes = file.get_classes(&scene.registry);
        if let Some(default_class) = file.get_default_class(&scene.registry) {
            scan_classes.push(default_class);
        }
        let mut pending_namespaces = file.get_namespaces(&scene.registry);
        while let Some(namespace) = pending_namespaces.pop() {
            pending_namespaces.extend(namespace.get_namespaces(&scene.registry));
            if let Some(default_class) = namespace.get_default_class(&scene.registry) {
                scan_classes.push(default_class);
            }
            scan_classes.extend(
                namespace
                    .get_top_class_sig_ids()
                    .iter()
                    .filter_map(|&class_id| scene.registry.class_sig_canonicalizer.get_model(class_id as usize))
                    .cloned(),
            );
        }
        for class in scan_classes {
            collect_class_function_reference_updates(scene, file, &class, &functions, &mut updates);
        }
    }
    updates
}

fn file_function_signatures(scene: &Scene, file: &ArkFile) -> std::collections::HashMap<String, i32> {
    let mut functions: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
    if let Some(default_class) = file.get_default_class(&scene.registry) {
        collect_class_function_signatures(scene, &default_class, &mut functions);
    }
    for namespace in file.get_namespaces(&scene.registry) {
        if let Some(default_class) = namespace.get_default_class(&scene.registry) {
            collect_class_function_signatures(scene, &default_class, &mut functions);
        }
    }
    functions
}

fn collect_class_function_signatures(scene: &Scene, class: &ArkClass, functions: &mut std::collections::HashMap<String, i32>) {
    for method_id in class.get_method_ids(&scene.registry, true) {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id.get() as usize) else {
            continue;
        };
        let name = method.get_name(&scene.registry);
        if name.starts_with('%') || name == crate::base::names::source::CONSTRUCTOR_NAME {
            continue;
        }
        if let Some(signature_id) = method.get_method_sig_id() {
            functions.entry(name).or_insert(signature_id as i32);
        }
    }
}

fn collect_class_function_reference_updates(scene: &Scene, file: &ArkFile, class: &ArkClass, functions: &std::collections::HashMap<String, i32>, updates: &mut Vec<(ValueId, u32, i32)>) {
    for method_id in class.get_method_ids(&scene.registry, true) {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id.get() as usize) else {
            continue;
        };
        let Some(cfg_id) = method.get_cfg_id() else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        for block in &cfg.blocks {
            for stmt_id in &block.stmts {
                collect_function_reference_updates_for_stmt(scene, file, functions, updates, stmt_id);
            }
        }
    }
}

fn collect_function_reference_updates_for_stmt(
    scene: &Scene,
    file: &ArkFile,
    functions: &std::collections::HashMap<String, i32>,
    updates: &mut Vec<(ValueId, u32, i32)>,
    stmt_id: &crate::base::ir::StmtId,
) {
    for value_id in function_reference_values(scene, stmt_id) {
        let ValueData::Local(local) = scene.ir_arena.value(value_id) else {
            continue;
        };
        let unknown = is_unclear(local.type_id) || matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(crate::base::r#type::TypeData::Unknown));
        // A function-reference local may have been guessed as a same-named class
        // from another file; a function declared in this file wins.
        let foreign_class = matches!(
            scene.registry.type_canonicalizer.get_ref(local.type_id),
            Some(crate::base::r#type::TypeData::Class { class_sig_id, .. })
                if scene
                    .registry
                    .class_sig_canonicalizer
                    .get_ref((*class_sig_id).max(0) as usize)
                    .map(|class| class.declaring_file_sig_id != file.get_file_sig_id())
                    .unwrap_or(false)
        );
        if !unknown && !foreign_class {
            continue;
        }
        if let Some(&signature_id) = functions.get(crate::base::ir::local_str(&scene.ir_arena.strings, local)) {
            updates.push((value_id, signature_id as u32, file.get_file_sig_id()));
        }
    }
}

fn function_reference_values(scene: &Scene, stmt_id: &crate::base::ir::StmtId) -> Vec<ValueId> {
    let stmt = scene.ir_arena.stmt(*stmt_id);
    let mut values: Vec<ValueId> = Vec::new();
    match stmt.kind {
        StmtKind::Assign { left, right } => {
            values.extend([left, right]);
            match scene.ir_arena.value(right) {
                ValueData::InstanceInvokeExpr { base, invoke } => {
                    values.push(*base);
                    values.extend(scene.ir_arena.invoke_args_of(invoke).iter().copied());
                }
                ValueData::PtrInvokeExpr { ptr, invoke } => {
                    values.push(*ptr);
                    values.extend(scene.ir_arena.invoke_args_of(invoke).iter().copied());
                }
                ValueData::StaticInvokeExpr { invoke } => {
                    values.extend(scene.ir_arena.invoke_args_of(invoke).iter().copied());
                }
                _ => {}
            }
        }
        StmtKind::Invoke { invoke_expr } => match scene.ir_arena.value(invoke_expr) {
            ValueData::InstanceInvokeExpr { base, invoke } => {
                values.push(*base);
                values.extend(scene.ir_arena.invoke_args_of(invoke).iter().copied());
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                values.push(*ptr);
                values.extend(scene.ir_arena.invoke_args_of(invoke).iter().copied());
            }
            ValueData::StaticInvokeExpr { invoke } => {
                values.extend(scene.ir_arena.invoke_args_of(invoke).iter().copied());
            }
            _ => {}
        },
        _ => {}
    }
    values
}

fn apply_function_reference_updates(scene: &mut Scene, updates: Vec<(ValueId, u32, i32)>) -> std::collections::HashMap<ValueId, (u32, i32)> {
    let mut assigned: std::collections::HashMap<ValueId, (u32, i32)> = std::collections::HashMap::new();
    for (value_id, signature_id, file_id) in updates {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(signature_id as usize) else {
            continue;
        };
        let generic_ids = scene
            .registry
            .method_sig_canonicalizer
            .get_model(signature_id as usize)
            .and_then(|method| method.generic_type_ids.as_deref().cloned())
            .filter(|ids| !ids.is_empty());
        let type_id = scene.registry.function_type_id(&signature, generic_ids);
        if let ValueData::Local(local) = scene.ir_arena.value_mut(value_id) {
            local.type_id = type_id;
        }
        assigned.insert(value_id, (type_id, file_id));
    }
    assigned
}

fn apply_function_reference_annotation_types(scene: &mut Scene, assigned: &std::collections::HashMap<ValueId, (u32, i32)>) {
    // `let fp: (…) => … = namedFunction` — follow the function reference to the annotation's
    // anonymous function type (TS does this in its assignment type rule).
    let unknown = scene.registry.unknown_type_id();
    let foreign_class_of = |scene: &Scene, type_id: u32, file_id: i32| -> bool {
        matches!(
            scene.registry.type_canonicalizer.get_ref(type_id),
            Some(crate::base::r#type::TypeData::Class { class_sig_id, .. })
                if scene
                    .registry
                    .class_sig_canonicalizer
                    .get_ref((*class_sig_id).max(0) as usize)
                    .map(|class| class.declaring_file_sig_id != file_id)
                    .unwrap_or(false)
        )
    };
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let Some(&(type_id, file_id)) = assigned.get(&right) else {
            continue;
        };
        let replace = match scene.ir_arena.value(left) {
            ValueData::Local(local) => {
                is_unclear(local.type_id)
                    || local.type_id == unknown
                    || scene.registry.type_canonicalizer.get_ref(local.type_id).is_none()
                    || is_anonymous_function_type(scene, local.type_id)
                    || foreign_class_of(scene, local.type_id, file_id)
            }
            _ => false,
        };
        if replace {
            if let ValueData::Local(local) = &mut scene.ir_arena.values[left.get() as usize] {
                local.type_id = type_id;
            }
        }
    }
}

pub(in crate::inference) fn parameters_match_args(scene: &Scene, signature: &crate::model::ark_signature::MethodSignature, args: &[ValueId]) -> bool {
    for (parameter, &arg) in signature.method_sub_signature.parameters.iter().zip(args) {
        let arg_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
        if is_unknown_type(scene, arg_type) || is_unclear(arg_type) {
            continue;
        }
        if parameter.type_id != arg_type {
            return false;
        }
    }
    true
}

fn select_declared_signature(
    scene: &Scene,
    declares: &[u32],
    args: &[ValueId],
    fallback: &mut Option<crate::model::ark_signature::MethodSignature>,
) -> Option<crate::model::ark_signature::MethodSignature> {
    for declare_id in declares {
        let Some(declare) = scene.registry.method_sig_canonicalizer.get_ref(*declare_id as usize) else {
            continue;
        };
        if declare.method_sub_signature.parameters.len() != args.len() {
            continue;
        }
        if parameters_match_args(scene, declare, args) {
            return Some(declare.clone());
        }
        if fallback.is_none() {
            *fallback = Some(declare.clone());
        }
    }
    None
}

pub(in crate::inference) fn select_overload_signature(scene: &Scene, class: &crate::model::ark_class::ArkClass, name: &str, args: &[ValueId]) -> Option<crate::model::ark_signature::MethodSignature> {
    let mut fallback = None;
    for method_id in class.get_method_ids_with_name(&scene.registry, name, false) {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id.get() as usize) else {
            continue;
        };
        let Some(signature) = method.get_signature(&scene.registry) else {
            continue;
        };
        if signature.method_sub_signature.method_name != name {
            continue;
        }
        let declares = method.get_declare_sig_ids();
        if declares.is_none() {
            if let Some(found) = select_undeclared_signature(scene, signature, args, &mut fallback) {
                return Some(found);
            }
            continue;
        }
        let Some(declares) = declares else {
            unreachable!();
        };
        if let Some(signature) = select_declared_signature(scene, declares, args, &mut fallback) {
            return Some(signature);
        }
        if signature.method_sub_signature.parameters.len() == args.len() {
            if parameters_match_args(scene, signature, args) {
                return Some(signature.clone());
            }
            if fallback.is_none() {
                fallback = Some(signature.clone());
            }
        }
    }
    let mut current = crate::frontend::arkts::builder::ark_method_builder::resolve_super_class_ref(&scene.registry, class);
    while let Some(super_class) = current {
        if let Some(signature) = select_overload_signature(scene, super_class, name, args) {
            return Some(signature);
        }
        current = crate::frontend::arkts::builder::ark_method_builder::resolve_super_class_ref(&scene.registry, super_class);
    }
    fallback
}

/// Template-literal interpolation creates an `Object.toString()` placeholder over the shared
/// `Object` stub class. TS only re-infers a value when its declaring file is `%unk` (the stub is
/// still live) or its type is unclear; once a `new Object()` resolves the stub class to the
/// built-in `Object` class, the stub row is retired with that replacement, so the placeholder's
/// declaring file is no longer `%unk` and inference leaves it as `Object.toString()` — even for
/// primitive bases that would otherwise resolve to String/Number.toString.
pub(in crate::inference) fn template_to_string_stub_retired(scene: &Scene, invoke: &InvokeExprData) -> bool {
    let Some(signature) = invoke.signature.as_ref() else {
        return false;
    };
    signature.declaring_class_sig_id < 0
        && signature
            .declaring_class_temp_sig_id
            .is_some_and(|id| scene.registry.temp_class_sig_canonicalizer.get_replacement(id as usize) != -1)
}

pub(in crate::inference) fn instance_invoke_method_name(scene: &Scene, index: usize) -> Option<SharedStr> {
    let ValueData::InstanceInvokeExpr { invoke, .. } = &scene.ir_arena.values[index] else {
        return None;
    };
    invoke
        .method_name
        .clone()
        .or_else(|| {
            if invoke.method_sig_id >= 0 {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id as usize)
                    .map(|signature| SharedStr::from(signature.method_sub_signature.method_name.as_str()))
            } else {
                invoke.temp_method_sig_id.and_then(|id| {
                    scene
                        .registry
                        .temp_method_sig_canonicalizer
                        .get_ref(id as usize)
                        .map(|signature| SharedStr::from(signature.method_sub_signature.method_name.as_str()))
                })
            }
        })
        .or_else(|| invoke.signature.as_ref().map(|signature| SharedStr::from(signature.method_sub_signature.method_name.as_str())))
        .filter(|name| !name.is_empty())
}

fn select_undeclared_signature(
    scene: &Scene,
    signature: &crate::model::ark_signature::MethodSignature,
    args: &[ValueId],
    fallback: &mut Option<crate::model::ark_signature::MethodSignature>,
) -> Option<crate::model::ark_signature::MethodSignature> {
    if signature.method_sub_signature.parameters.len() != args.len() {
        return None;
    }
    if parameters_match_args(scene, signature, args) {
        return Some(signature.clone());
    }
    if fallback.is_none() {
        *fallback = Some(signature.clone());
    }
    None
}
