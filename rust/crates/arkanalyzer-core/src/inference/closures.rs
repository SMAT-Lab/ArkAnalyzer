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

use super::passes::calls::function_class_call_signature;
use super::passes::calls::function_method_sig_id;
use super::rewrite_value;
use crate::base::ir::InvokeExprData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

/// Re-bind ptr invokes after their pointer's function type changed (TS re-infers
/// ptr invokes on every inference round).
/// `const f_new = f.bind(...)` keeps the receiver's function type (TS resolves the bound
/// pointer to the same function). infer_value only sees this while resolving method bodies;
/// for locals whose receiver type is resolved later (method references), propagate it here.
pub(in crate::inference) fn resolve_bound_function_locals(scene: &mut Scene) {
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(left_local) = scene.ir_arena.value(left) else {
            continue;
        };
        if !is_unclear(left_local.type_id)
            && left_local.type_id != scene.registry.unknown_type_id()
            && !is_anonymous_function_type(scene, left_local.type_id)
            && !matches!(scene.registry.type_canonicalizer.get_ref(left_local.type_id), Some(TypeData::Any))
        {
            continue;
        }
        let ValueData::InstanceInvokeExpr { base, invoke } = scene.ir_arena.value(right) else {
            continue;
        };
        let name = invoke
            .method_name
            .as_deref()
            .map(str::to_string)
            .or_else(|| {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.method_name.to_string())
            })
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()));
        if name.as_deref() != Some("bind") {
            continue;
        }
        let base_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, *base);
        if matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. })) {
            updates.push((left.into(), base_type));
        }
    }
    for (value_id, type_id) in updates {
        if let ValueData::Local(local) = &mut scene.ir_arena.values[value_id as usize] {
            local.type_id = type_id;
        }
    }
}

fn collect_outer_types(scene: &Scene, outer_id: u32) -> HashMap<String, u32> {
    let mut types: HashMap<String, u32> = HashMap::new();
    let mut cursor = Some(outer_id);
    let mut visited = HashSet::new();
    while let Some(id) = cursor {
        if !visited.insert(id) {
            break;
        }
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id as usize) else {
            break;
        };
        let Some(body) = method.get_body() else {
            cursor = method.get_outer_method_sig_id();
            continue;
        };
        for (name, &value_id) in body.get_locals().iter(&scene.ir_arena.strings) {
            if types.contains_key(name) {
                continue;
            }
            if let ValueData::Local(local) = scene.ir_arena.value(value_id.into())
                && !is_unclear(local.type_id)
                && local.type_id != scene.registry.unknown_type_id()
            {
                types.insert(name.to_string(), local.type_id);
            }
        }
        cursor = method.get_outer_method_sig_id();
    }
    types
}

fn collect_closure_type_updates(scene: &Scene, child_id: u32, outer_types: &HashMap<String, u32>) -> Vec<(ValueId, ValueId, u32)> {
    let Some(child) = scene.registry.method_sig_canonicalizer.get_model(child_id as usize) else {
        return Vec::new();
    };
    let Some(body) = child.get_body() else {
        return Vec::new();
    };
    let Some(cfg_id) = body.get_cfg() else {
        return Vec::new();
    };
    let mut updates = Vec::new();
    for stmt_id in scene.cfgs[cfg_id as usize].iter_stmts() {
        let StmtKind::Assign { left, right } = scene.ir_arena.stmt(stmt_id).kind else {
            continue;
        };
        let field_name_id = match scene.ir_arena.value(right) {
            ValueData::ClosureFieldRef { field_name_id, .. } => *field_name_id,
            _ => continue,
        };
        let Some(&type_id) = outer_types.get(scene.ir_arena.strings.get(field_name_id)) else {
            continue;
        };
        updates.push((left, right, type_id));
    }
    updates
}

fn apply_closure_type_updates(scene: &mut Scene, updates: Vec<(ValueId, ValueId, u32)>) {
    for (left, right, type_id) in updates {
        if let ValueData::ClosureFieldRef { type_id: current, .. } = &mut scene.ir_arena.values[right.get() as usize] {
            *current = type_id;
        }
        if let ValueData::Local(local) = &mut scene.ir_arena.values[left.get() as usize]
            && (is_unclear(local.type_id) || local.type_id == scene.registry.unknown_type_id() || scene.registry.type_canonicalizer.get_ref(local.type_id).is_none())
        {
            local.type_id = type_id;
        }
    }
}

fn collect_captured_function_replacements(scene: &Scene, cfg: &crate::graph::cfg::Cfg, function_locals: &HashMap<String, u32>, replacements: &mut Vec<(usize, u32, Box<InvokeExprData>)>) {
    for block in &cfg.blocks {
        for stmt_id in &block.stmts {
            let value_id = match &scene.ir_arena.stmt(*stmt_id).kind {
                StmtKind::Invoke { invoke_expr } => *invoke_expr,
                StmtKind::Assign { right, .. } => *right,
                _ => continue,
            };
            let ValueData::StaticInvokeExpr { invoke } = scene.ir_arena.value(value_id) else {
                continue;
            };
            let unresolved_class = invoke.signature.as_ref().map(|signature| signature.declaring_class_sig_id <= 0).unwrap_or(invoke.method_sig_id < 0);
            if !unresolved_class {
                continue;
            }
            let method_name = invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.as_str()).unwrap_or("");
            if let Some(&local) = function_locals.get(method_name) {
                replacements.push((value_id.get() as usize, local, invoke.clone()));
            }
        }
    }
}

fn apply_ptr_invoke_update(scene: &mut Scene, index: usize, signature_id: i32) {
    let resolved_signature = scene.registry.method_sig_canonicalizer.get_ref(signature_id.max(0) as usize).cloned();
    let ValueData::PtrInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] else {
        return;
    };
    // The build-time stub may already carry the resolved method-sig id while its
    // per-invoke signature copy still names the field (`superAdd`) with no
    // parameters; TS's changePtrInvokeExpr rewrites that copy too.
    let stale_signature = match (&invoke.signature, &resolved_signature) {
        (Some(current), Some(resolved)) => {
            current.method_sub_signature.method_name != resolved.method_sub_signature.method_name || current.method_sub_signature.parameters.len() != resolved.method_sub_signature.parameters.len()
        }
        (None, Some(_)) => true,
        _ => false,
    };
    if invoke.method_sig_id == signature_id && !stale_signature {
        return;
    }
    invoke.method_sig_id = signature_id;
    invoke.temp_method_sig_id = None;
    // Keep a stale formal stub signature (e.g. unknown-class `%unk.cb()`) from
    // shadowing the newly resolved callable signature in the printer.
    if let Some(signature) = resolved_signature {
        invoke.signature = Some(SharedMethodSignature::new(signature));
    }
}

/// Nested methods/arrows access captured variables via a ClosureFieldRef whose type is
/// recorded when the closure is built (often before the outer local's type is inferred).
/// Copy the outer local's resolved type into the ClosureFieldRef and the local assigned
/// from it.
pub(in crate::inference) fn resolve_closure_field_types(scene: &mut Scene) {
    let mut groups: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(model) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if let Some(outer) = model.get_outer_method_sig_id() {
            groups.entry(outer).or_default().push(id as u32);
        }
    }
    let groups: Vec<(u32, Vec<u32>)> = groups.into_iter().collect();
    let threads = scene.options.resolved_parse_threads();
    let all_updates: Vec<Vec<(ValueId, ValueId, u32)>> = if threads <= 1 || groups.len() < 2 {
        let scene: &Scene = scene;
        groups.iter().map(|(outer_id, children)| collect_group_closure_updates(scene, *outer_id, children)).collect()
    } else {
        let scene: &Scene = scene;
        let chunk_size = groups.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let handles: Vec<_> = groups
                .chunks(chunk_size)
                .map(|chunk| scope.spawn(move || chunk.iter().map(|(outer_id, children)| collect_group_closure_updates(scene, *outer_id, children)).collect::<Vec<_>>()))
                .collect();
            handles.into_iter().flat_map(|handle| handle.join().expect("closure field worker panicked")).collect()
        })
    };
    for updates in all_updates {
        apply_closure_type_updates(scene, updates);
    }
}

fn collect_group_closure_updates(scene: &Scene, outer_id: u32, children: &[u32]) -> Vec<(ValueId, ValueId, u32)> {
    // Captured names come from the nearest enclosing method that declares them, so walk
    // the outer chain and let nearer methods shadow farther ones (`nested1Method1`'s
    // parameter `b: NumberValue` shadows outerMethod1's `b: StringValue`).
    let outer_types = collect_outer_types(scene, outer_id);
    if outer_types.is_empty() {
        return Vec::new();
    }
    let mut updates = Vec::new();
    for &child_id in children {
        updates.extend(collect_closure_type_updates(scene, child_id, &outer_types));
    }
    updates
}

/// A captured function-typed local called inside a nested arrow (`cb()` where `cb` comes from
/// `%closures0.cb`) is lowered as an unresolved static invoke `%unk.cb()` because the local was
/// not in scope at lowering. Once closure field types resolve, turn it back into a ptr invoke on
/// the local so resolve_ptr_invokes can bind the function's `%AM` signature.
fn captured_function_locals(scene: &Scene, method_id: u32) -> Option<(u32, HashMap<String, u32>)> {
    let method = scene.registry.method_sig_canonicalizer.get_model(method_id as usize)?;
    let body = method.get_body()?;
    let cfg_id = method.get_cfg_id()?;
    let mut function_locals = HashMap::new();
    for (name, &value_id) in body.get_locals().iter(&scene.ir_arena.strings) {
        let type_id = match scene.ir_arena.value(value_id.into()) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. })) {
            function_locals.insert(name.to_string(), value_id);
        }
    }
    if function_locals.is_empty() { None } else { Some((cfg_id, function_locals)) }
}

pub(in crate::inference) fn resolve_captured_function_pointer_calls(scene: &mut Scene) {
    let class_count = scene.registry.class_sig_canonicalizer.size();
    let threads = scene.options.resolved_parse_threads();
    let replacements: Vec<(usize, u32, Box<InvokeExprData>)> = if threads <= 1 || class_count < 2 {
        collect_captured_replacements_for_classes(scene, 0, class_count)
    } else {
        let scene: &Scene = scene;
        let chunk_size = class_count.div_ceil(threads);
        let ranges: Vec<(usize, usize)> = (0..class_count).step_by(chunk_size).map(|start| (start, (start + chunk_size).min(class_count))).collect();
        std::thread::scope(|scope| {
            let handles: Vec<_> = ranges
                .into_iter()
                .map(|(start, end)| scope.spawn(move || collect_captured_replacements_for_classes(scene, start, end)))
                .collect();
            handles.into_iter().flat_map(|handle| handle.join().expect("captured function worker panicked")).collect()
        })
    };
    for (index, ptr, invoke) in replacements {
        rewrite_value(scene, index, ValueData::PtrInvokeExpr { ptr: ptr.into(), invoke });
    }
}

fn collect_captured_replacements_for_classes(scene: &Scene, start: usize, end: usize) -> Vec<(usize, u32, Box<InvokeExprData>)> {
    let mut replacements: Vec<(usize, u32, Box<InvokeExprData>)> = Vec::new();
    for class_id in start..end {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id) else {
            continue;
        };
        let instance_index = std::sync::Arc::clone(&class.method_name_index);
        let static_index = std::sync::Arc::clone(&class.static_method_name_index);
        let mut seen = HashSet::new();
        for id in instance_index.values().chain(static_index.values()).flatten() {
            let method_id = id.get();
            if !seen.insert(method_id) {
                continue;
            }
            let Some((cfg_id, function_locals)) = captured_function_locals(scene, method_id) else {
                continue;
            };
            let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                continue;
            };
            collect_captured_function_replacements(scene, cfg, &function_locals, &mut replacements);
        }
    }
    replacements
}

pub(in crate::inference) fn resolve_ptr_invokes(scene: &mut Scene) {
    let mut updates: Vec<(usize, i32)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        let ValueData::PtrInvokeExpr { ptr, .. } = &scene.ir_arena.values[index] else {
            continue;
        };
        let ptr_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, *ptr);
        if let Some(signature_id) = function_method_sig_id(scene, ptr_type) {
            updates.push((index, signature_id));
        } else if let Some(signature_id) = function_class_call_signature(scene, ptr_type) {
            updates.push((index, signature_id));
        }
    }
    for (index, signature_id) in updates {
        apply_ptr_invoke_update(scene, index, signature_id);
    }
}

pub(in crate::inference) fn is_anonymous_function_type(scene: &Scene, type_id: u32) -> bool {
    let Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(type_id) else {
        return false;
    };
    if *method_sig_id >= 0
        && scene
            .registry
            .method_sig_canonicalizer
            .get_ref(*method_sig_id as usize)
            .map(|signature| signature.method_sub_signature.method_name.starts_with("%AM"))
            .unwrap_or(false)
    {
        return true;
    }
    temp_sig_id
        .and_then(|id| scene.registry.temp_method_sig_canonicalizer.get_ref(id as usize))
        .map(|signature| signature.method_sub_signature.method_name.starts_with("%AM"))
        .unwrap_or(false)
}

/// TS `TypeInference.isAnonType`: a ClassType whose class signature is a project anonymous
/// class (`%AC*`). The dataflow `transferRight2Left` overwrites such a local with the clear
/// initializer type (`let x: { ... } = { ... }` ends up as the object-literal class).
pub(in crate::inference) fn is_project_anonymous_class_type(scene: &Scene, type_id: u32) -> bool {
    let Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(type_id) else {
        return false;
    };
    let signature = if *class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get_ref(*class_sig_id as usize)
    } else if let Some(temp_id) = temp_sig_id {
        scene.registry.temp_class_sig_canonicalizer.get_ref(*temp_id as usize)
    } else {
        None
    };
    let Some(signature) = signature else {
        return false;
    };
    if !signature.class_name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
        return false;
    }
    scene
        .registry
        .file_sig_canonicalizer
        .get_model(signature.declaring_file_sig_id.max(0) as usize)
        .map(|file| file.get_project_name(&scene.registry) == scene.project_name)
        .unwrap_or(false)
}

/// A call resolved to a nested function whose signature starts with the
/// `%closuresN` lexical-environment parameter needs that argument prepended
/// (lowering could not know the nested signature in default-class methods).
pub(in crate::inference) fn resolve_closure_invoke_args(scene: &mut Scene) {
    let mut pending: Vec<(usize, String, u32)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        let (signature_id, args_len) = match &scene.ir_arena.values[index] {
            ValueData::StaticInvokeExpr { invoke } => (invoke.method_sig_id, scene.ir_arena.invoke_args_of(invoke).len()),
            _ => continue,
        };
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(signature_id.max(0) as usize) else {
            continue;
        };
        let Some(first) = signature.method_sub_signature.parameters.first() else {
            continue;
        };
        if !first.name.starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX) {
            continue;
        }
        // Calls that omit optional parameters still need the prepended lexical-env argument;
        // skip when it is already there (this pass runs again in every convergence round).
        if let ValueData::StaticInvokeExpr { invoke } = &scene.ir_arena.values[index]
            && let Some(&arg) = scene.ir_arena.invoke_args_of(invoke).first()
            && matches!(scene.ir_arena.value(arg), ValueData::Local(local) if crate::base::ir::local_str(&scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX))
        {
            continue;
        }
        if args_len + 1 > signature.method_sub_signature.parameters.len() {
            continue;
        }
        pending.push((index, first.name.clone(), first.type_id));
    }
    for (index, name, type_id) in pending {
        let local = scene.ir_arena.add_named_local(&name, type_id);
        let span = match &scene.ir_arena.values[index] {
            ValueData::StaticInvokeExpr { invoke } => invoke.args,
            _ => continue,
        };
        let mut args = Vec::with_capacity(span.len as usize + 1);
        args.push(local);
        args.extend_from_slice(scene.ir_arena.invoke_args(span));
        let new_span = scene.ir_arena.intern_invoke_args(&args);
        if let ValueData::StaticInvokeExpr { invoke } = &mut scene.ir_arena.values[index] {
            invoke.args = new_span;
        }
    }
}
