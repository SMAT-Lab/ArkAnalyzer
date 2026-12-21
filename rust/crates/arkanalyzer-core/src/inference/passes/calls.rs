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

use super::super::closures::is_project_anonymous_class_type;
use super::super::lookup::resolve_class;
use super::super::rewrite_value;
use super::super::types::resolve::resolve_unclear_type_at;
use crate::base::ir::FieldRefData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::inference::scratch::scratch_array_invokes;
use crate::scene::Scene;

/// TS's `TypeInference.inferSignatureReturnType` resolves an unclear return type on the
/// signature matched for each invoke. Apply the same `inferUnclearedTypeID` equivalent to
/// every invoke signature so the JSON method signature carries the resolved ClassType.
pub(in crate::inference) fn resolve_unclear_invoke_return_types(scene: &mut Scene) {
    let mut updates: Vec<(usize, SharedMethodSignature)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        let signature = match &scene.ir_arena.values[index] {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke
                .signature
                .clone()
                .filter(|signature| !signature.method_sub_signature.method_name.is_empty())
                .or_else(|| {
                    if invoke.method_sig_id >= 0 {
                        scene.registry.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize).cloned().map(SharedMethodSignature::new)
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    invoke
                        .temp_method_sig_id
                        .and_then(|id| scene.registry.temp_method_sig_canonicalizer.get_ref(id as usize).cloned())
                        .map(SharedMethodSignature::new)
                }),
            _ => continue,
        };
        let Some(mut signature) = signature else {
            continue;
        };
        // TS only resolves the return type on a signature matched to a declared class
        // (`invokeMatchedMethod`); an unresolved `%unk.Symbol.iterator()` stub keeps its
        // unclear return type even though the assigned local resolves by name.
        if signature.is_unclear() {
            continue;
        }
        let return_type = signature.method_sub_signature.return_type_id;
        if !is_unclear(return_type) {
            continue;
        }
        let Some(resolved) = resolve_unclear_type_at(scene, return_type, 0, None) else {
            continue;
        };
        if resolved == return_type || is_unclear(resolved) {
            continue;
        }
        signature.method_sub_signature.return_type_id = resolved;
        updates.push((index, signature));
    }
    for (index, signature) in updates {
        // Only the per-invoke signature copy gets the resolved return type: routing it as a
        // new canonical method signature would detach the invoke from the class method that
        // call graph resolution indexes (e.g. PromiseConstructor.resolve / Set construct).
        if let ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
            invoke.signature = Some(signature);
        }
    }
}

/// Invoke nodes cache a snapshot of their MethodSignature while the canonical registry
/// signature can still evolve later (constructor return types, `finalize_void_returns`,
/// ...). TS invoke expressions see the shared canonical signature, so mirror a late
/// canonical return-type resolution onto a cached signature that is still unclear. A
/// per-invoke resolved return type (`resolve_unclear_invoke_return_types`) is kept.
pub(in crate::inference) fn sync_invoke_signature_returns(scene: &mut Scene) {
    let registry = &scene.registry;
    for value in &mut scene.ir_arena.values {
        let invoke = match value {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke,
            _ => continue,
        };
        let Some(signature) = invoke.signature.as_mut() else {
            continue;
        };
        if !is_unclear(signature.method_sub_signature.return_type_id) {
            continue;
        }
        let canonical = if invoke.method_sig_id >= 0 {
            registry.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize)
        } else {
            invoke.temp_method_sig_id.and_then(|id| registry.temp_method_sig_canonicalizer.get_ref(id as usize))
        };
        let Some(canonical) = canonical else {
            continue;
        };
        let return_type = canonical.method_sub_signature.return_type_id;
        if !is_unclear(return_type) {
            signature.method_sub_signature.return_type_id = return_type;
        }
    }
}

fn invoke_without_signature(scene: &Scene, index: usize) -> bool {
    match &scene.ir_arena.values[index] {
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke.signature.is_none(),
        _ => false,
    }
}

fn hydrate_invoke_at(scene: &mut Scene, index: usize) -> bool {
    let (method_sig_id, temp_id) = match &scene.ir_arena.values[index] {
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => {
            if invoke.signature.is_some() {
                return false;
            }
            (invoke.method_sig_id, invoke.temp_method_sig_id)
        }
        _ => return false,
    };
    let signature = if method_sig_id >= 0 {
        scene.registry.method_sig_canonicalizer.get(method_sig_id as usize).map(SharedMethodSignature::new)
    } else {
        temp_id.and_then(|temp_id| scene.registry.temp_method_sig_canonicalizer.get(temp_id as usize).map(SharedMethodSignature::new))
    };
    let Some(signature) = signature else {
        return false;
    };
    if let ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
        invoke.signature = Some(signature);
    }
    true
}

pub(crate) fn hydrate_invoke_signatures(scene: &mut Scene) {
    for index in 0..scene.ir_arena.values.len() {
        hydrate_invoke_at(scene, index);
    }
}

pub(crate) fn hydrate_invoke_signatures_streaming(scene: &mut Scene, unresolved: &mut Vec<usize>, value_scan_from: usize) {
    let end = scene.ir_arena.values.len();
    for index in value_scan_from.min(end)..end {
        if invoke_without_signature(scene, index) {
            unresolved.push(index);
        }
    }
    let mut remaining: Vec<usize> = Vec::with_capacity(unresolved.len());
    for index in unresolved.drain(..) {
        if hydrate_invoke_at(scene, index) {
            continue;
        }
        if invoke_without_signature(scene, index) {
            remaining.push(index);
        }
    }
    *unresolved = remaining;
}

pub(in crate::inference) fn resolve_array_callback_parameters(scene: &mut Scene) {
    let unknown_type = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, Vec<u32>)> = Vec::new();
    let mut invokes = scratch_array_invokes();
    invokes.clear();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        if let ValueData::InstanceInvokeExpr { base, .. } = value {
            invokes.push(((*base).into(), index));
        }
    }
    for &(base, index) in invokes.iter() {
        let (method_sig_id, temp_id, arg) = match &scene.ir_arena.values[index] {
            ValueData::InstanceInvokeExpr { invoke, .. } => (invoke.method_sig_id, invoke.temp_method_sig_id, scene.ir_arena.invoke_args_of(invoke).first().copied()),
            _ => continue,
        };
        let name = scene
            .registry
            .method_sig_canonicalizer
            .get_ref(method_sig_id.max(0) as usize)
            .map(|signature| signature.method_sub_signature.method_name.to_string())
            .or_else(|| {
                temp_id.and_then(|id| {
                    scene
                        .registry
                        .temp_method_sig_canonicalizer
                        .get_ref(id as usize)
                        .map(|signature| signature.method_sub_signature.method_name.to_string())
                })
            })
            .unwrap_or_default();
        if !matches!(name.as_str(), "map" | "forEach" | "filter" | "find" | "some" | "every") {
            continue;
        }
        let base_type = match scene.ir_arena.value(base.into()) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        let Some(TypeData::Array { base_type_id, dimension, .. }) = scene.registry.type_canonicalizer.get(base_type) else {
            continue;
        };
        if dimension == 0 {
            continue;
        }
        let Some(arg) = arg else {
            continue;
        };
        let arg_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
        let Some(callback_id) = function_method_sig_id(scene, arg_type) else {
            continue;
        };
        let number_type_id = scene.registry.number_type_id();
        let element_type = if matches!(scene.registry.type_canonicalizer.get_ref(base_type_id), Some(TypeData::Generic { .. })) {
            0
        } else {
            base_type_id
        };
        updates.push((callback_id as u32, vec![element_type, number_type_id, base_type]));
    }
    for (callback_id, types) in updates {
        if let Some(callback) = scene.registry.method_sig_canonicalizer.get_mut(callback_id as usize) {
            // Skip the lexical-environment parameter, as TS's inferFunctionType does.
            let parameter_indices: Vec<usize> = callback
                .method_sub_signature
                .parameters
                .iter()
                .enumerate()
                .filter(|(_, parameter)| !parameter.name.starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX))
                .map(|(index, _)| index)
                .collect();
            apply_callback_parameter_types(callback, &parameter_indices, types, unknown_type);
        }
        sync_callback_parameter_locals(scene, callback_id as usize);
    }
}

fn apply_callback_parameter_types(callback: &mut crate::model::ark_signature::MethodSignature, parameter_indices: &[usize], types: Vec<u32>, unknown_type: u32) {
    for (parameter_index, type_id) in parameter_indices.iter().copied().zip(types) {
        if let Some(parameter) = callback.method_sub_signature.parameters.get_mut(parameter_index)
            && (is_unclear(parameter.type_id) || parameter.type_id == unknown_type)
        {
            parameter.type_id = type_id;
        }
    }
}

fn sync_callback_parameter_locals(scene: &mut Scene, callback_id: usize) {
    let mut updates = Vec::new();
    {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(callback_id) else {
            return;
        };
        let Some(body) = method.get_body() else {
            return;
        };
        let Some(signature) = method.get_signature(&scene.registry) else {
            return;
        };
        let locals = body.get_locals();
        for parameter in signature.method_sub_signature.parameters.iter() {
            if let Some(&value_id) = locals.get(&scene.ir_arena.strings, parameter.name.as_str()) {
                updates.push((value_id, parameter.type_id));
            }
        }
    }
    for (value_id, type_id) in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(value_id.into()) {
            local.type_id = type_id;
        }
    }
}

pub(in crate::inference) fn resolve_callback_parameters(scene: &mut Scene) {
    let hits = collect_callback_invoke_hits(scene);
    let updates = collect_callback_parameter_updates(scene, hits);
    apply_callback_parameter_updates(scene, updates);
}

fn collect_callback_invoke_hits(scene: &Scene) -> Vec<usize> {
    let threads = scene.options.resolved_parse_threads();
    let value_count = scene.ir_arena.values.len();
    if threads <= 1 || value_count < 2 {
        return collect_callback_invoke_hits_range(scene, 0, value_count);
    }
    let chunk_size = value_count.div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..value_count)
            .step_by(chunk_size)
            .map(|start| {
                let end = (start + chunk_size).min(value_count);
                scope.spawn(move || collect_callback_invoke_hits_range(scene, start, end))
            })
            .collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("callback hit worker panicked")).collect()
    })
}

fn collect_callback_invoke_hits_range(scene: &Scene, start: usize, end: usize) -> Vec<usize> {
    // Only invokes whose signature already has a function-typed parameter. Storing every
    // invoke was about 2M entries and was rebuilt on each converge round.
    let mut hits: Vec<usize> = Vec::new();
    for index in start..end {
        let (method_sig_id, temp_method_sig_id) = match &scene.ir_arena.values[index] {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => (invoke.method_sig_id, invoke.temp_method_sig_id),
            _ => continue,
        };
        let mut param_types = [0u32; 12];
        let param_count = {
            let signature = if method_sig_id >= 0 {
                scene.registry.method_sig_canonicalizer.get_ref(method_sig_id as usize)
            } else {
                temp_method_sig_id.and_then(|id| scene.registry.temp_method_sig_canonicalizer.get_ref(id as usize))
            };
            let Some(signature) = signature else {
                continue;
            };
            let parameters = &signature.method_sub_signature.parameters;
            if parameters.len() > param_types.len() {
                usize::MAX
            } else {
                parameters.iter().zip(param_types.iter_mut()).for_each(|(parameter, slot)| *slot = parameter.type_id);
                parameters.len()
            }
        };
        let has_callback_param = param_count == usize::MAX
            || param_types[..param_count]
                .iter()
                .any(|type_id| function_method_sig_id(scene, *type_id).is_some() || function_field_call_signature(scene, *type_id).is_some());
        if has_callback_param {
            hits.push(index);
        }
    }
    hits
}

fn collect_callback_parameter_updates(scene: &Scene, hits: Vec<usize>) -> Vec<(u32, Vec<u32>, Option<Vec<u32>>)> {
    let threads = scene.options.resolved_parse_threads();
    if threads <= 1 || hits.len() < 2 {
        return collect_callback_parameter_updates_for_hits(scene, &hits);
    }
    let chunk_size = hits.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = hits
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || collect_callback_parameter_updates_for_hits(scene, chunk)))
            .collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("callback parameter worker panicked")).collect()
    })
}

fn collect_callback_parameter_updates_for_hits(scene: &Scene, hits: &[usize]) -> Vec<(u32, Vec<u32>, Option<Vec<u32>>)> {
    let mut updates: Vec<(u32, Vec<u32>, Option<Vec<u32>>)> = Vec::new();
    for &value_index in hits {
        let real_generics = match &scene.ir_arena.values[value_index] {
            ValueData::InstanceInvokeExpr { base, .. } => {
                let base_type_id = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, *base);
                match scene.registry.type_canonicalizer.get_ref(base_type_id) {
                    Some(TypeData::Class {
                        real_generic_type_ids: Some(reals), ..
                    }) => Some(reals.clone()),
                    Some(TypeData::Array { base_type_id: element_type_id, .. }) => Some(vec![*element_type_id]),
                    _ => None,
                }
            }
            _ => None,
        };
        let invoke = match &scene.ir_arena.values[value_index] {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke,
            _ => continue,
        };
        let signature = if invoke.method_sig_id >= 0 {
            scene.registry.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize)
        } else {
            invoke.temp_method_sig_id.and_then(|id| scene.registry.temp_method_sig_canonicalizer.get_ref(id as usize))
        };
        let Some(signature) = signature else {
            continue;
        };
        for (index, &arg) in scene.ir_arena.invoke_args_of(invoke).iter().enumerate() {
            let Some(parameter) = signature.method_sub_signature.parameters.get(index) else {
                break;
            };
            // Optional callback parameters are `null | undefined | ((value: T) => R)`; TS
            // unwraps the union to its FunctionType member before matching parameters.
            let Some(target_id) = function_method_sig_id(scene, parameter.type_id).or_else(|| function_field_call_signature(scene, parameter.type_id).map(|(id, _)| id)) else {
                continue;
            };
            let arg_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
            let callback_id = function_method_sig_id(scene, arg_type).or_else(|| value_method_sig_id(scene, arg));
            let Some(callback_id) = callback_id else {
                continue;
            };
            let Some(target) = scene.registry.method_sig_canonicalizer.get_ref(target_id.max(0) as usize) else {
                continue;
            };
            let types: Vec<u32> = target.method_sub_signature.parameters.iter().map(|parameter| parameter.type_id).collect();
            updates.push((callback_id as u32, types, real_generics.clone()));
        }
    }
    updates
}

fn apply_callback_parameter_updates(scene: &mut Scene, updates: Vec<(u32, Vec<u32>, Option<Vec<u32>>)>) {
    for (callback_id, types, real_generics) in updates {
        let resolved = resolve_callback_parameter_types(scene, &types, real_generics.as_deref());
        apply_callback_signature_types(scene, callback_id, &resolved);
        sync_callback_parameter_locals(scene, callback_id as usize);
    }
}

fn resolve_callback_parameter_types(scene: &mut Scene, types: &[u32], real_generics: Option<&[u32]>) -> Vec<u32> {
    types
        .iter()
        .map(|&type_id| {
            let replaced = match real_generics {
                Some(reals) => crate::base::r#type::replace_type_with_real(&mut scene.registry, type_id, Some(reals), &mut Vec::new()),
                None => type_id,
            };
            if is_unclear(replaced) {
                resolve_unclear_type_at(scene, replaced, 0, None).unwrap_or(replaced)
            } else {
                replaced
            }
        })
        .collect()
}

fn apply_callback_signature_types(scene: &mut Scene, callback_id: u32, resolved: &[u32]) {
    let Some(callback) = scene.registry.method_sig_canonicalizer.get_mut(callback_id as usize) else {
        return;
    };
    // The callback's lexical-environment parameter is not part of the target function
    // signature; TS's inferFunctionType filters it before matching parameters.
    let parameter_indices: Vec<usize> = callback
        .method_sub_signature
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, parameter)| !parameter.name.starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX))
        .map(|(index, _)| index)
        .collect();
    let offset = parameter_indices.len().saturating_sub(resolved.len());
    for (index, type_id) in resolved.iter().copied().enumerate() {
        let Some(&parameter_index) = parameter_indices.get(index + offset) else {
            continue;
        };
        let Some(parameter) = callback.method_sub_signature.parameters.get_mut(parameter_index) else {
            continue;
        };
        if is_unclear(parameter.type_id) {
            parameter.type_id = type_id;
        }
    }
}

/// TS dataflow `paramSpread` / `mapArgWithParam`: a clear declared parameter type flows back
/// into an unclear argument local (`Number.parseFloat(%13)` gives `%13` the `string` type).
pub(in crate::inference) fn resolve_invoke_argument_types(scene: &mut Scene) {
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for value in &scene.ir_arena.values {
        let invoke = match value {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke,
            _ => continue,
        };
        let signature = if invoke.method_sig_id >= 0 {
            scene.registry.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize)
        } else if let Some(temp_id) = invoke.temp_method_sig_id {
            scene.registry.temp_method_sig_canonicalizer.get_ref(temp_id as usize)
        } else {
            None
        };
        let Some(signature) = signature else {
            continue;
        };
        for (index, &arg) in scene.ir_arena.invoke_args_of(invoke).iter().enumerate() {
            let Some(parameter) = signature.method_sub_signature.parameters.get(index) else {
                break;
            };
            let parameter_type = parameter.type_id;
            if parameter_type == 0 || is_unclear(parameter_type) {
                continue;
            }
            if matches!(
                scene.registry.type_canonicalizer.get_ref(parameter_type),
                Some(TypeData::Unknown | TypeData::Any | TypeData::Undefined | TypeData::Null | TypeData::Generic { .. })
            ) {
                continue;
            }
            if is_project_anonymous_class_type(scene, parameter_type) {
                continue;
            }
            let ValueData::Local(local) = scene.ir_arena.value(arg) else {
                continue;
            };
            if !is_unclear(local.type_id) {
                continue;
            }
            updates.push((arg.into(), parameter_type));
        }
    }
    for (arg, parameter_type) in updates {
        let current = match &scene.ir_arena.values[arg as usize] {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if !is_unclear(current) {
            continue;
        }
        if let ValueData::Local(local) = &mut scene.ir_arena.values[arg as usize] {
            local.type_id = parameter_type;
        }
    }
}

fn value_method_sig_id(scene: &Scene, value: ValueId) -> Option<i32> {
    let name_id = match scene.ir_arena.value(value) {
        ValueData::Local(local) => Some(local.name_id),
        ValueData::GlobalRef { name_id, .. } => Some(*name_id),
        _ => None,
    }?;
    let name = scene.ir_arena.strings.get_shared(name_id);
    if name.is_empty() {
        return None;
    }
    if let Some(ids) = scene.method_ids_by_name(&name) {
        for id in ids {
            let id = id.get();
            if let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(id as usize)
                && signature.method_sub_signature.method_name == name
            {
                return Some(id as i32);
            }
        }
        return None;
    }
    if !scene.method_name_index.is_empty() {
        return None;
    }
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.method_sub_signature.method_name == name {
            return Some(id as i32);
        }
    }
    None
}

pub(in crate::inference) fn function_method_sig_id(scene: &Scene, type_id: u32) -> Option<i32> {
    match scene.registry.type_canonicalizer.get_ref(type_id)? {
        TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } if *method_sig_id >= 0 => Some(*method_sig_id),
        _ => None,
    }
}

/// The call signature for a field holding a callable: either a FunctionType directly, or
/// TS's `Function` class, whose calls go through the Function interface's `call` method.
pub(in crate::inference) fn function_field_call_signature(scene: &Scene, field_type: u32) -> Option<(i32, Option<u32>)> {
    match scene.registry.type_canonicalizer.get_ref(field_type) {
        Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) => Some((*method_sig_id, *temp_sig_id)),
        Some(TypeData::Union { type_ids, .. }) => {
            // TS's changePtrInvokeExpr: pick a FunctionType member of the union first, else a
            // ClassType member (e.g. `Function | undefined` from Map.get).
            for id in type_ids {
                if let Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(*id) {
                    return Some((*method_sig_id, *temp_sig_id));
                }
            }
            for id in type_ids {
                if let Some(TypeData::Class { class_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(*id)
                    && scene
                        .registry
                        .class_sig_canonicalizer
                        .get_ref((*class_sig_id).max(0) as usize)
                        .is_some_and(|class| class.class_name == "Function")
                    && let Some(crate::registry::SdkGlobal::Class(function_id)) = crate::sdk::get_sdk_global(&scene.registry, "Function")
                {
                    let method = scene.registry.class_sig_canonicalizer.get_model(function_id as usize)?.get_method_with_name(&scene.registry, "call")?;
                    return Some((method.get_method_sig_id()? as i32, None));
                }
            }
            None
        }
        Some(TypeData::Class { class_sig_id, .. }) => {
            let is_function_class = scene
                .registry
                .class_sig_canonicalizer
                .get_ref((*class_sig_id).max(0) as usize)
                .map(|class| class.class_name == "Function")
                .unwrap_or(false);
            if !is_function_class {
                return None;
            }
            let Some(crate::registry::SdkGlobal::Class(function_id)) = crate::sdk::get_sdk_global(&scene.registry, "Function") else {
                return None;
            };
            let method = scene.registry.class_sig_canonicalizer.get_model(function_id as usize)?.get_method_with_name(&scene.registry, "call")?;
            Some((method.get_method_sig_id()? as i32, None))
        }
        _ => None,
    }
}

pub(in crate::inference) fn resolve_function_field_invokes(scene: &mut Scene) {
    let candidates: Vec<(usize, ValueId, u32)> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::InstanceInvokeExpr { base, .. } => {
                let base_type = match scene.ir_arena.value(*base) {
                    ValueData::Local(local) => local.type_id,
                    _ => return None,
                };
                Some((index, *base, base_type))
            }
            _ => None,
        })
        .collect();
    for (index, base, base_type) in candidates {
        let name = {
            let ValueData::InstanceInvokeExpr { invoke, .. } = &scene.ir_arena.values[index] else {
                continue;
            };
            invoke.method_name.as_deref().map(str::to_string).or_else(|| {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.method_name.to_string())
            })
        };
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            continue;
        };
        let Some((class, _)) = resolve_class(scene, base_type) else {
            continue;
        };
        if class.get_method_with_name(&scene.registry, &name).is_some() {
            continue;
        }
        let field = class
            .get_field_with_name(&mut scene.registry, &name)
            .or_else(|| class.get_static_field_with_name(&mut scene.registry, &name));
        let Some(field) = field else {
            continue;
        };
        let field_type = field.get_type_id(&scene.registry);
        let Some((method_sig_id, temp_sig_id)) = function_field_call_signature(scene, field_type) else {
            continue;
        };
        let field_ref = scene.ir_arena.add_value(ValueData::InstanceFieldRef {
            base,
            field: FieldRefData::new(field.get_field_sig_id(), None, Some(crate::base::ids::TypeId::from(field_type))),
        });
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &scene.ir_arena.values[index] {
            let mut invoke = invoke.clone();
            invoke.method_sig_id = method_sig_id;
            invoke.temp_method_sig_id = temp_sig_id;
            rewrite_value(scene, index, ValueData::PtrInvokeExpr { ptr: field_ref, invoke });
        }
    }
}

/// TS's changePtrInvokeExpr: calling a value of class type `Function` (rather than a
/// FunctionType) targets the SDK Function interface's `call` method.
pub(in crate::inference) fn function_class_call_signature(scene: &mut Scene, type_id: u32) -> Option<i32> {
    // TS's changePtrInvokeExpr unwraps a union: FunctionType member first, else ClassType.
    if let Some(TypeData::Union { type_ids, .. }) = scene.registry.type_canonicalizer.get_ref(type_id) {
        let members = type_ids.clone();
        for member in &members {
            if matches!(scene.registry.type_canonicalizer.get_ref(*member), Some(TypeData::Function { .. }))
                && let Some(id) = function_method_sig_id(scene, *member)
            {
                return Some(id);
            }
        }
        for member in &members {
            let is_function_class = match scene.registry.type_canonicalizer.get_ref(*member) {
                Some(TypeData::Class { class_sig_id, .. }) => scene
                    .registry
                    .class_sig_canonicalizer
                    .get_ref((*class_sig_id).max(0) as usize)
                    .map(|class| class.class_name == "Function")
                    .unwrap_or(false),
                _ => false,
            };
            if is_function_class && let Some(id) = function_class_call_signature(scene, *member) {
                return Some(id);
            }
        }
        return None;
    }
    let (class_sig_id, temp_sig_id, is_function_class) = match scene.registry.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => (*class_sig_id, *temp_sig_id, true),
        _ => (0, None, false),
    };
    if !is_function_class {
        return None;
    }
    let _ = temp_sig_id;
    let class = scene.registry.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize).cloned()?;
    let class_name = class.get_name(&scene.registry);
    // An interface call signature (`interface Callback<T> { (value: T): void }`) is lowered
    // to a method named `create`; a pointer whose local has that interface type calls it.
    let method_name = if class_name == "Function" { "call" } else { "create" };
    let method = class.get_method_with_name(&scene.registry, method_name)?;
    let signature = method.get_signature(&scene.registry).cloned()?;
    let (sig_id, _) = scene.registry.route_method_signature(&signature);
    (sig_id >= 0).then_some(sig_id)
}
