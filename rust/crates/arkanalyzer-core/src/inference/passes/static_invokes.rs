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

use super::super::calls::lookup::invoke_name;
use super::super::calls::overload::parameters_match_args;
use super::super::lookup::resolve_class;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::inference::scratch::INFER_SCRATCH;
use crate::inference::scratch::scratch_static_candidates;
use crate::inference::scratch::scratch_static_direct;
use crate::inference::scratch::scratch_static_nested;
use crate::model::ark_signature::MethodSignature;
use crate::registry::SdkGlobal;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

fn sdk_global_function(scene: &Scene, name: &str) -> Option<(i32, u32)> {
    let ids = scene.method_ids_by_name(name)?;
    for id in ids {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(id.get() as usize) else {
            continue;
        };
        let class_sig_id = signature.declaring_class_sig_id;
        if class_sig_id < 0 {
            continue;
        }
        let Some(class) = scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize) else {
            continue;
        };
        if class.class_name != crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
            continue;
        }
        let Some(file) = scene.registry.file_sig_canonicalizer.get_model(class.declaring_file_sig_id.max(0) as usize) else {
            continue;
        };
        if file.project_file || file.get_project_name(&scene.registry) != crate::sdk::BUILT_IN_NAME {
            continue;
        }
        return Some((class_sig_id, id.get()));
    }
    None
}

/// TS builds a named type reference (`SomeClass`, a type alias, a generic parameter) as an
/// `UnclearReferenceType` during class building and only resolves it inside inference, so a method
/// whose return annotation was a named reference keeps an unclear return type id when inference
/// reaches a call to it. Rust resolves those references during build, so for the purpose of TS's
/// `preInfer` decision a return type is "unclear at build" when it mentions a named type.
fn ts_build_time_type_unclear(reg: &crate::registry::Registry, type_id: u32) -> bool {
    match reg.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::Class { .. }) | Some(TypeData::AliasType { .. }) | Some(TypeData::Generic { .. }) | Some(TypeData::UnclearReference { .. }) => true,
        Some(TypeData::Array { base_type_id, .. }) => ts_build_time_type_unclear(reg, *base_type_id),
        Some(TypeData::Tuple { type_ids, .. }) | Some(TypeData::Union { type_ids, .. }) | Some(TypeData::Intersection { type_ids }) => type_ids.iter().any(|&id| ts_build_time_type_unclear(reg, id)),
        _ => false,
    }
}

/// TS's `ArkMethod.matchMethodSignature`: pick the declaration overload whose parameter window
/// and known argument types fit the call, falling back to the first fitting declaration and then
/// to the implementation signature.
fn match_declared_method_signature(scene: &Scene, method: &crate::model::ark_method::ArkMethod, args: &[ValueId]) -> Option<(u32, MethodSignature)> {
    let impl_id = method.get_method_sig_id()?;
    let impl_signature = method.get_signature(&scene.registry)?.clone();
    let Some(declares) = method.get_declare_sig_ids() else {
        return Some((impl_id, impl_signature));
    };
    let mut fallback: Option<(u32, MethodSignature)> = None;
    for &declare_id in declares {
        let Some(declare) = scene.registry.method_sig_canonicalizer.get_ref(declare_id as usize) else {
            continue;
        };
        let parameters = &declare.method_sub_signature.parameters;
        let max = parameters.len();
        let mut min = 0;
        while min < max && !parameters[min].optional {
            min += 1;
        }
        if args.len() < min || args.len() > max {
            continue;
        }
        if fallback.is_none() {
            fallback = Some((declare_id, declare.clone()));
        }
        if parameters_match_args(scene, declare, args) {
            return Some((declare_id, declare.clone()));
        }
    }
    Some(fallback.unwrap_or((impl_id, impl_signature)))
}

/// When the signature's declaring class is a project default class that has a method
/// with the signature's name, return that method id (a same-file method chosen at lowering).
fn file_default_method_for_signature(scene: &Scene, signature: &MethodSignature) -> Option<u32> {
    let class_id = signature.declaring_class_sig_id;
    if class_id <= 0 {
        return None;
    }
    let class = scene.registry.class_sig_canonicalizer.get_model(class_id as usize)?;
    if class.get_name(&scene.registry) != crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
        return None;
    }
    let file = scene.registry.file_sig_canonicalizer.get_model(class.get_declaring_file_id().max(0) as usize)?;
    if !file.project_file {
        return None;
    }
    let target_class = if let Some(namespace_id) = class.get_declaring_namespace_sig_id() {
        scene
            .registry
            .namespace_sig_canonicalizer
            .get_model(namespace_id as usize)
            .and_then(|namespace| namespace.get_default_class(&scene.registry))?
    } else {
        file.get_default_class(&scene.registry)?
    };
    let method = target_class.get_method_with_name(&scene.registry, &signature.method_sub_signature.method_name)?;
    // Closure/function return types are refined by later passes; keep the regular
    // name-based resolution for those so the invoke signature follows the update.
    let method_signature = method.get_signature(&scene.registry)?;
    if matches!(
        scene.registry.type_canonicalizer.get_ref(method_signature.method_sub_signature.return_type_id),
        Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. })
    ) {
        return None;
    }
    method.get_method_sig_id()
}

fn static_invoke_name(scene: &Scene, index: usize) -> Option<&str> {
    let ValueData::StaticInvokeExpr { invoke } = &scene.ir_arena.values[index] else {
        return None;
    };
    if let Some(name) = invoke.method_name.as_deref().filter(|name| !name.is_empty()) {
        return Some(name);
    }
    if let Some(name) = invoke
        .signature
        .as_ref()
        .map(|signature| signature.method_sub_signature.method_name.as_str())
        .filter(|name| !name.is_empty())
    {
        return Some(name);
    }
    scene
        .registry
        .method_sig_canonicalizer
        .get_ref(invoke.method_sig_id.max(0) as usize)
        .map(|signature| signature.method_sub_signature.method_name.as_str())
        .filter(|name| !name.is_empty())
}

fn static_invoke_already(scene: &Scene, index: usize, sig_id: i32, temp_id: Option<u32>) -> bool {
    match &scene.ir_arena.values[index] {
        ValueData::StaticInvokeExpr { invoke } => invoke.method_sig_id == sig_id && invoke.temp_method_sig_id == temp_id && invoke.signature.is_some(),
        _ => false,
    }
}

enum StaticAction {
    /// Same-file resolution, including the overload picked for an unclear return.
    SameFile {
        method_id: u32,
        signature: MethodSignature,
    },
    /// Canonical signature already declares this class and has no temp class.
    RoutedDirect {
        method_id: u32,
    },
    Routed {
        class_id: i32,
        method_id: u32,
    },
}

fn classify_static_invoke(scene: &Scene, index: usize, combined: &HashMap<String, (i32, u32)>) -> Option<StaticAction> {
    let same_file_method = match &scene.ir_arena.values[index] {
        ValueData::StaticInvokeExpr { invoke } => {
            if invoke.method_sig_id >= 0 {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id as usize)
                    .and_then(|signature| file_default_method_for_signature(scene, signature))
            } else {
                invoke.signature.as_ref().and_then(|signature| file_default_method_for_signature(scene, signature))
            }
        }
        _ => None,
    };
    if let Some(method_id) = same_file_method {
        let method = scene.registry.method_sig_canonicalizer.get_model(method_id as usize);
        let select_overload = method
            .and_then(|method| method.get_signature(&scene.registry))
            .map(|signature| ts_build_time_type_unclear(&scene.registry, signature.method_sub_signature.return_type_id))
            .unwrap_or(false);
        // Stable same-file targets are rewritten once. Unclear returns stay on the
        // overload picker, whose chosen signature can still change on a later pass.
        if !select_overload && static_invoke_already(scene, index, method_id as i32, None) {
            return None;
        }
        let selected = if select_overload {
            let args: Vec<ValueId> = match &scene.ir_arena.values[index] {
                ValueData::StaticInvokeExpr { invoke } => scene.ir_arena.invoke_args_of(invoke).to_vec(),
                _ => Vec::new(),
            };
            scene
                .registry
                .method_sig_canonicalizer
                .get_model(method_id as usize)
                .and_then(|method| match_declared_method_signature(scene, method, &args))
        } else {
            method.and_then(|method| method.get_signature(&scene.registry).cloned()).map(|signature| (method_id, signature))
        };
        let (selected_id, mut signature) = selected?;
        signature.declaring_class_temp_sig_id = None;
        return Some(StaticAction::SameFile { method_id: selected_id, signature });
    }

    let name = static_invoke_name(scene, index)?;
    let default_name = crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME;
    // If the invoke already resolves to a static method on a concrete (non-default)
    // class (e.g. via resolve_invoke_raw's declared-class path: `InstanceField2.main()`),
    // keep that target; the bare-name default-class map below would pick an unrelated
    // default class's method (e.g. AVMetadataLiteral's %dflt.main).
    let concrete_class_method = match &scene.ir_arena.values[index] {
        ValueData::StaticInvokeExpr { invoke } => {
            let class_id = if invoke.method_sig_id >= 0 {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id as usize)
                    .map(|signature| signature.declaring_class_sig_id)
            } else {
                invoke.signature.as_ref().map(|signature| signature.declaring_class_sig_id)
            };
            class_id
                .and_then(|id| scene.registry.class_sig_canonicalizer.get_model(id.max(0) as usize))
                .is_some_and(|class| class.get_signature(&scene.registry).class_name != default_name && class.get_static_method_with_name(&scene.registry, name).is_some())
        }
        _ => false,
    };
    if concrete_class_method {
        return None;
    }
    let (class_id, method_id) = combined.get(name).copied().or_else(|| sdk_global_function(scene, name))?;
    let keep_existing = match &scene.ir_arena.values[index] {
        ValueData::StaticInvokeExpr { invoke } => {
            invoke.signature.as_ref().is_some_and(|existing| {
                existing.method_sub_signature.method_name.contains('$')
                    && scene
                        .registry
                        .class_sig_canonicalizer
                        .get_ref(existing.declaring_class_sig_id.max(0) as usize)
                        .is_some_and(|class| class.class_name != default_name)
            }) && scene
                .registry
                .class_sig_canonicalizer
                .get_ref(class_id.max(0) as usize)
                .is_some_and(|class| class.class_name == default_name)
        }
        _ => false,
    };
    if keep_existing {
        return None;
    }
    let direct = scene
        .registry
        .method_sig_canonicalizer
        .get_ref(method_id as usize)
        .is_some_and(|signature| signature.declaring_class_sig_id == class_id && signature.declaring_class_temp_sig_id.is_none());
    if direct {
        return Some(StaticAction::RoutedDirect { method_id });
    }
    Some(StaticAction::Routed { class_id, method_id })
}

fn fill_default_class_method_map(scene: &Scene, combined: &mut HashMap<String, (i32, u32)>, direct: &mut HashMap<String, u32>, nested: &mut HashMap<String, u32>) {
    let default_name = crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME;
    let mut seen: HashSet<i32> = HashSet::new();
    for id in 0..scene.registry.class_sig_canonicalizer.size() {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        // Same walk as `Scene::get_classes`: first model for a class id, project files only.
        if !seen.insert(class.class_sig_id) {
            continue;
        }
        let Some(file) = scene.registry.file_sig_canonicalizer.get_model(class.declaring_file_id as usize) else {
            continue;
        };
        if !file.project_file {
            continue;
        }
        if class.get_signature(&scene.registry).class_name != default_name {
            continue;
        }
        let class_id = class.class_sig_id;
        direct.clear();
        nested.clear();
        for (name, ids) in class.method_name_index.iter().chain(class.static_method_name_index.iter()) {
            let Some(&first) = ids.first() else {
                continue;
            };
            direct.entry(name.to_string()).or_insert(first.get());
            let Some(rest) = name.strip_prefix('%').and_then(|value| value.split_once('$')).map(|(_, rest)| rest) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            let target_name = &name[1..name.len() - rest.len() - 1];
            let target_exists = class.method_name_index.contains_key(rest) || class.static_method_name_index.contains_key(rest);
            if target_exists {
                nested.entry(target_name.to_string()).or_insert(first.get());
            }
        }
        // direct overwrites nested on the same name, matching the old class_map insert order.
        for (name, method_id) in nested.drain() {
            direct.entry(name).or_insert(method_id);
        }
        for (name, method_id) in direct.drain() {
            combined.entry(name).or_insert((class_id, method_id));
        }
    }
}

pub(in crate::inference) fn resolve_static_invokes(scene: &mut Scene) {
    let mut candidates = scratch_static_candidates();
    candidates.clear();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::StaticInvokeExpr { invoke } = value else {
            continue;
        };
        let named = invoke.method_name.as_ref().is_some_and(|name| !name.is_empty())
            || invoke.signature.as_ref().is_some_and(|signature| !signature.method_sub_signature.method_name.is_empty())
            || scene
                .registry
                .method_sig_canonicalizer
                .get_ref(invoke.method_sig_id.max(0) as usize)
                .is_some_and(|signature| !signature.method_sub_signature.method_name.is_empty());
        if named {
            candidates.push(index);
        }
    }
    if candidates.is_empty() {
        return;
    }

    let mut combined = INFER_SCRATCH.with(|slot| std::mem::take(&mut slot.borrow_mut().static_combined));
    if combined.is_empty() {
        let mut direct = scratch_static_direct();
        let mut nested = scratch_static_nested();
        fill_default_class_method_map(scene, &mut combined, &mut direct, &mut nested);
    }

    for &index in candidates.iter() {
        let Some(action) = classify_static_invoke(scene, index, &combined) else {
            continue;
        };
        match action {
            StaticAction::SameFile { method_id, signature } => {
                if let ValueData::StaticInvokeExpr { invoke } = &mut scene.ir_arena.values[index] {
                    invoke.method_sig_id = method_id as i32;
                    invoke.temp_method_sig_id = None;
                    invoke.signature = Some(SharedMethodSignature::new(signature));
                }
            }
            StaticAction::RoutedDirect { method_id } => {
                if static_invoke_already(scene, index, method_id as i32, None) {
                    continue;
                }
                let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(method_id as usize).cloned() else {
                    continue;
                };
                if let ValueData::StaticInvokeExpr { invoke } = &mut scene.ir_arena.values[index] {
                    invoke.method_sig_id = method_id as i32;
                    invoke.temp_method_sig_id = None;
                    invoke.signature = Some(SharedMethodSignature::new(signature));
                }
            }
            StaticAction::Routed { class_id, method_id } => {
                let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id as usize) else {
                    continue;
                };
                let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
                    continue;
                };
                signature.declaring_class_sig_id = class_id;
                signature.declaring_class_temp_sig_id = None;
                let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
                if static_invoke_already(scene, index, sig_id, temp_id) {
                    continue;
                }
                if let ValueData::StaticInvokeExpr { invoke } = &mut scene.ir_arena.values[index] {
                    invoke.method_sig_id = sig_id;
                    invoke.temp_method_sig_id = temp_id;
                    invoke.signature = Some(SharedMethodSignature::new(signature));
                }
            }
        }
    }
    INFER_SCRATCH.with(|slot| slot.borrow_mut().static_combined = combined);
}

pub(in crate::inference) fn build_for_of_array_cache(scene: &Scene) -> std::collections::HashMap<u32, bool> {
    use std::collections::{HashMap, HashSet};
    let mut next_base: HashMap<u32, u32> = HashMap::new();
    let mut iter_base: HashMap<u32, u32> = HashMap::new();
    let mut source: HashMap<u32, u32> = HashMap::new();
    let mut static_left: HashSet<u32> = HashSet::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let left: u32 = (*left).into();
        match scene.ir_arena.value(*right) {
            ValueData::InstanceInvokeExpr { base, invoke } => {
                if invoke_name(scene, invoke) == "next" {
                    next_base.entry(left).or_insert((*base).into());
                } else {
                    iter_base.entry(left).or_insert((*base).into());
                }
            }
            ValueData::StaticInvokeExpr { .. } => {
                static_left.insert(left);
            }
            ValueData::Local(_) => {
                source.entry(left).or_insert((*right).into());
            }
            _ => {}
        }
    }
    let is_static_source = |mut local: u32| -> bool {
        for _ in 0..8 {
            if static_left.contains(&local) {
                return true;
            }
            let Some(&next) = source.get(&local) else {
                return false;
            };
            local = next;
        }
        false
    };
    let mut result = HashMap::new();
    for (&done_local, &iter_local) in &next_base {
        let is_array = iter_base.get(&iter_local).is_some_and(|&base_local| {
            matches!(scene.ir_arena.value(ValueId::from(base_local)), ValueData::Local(local) if matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(TypeData::Array { .. })))
                && !is_static_source(base_local)
        });
        result.insert(done_local, is_array);
    }
    result
}

pub(in crate::inference) fn for_of_return_done_field(scene: &mut Scene) -> Option<(i32, u32)> {
    let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, "IteratorReturnResult") else {
        return None;
    };
    let class = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize)?.clone();
    let field = class.get_field_with_name(&mut scene.registry, "done")?;
    Some((field.get_field_sig_id(), field.get_type_id(&scene.registry)))
}

/// TS's `ArkNewExprInference` retires the temp class of a `new` expression once the type
/// resolves to a formal class, recording the formal class as its replacement. Signatures
/// that still point at that temp class then print (and resolve) as the formal class.
pub(in crate::inference) fn retire_new_expr_temp_class(scene: &mut Scene, temp_sig_id: Option<u32>, formal_type_id: u32) {
    let Some(temp_id) = temp_sig_id else {
        return;
    };
    let formal_class_sig_id = match scene.registry.type_canonicalizer.get(formal_type_id) {
        Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => class_sig_id,
        _ => return,
    };
    scene.registry.temp_class_sig_canonicalizer.retire_with_replacement(temp_id as usize, formal_class_sig_id);
}

pub(in crate::inference) fn resolve_new_exprs(scene: &mut Scene) {
    let candidates = collect_new_expr_candidates(scene);
    let namespace_member_types = collect_namespace_member_types(scene);
    let local_types = collect_temp_local_types(scene, &candidates);
    resolve_new_expr_candidates(scene, candidates, &namespace_member_types, &local_types);
    let targets = assign_new_expr_local_types_and_collect_targets(scene);
    retarget_new_expr_constructors(scene, targets);
}

fn collect_new_expr_candidates(scene: &Scene) -> Vec<(usize, u32)> {
    scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::NewExpr { class_type_id } => Some((index, *class_type_id)),
            _ => None,
        })
        .collect()
}

fn collect_namespace_member_types(scene: &mut Scene) -> std::collections::HashMap<String, u32> {
    let mut namespace_member_types: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let namespace_name = namespace.get_name(&scene.registry);
        let class_sig_ids = namespace.get_top_class_sig_ids().to_vec();
        for top_id in class_sig_ids {
            let Some(class) = scene.registry.class_sig_canonicalizer.get_model(top_id as usize) else {
                continue;
            };
            let class_sig_id = class.get_class_sig_id();
            if class_sig_id < 0 {
                continue;
            }
            let Some(signature) = scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize) else {
                continue;
            };
            if signature.class_name.is_empty() {
                continue;
            }
            let key = format!("{namespace_name}.{}", signature.class_name);
            if namespace_member_types.contains_key(&key) {
                continue;
            }
            let signature = signature.to_owned();
            let type_id = scene.registry.class_type_id(&signature, None);
            namespace_member_types.insert(key, type_id);
        }
    }
    namespace_member_types
}

fn collect_temp_local_types(scene: &Scene, candidates: &[(usize, u32)]) -> std::collections::HashMap<String, u32> {
    // Only temp-class names can fall back to a local's type; building a map of every local
    // (4M entries, cloned names) cost ~565 MB of RSS transient on scene_board.
    let needed_names: std::collections::HashSet<&str> = candidates
        .iter()
        .filter_map(|&(_, class_type_id)| match scene.registry.type_canonicalizer.get_ref(class_type_id) {
            Some(TypeData::Class { temp_sig_id: Some(temp_id), .. }) => scene.registry.temp_class_sig_canonicalizer.get_ref(*temp_id as usize).map(|signature| signature.class_name.as_str()),
            _ => None,
        })
        .collect();
    let mut local_types: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    if !needed_names.is_empty() {
        for value in &scene.ir_arena.values {
            let ValueData::Local(local) = value else {
                continue;
            };
            let name = crate::base::ir::local_str(&scene.ir_arena.strings, local);
            if !needed_names.contains(name) || local_types.contains_key(name) {
                continue;
            }
            local_types.insert(name.to_string(), local.type_id);
        }
    }
    local_types
}

fn resolve_new_expr_candidates(
    scene: &mut Scene,
    candidates: Vec<(usize, u32)>,
    namespace_member_types: &std::collections::HashMap<String, u32>,
    local_types: &std::collections::HashMap<String, u32>,
) {
    for (index, class_type_id) in candidates {
        let (temp_sig_id, namespace_resolved) = match scene.registry.type_canonicalizer.get_ref(class_type_id) {
            Some(TypeData::Class {
                temp_sig_id: Some(temp_id),
                class_sig_id,
                ..
            }) if *class_sig_id <= 0 => (
                Some(*temp_id),
                scene
                    .registry
                    .temp_class_sig_canonicalizer
                    .get_ref(*temp_id as usize)
                    .and_then(|signature| namespace_member_types.get(signature.class_name.as_str()).copied()),
            ),
            _ => (None, None),
        };
        if let Some(resolved_type) = namespace_resolved {
            retire_new_expr_temp_class(scene, temp_sig_id, resolved_type);
            if let ValueData::NewExpr { class_type_id } = &mut scene.ir_arena.values[index] {
                *class_type_id = resolved_type;
            }
            continue;
        }
        let resolved = resolve_class(scene, class_type_id).or_else(|| {
            let local_type = match scene.registry.type_canonicalizer.get_ref(class_type_id) {
                Some(TypeData::Class { temp_sig_id: Some(temp_id), .. }) => scene
                    .registry
                    .temp_class_sig_canonicalizer
                    .get_ref(*temp_id as usize)
                    .and_then(|signature| local_types.get(signature.class_name.as_str()).copied()),
                _ => None,
            }?;
            resolve_class(scene, local_type)
        });
        if let Some((_, formal_id)) = resolved {
            retire_new_expr_temp_class(scene, temp_sig_id, formal_id);
            if let ValueData::NewExpr { class_type_id } = &mut scene.ir_arena.values[index] {
                *class_type_id = formal_id;
            }
        }
    }
}

fn assign_new_expr_local_types_and_collect_targets(scene: &mut Scene) -> HashMap<ValueId, i32> {
    let default_class_marker = format!("${}-", crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME);
    let mut targets: HashMap<ValueId, i32> = HashMap::new();
    for stmt_index in 0..scene.ir_arena.stmts.len() {
        let assigned = match &scene.ir_arena.stmts[stmt_index].kind {
            StmtKind::Assign { left, right } => Some((*left, *right)),
            _ => None,
        };
        let Some((left, right)) = assigned else {
            continue;
        };
        let Some(class_type_id) = (match &scene.ir_arena.values[right.get() as usize] {
            ValueData::NewExpr { class_type_id } => Some(*class_type_id),
            _ => None,
        }) else {
            continue;
        };
        if let ValueData::Local(local) = &mut scene.ir_arena.values[left.get() as usize] {
            local.type_id = class_type_id;
        }
        if let Some(TypeData::Class { class_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(class_type_id)
            && *class_sig_id > 0
            && scene
                .registry
                .class_sig_canonicalizer
                .get_ref(*class_sig_id as usize)
                .is_some_and(|signature| signature.class_name.contains(&default_class_marker))
        {
            targets.entry(left).or_insert(*class_sig_id);
        }
    }
    targets
}

fn retarget_new_expr_constructors(scene: &mut Scene, targets: HashMap<ValueId, i32>) {
    if targets.is_empty() {
        return;
    }
    let mut updates: Vec<(usize, MethodSignature)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceInvokeExpr { base, invoke } = value else {
            continue;
        };
        let is_constructor = invoke
            .method_name
            .as_deref()
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.as_str()))
            .or_else(|| {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.method_name.as_str())
            })
            == Some("constructor");
        if !is_constructor {
            continue;
        }
        let Some(&formal_id) = targets.get(base) else {
            continue;
        };
        let declaring = invoke.signature.as_ref().map(|signature| signature.declaring_class_sig_id).unwrap_or(-1);
        if declaring == formal_id {
            continue;
        }
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(formal_id.max(0) as usize) else {
            continue;
        };
        let Some(method) = class.get_method_with_name(&scene.registry, "constructor") else {
            continue;
        };
        let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
            continue;
        };
        signature.declaring_class_sig_id = formal_id;
        signature.declaring_class_temp_sig_id = None;
        updates.push((index, signature));
    }
    for (index, signature) in updates {
        let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
            invoke.signature = Some(SharedMethodSignature::new(signature));
            invoke.method_sig_id = method_sig_id;
            invoke.temp_method_sig_id = temp_method_sig_id;
        }
    }
}
