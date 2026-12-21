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

use super::super::calls::lookup::field_name_for_ref;
use super::super::lookup::resolve_class;
use super::super::members::field_lookup_in_class;
use super::super::rewrite_value;
use super::super::types::generics::specialize_return_type;
use super::super::types::resolve::resolve_unclear_type_at;
use super::super::values::method::collect_class_ids;
use crate::base::ir::InvokeExprData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::SharedStr;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::inference::scratch::scratch_unclear_locals;
use crate::registry::Registry;
use crate::scene::Scene;
use std::collections::HashMap;

pub(crate) fn sync_unknown_field_locals(scene: &mut Scene) {
    let mut candidates = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let (ValueData::Local(local), ValueData::InstanceFieldRef { base, field, .. }) = (scene.ir_arena.value(*left), scene.ir_arena.value(*right)) else {
            continue;
        };
        if local.type_id == 0 {
            continue;
        }
        let ValueData::Local(base) = scene.ir_arena.value(*base) else {
            continue;
        };
        let base_type = base.type_id;
        candidates.push((*left, base_type, field_name_for_ref(scene, field), field.clone()));
    }
    let mut updates = Vec::new();
    for (left, base_type, field_name, field) in candidates {
        let Some((class, _)) = resolve_class(scene, base_type) else {
            continue;
        };
        if class.get_category() == crate::model::ark_class::class_category::ENUM
            && class
                .get_fields(&scene.registry)
                .iter()
                .any(|candidate| candidate.get_name(&scene.registry).eq_ignore_ascii_case(&field_name))
        {
            continue;
        }
        // TS's `getFieldWithName` lookup only sees direct instance fields, but a field
        // inherited from a superclass (`this.id` in User -> Account.id) or a static member
        // reached through `this` (`this.#userCount` in a static block) is still a real field:
        // do not reset those locals to Unknown.
        let mut found = field_lookup_in_class(scene, &class, &field_name).is_some()
            || class.get_static_field_with_name(&mut scene.registry, &field_name).is_some()
            || class.get_field_with_name(&mut scene.registry, &field_name).is_some();
        // `Number.MAX_VALUE` is a declared static field of `NumberConstructor` while the base
        // local types to `Number`; the field reference already carries that declaring class.
        if !found {
            found = field_is_declared_in_field_class(scene, &field, &field_name);
        }
        if !found {
            updates.push(left);
        }
    }
    for left in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
            local.type_id = 0;
        }
    }
}

fn field_is_declared_in_field_class(scene: &mut Scene, field: &crate::base::ir::FieldRefData, field_name: &str) -> bool {
    let declared_field = if field.get_field_sig_id() >= 0 {
        scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize)
    } else {
        field.temp_sig().and_then(|temp| scene.registry.temp_field_sig_canonicalizer.get(temp.get() as usize))
    };
    let Some(declared) = declared_field else {
        return false;
    };
    let Some(declaring_class_id) = declared.declaring_class_sig_id else {
        return false;
    };
    let Some(declaring_class) = scene.registry.class_sig_canonicalizer.get_model(declaring_class_id.max(0) as usize).cloned() else {
        return false;
    };
    field_lookup_in_class(scene, &declaring_class, field_name).is_some()
        || declaring_class.get_static_field_with_name(&mut scene.registry, field_name).is_some()
        || declaring_class.get_field_with_name(&mut scene.registry, field_name).is_some()
}

pub(in crate::inference) fn sync_unknown_invoke_locals(scene: &mut Scene) {
    let mut updates = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*left) else {
            continue;
        };
        if local.type_id == 0 {
            continue;
        }
        let ValueData::StaticInvokeExpr { invoke } = scene.ir_arena.value(*right) else {
            continue;
        };
        let name = invoke.method_name.as_deref().map(str::to_string);
        if name.as_deref() == Some("create") {
            updates.push(*left);
        }
    }
    for left in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
            local.type_id = 0;
        }
    }
}

/// Keyof-typed parameter locals/ParameterRefs can end up with a build-time `keyof typeof x`
/// while the signature resolves later (type mutation happens in resolve_unclear_type_at).
/// TS keeps those in sync; only touch Keyof parameters so other parameter locals keep their
/// build-time types (a full re-sync regresses viewtree heavily).
pub(in crate::inference) fn sync_keyof_parameter_values(scene: &mut Scene) {
    let class_ids: Vec<i32> = {
        let mut ids = Vec::new();
        for file in scene.project_file_refs() {
            collect_class_ids(file, &scene.registry, &mut ids);
        }
        ids
    };
    let mut methods: Vec<(Option<u32>, Option<std::sync::Arc<crate::model::ark_body::ArkBody>>)> = Vec::new();
    for class_id in class_ids {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize) else {
            continue;
        };
        for method_id in class.get_method_ids(&scene.registry, false) {
            let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id.get() as usize) else {
                continue;
            };
            methods.push((method.get_method_sig_id(), method.body.clone()));
        }
    }
    let mut local_updates: Vec<(u32, u32)> = Vec::new();
    let mut ref_candidates: Vec<(u32, u32)> = Vec::new(); // (value id, new type)
    for (signature_id, body) in methods {
        let Some(signature_id) = signature_id else {
            continue;
        };
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(signature_id as usize) else {
            continue;
        };
        let keyof_params: Vec<(u32, String, u32)> = signature
            .method_sub_signature
            .parameters
            .iter()
            .enumerate()
            .filter_map(|(index, parameter)| match scene.registry.type_canonicalizer.get_ref(parameter.type_id) {
                Some(TypeData::Keyof { .. }) => Some((index as u32, parameter.name.clone(), parameter.type_id)),
                _ => None,
            })
            .collect();
        if keyof_params.is_empty() {
            continue;
        }
        let Some(body) = body.as_deref() else {
            continue;
        };
        for (_, name, type_id) in &keyof_params {
            if let Some(&value_id) = body.get_locals().get(&scene.ir_arena.strings, name.as_str()) {
                local_updates.push((value_id, *type_id));
            }
        }
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let mut value_ids = Vec::new();
        for stmt_id in scene.cfgs[cfg_id as usize].iter_stmts() {
            match &scene.ir_arena.stmt(stmt_id).kind {
                StmtKind::Assign { left, right } => {
                    value_ids.push(*left);
                    value_ids.push(*right);
                }
                StmtKind::Invoke { invoke_expr } | StmtKind::If { condition_expr: invoke_expr } | StmtKind::Return { op: invoke_expr } | StmtKind::Throw { op: invoke_expr } => {
                    value_ids.push(*invoke_expr)
                }
                _ => {}
            }
        }
        for value_id in value_ids {
            let ValueData::ParameterRef { index, param_type_id } = scene.ir_arena.value(value_id) else {
                continue;
            };
            if !matches!(scene.registry.type_canonicalizer.get_ref(*param_type_id), Some(TypeData::Keyof { .. })) {
                continue;
            }
            if let Some((_, _, type_id)) = keyof_params.iter().find(|(param_index, _, _)| param_index == index) {
                ref_candidates.push((value_id.into(), *type_id));
            }
        }
    }
    for (value_id, type_id) in local_updates {
        if let ValueData::Local(local) = &mut scene.ir_arena.values[value_id as usize] {
            if matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(TypeData::Keyof { .. })) {
                local.type_id = type_id;
            }
        }
    }
    for (value_id, type_id) in ref_candidates {
        if let ValueData::ParameterRef { param_type_id, .. } = &mut scene.ir_arena.values[value_id as usize] {
            *param_type_id = type_id;
        }
    }
}

type ParameterSyncMethod = (Option<u32>, bool, Option<std::sync::Arc<crate::model::ark_body::ArkBody>>);

pub(in crate::inference) fn sync_parameter_refs(scene: &mut Scene) {
    let class_ids: Vec<i32> = {
        let mut ids = Vec::new();
        for file in scene.project_file_refs() {
            collect_class_ids(file, &scene.registry, &mut ids);
        }
        ids
    };
    let mut methods: Vec<ParameterSyncMethod> = Vec::new();
    for class_id in class_ids {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize) else {
            continue;
        };
        for method_id in class.get_method_ids(&scene.registry, false) {
            let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id.get() as usize) else {
                continue;
            };
            methods.push((method.get_method_sig_id(), method.get_name(&scene.registry).starts_with("%AM"), method.body.clone()));
        }
    }
    let threads = scene.options.resolved_parse_threads();
    let updates: Vec<(ValueId, u32)> = if threads <= 1 || methods.len() < 2 {
        collect_parameter_ref_updates(scene, &methods)
    } else {
        let scene_ref: &Scene = scene;
        let chunk_size = methods.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let handles: Vec<_> = methods.chunks(chunk_size).map(|chunk| scope.spawn(move || collect_parameter_ref_updates(scene_ref, chunk))).collect();
            handles.into_iter().flat_map(|handle| handle.join().expect("parameter ref worker panicked")).collect()
        })
    };
    for (value_id, type_id) in updates {
        if let ValueData::ParameterRef { param_type_id, .. } = &mut scene.ir_arena.values[value_id.get() as usize] {
            *param_type_id = type_id;
        }
    }
}

fn collect_parameter_ref_updates(scene: &Scene, methods: &[ParameterSyncMethod]) -> Vec<(ValueId, u32)> {
    let mut updates = Vec::new();
    for (signature_id, is_anonymous, body) in methods {
        let signature_id = *signature_id;
        let Some(signature_id) = signature_id else {
            continue;
        };
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(signature_id as usize) else {
            continue;
        };
        let types: Vec<u32> = signature
            .method_sub_signature
            .parameters
            .iter()
            .map(|parameter| {
                if *is_anonymous && matches!(scene.registry.type_canonicalizer.get_ref(parameter.type_id), Some(TypeData::Generic { .. })) {
                    0
                } else {
                    parameter.type_id
                }
            })
            .collect();
        let Some(body) = body.as_deref() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let mut value_ids = Vec::new();
        for stmt_id in scene.cfgs[cfg_id as usize].iter_stmts() {
            let stmt = scene.ir_arena.stmt(stmt_id).kind.clone();
            match stmt {
                StmtKind::Assign { left, right } => {
                    value_ids.push(left);
                    value_ids.push(right);
                }
                StmtKind::Invoke { invoke_expr } | StmtKind::If { condition_expr: invoke_expr } | StmtKind::Return { op: invoke_expr } | StmtKind::Throw { op: invoke_expr } => {
                    value_ids.push(invoke_expr)
                }
                _ => {}
            }
        }
        for value_id in value_ids {
            let ValueData::ParameterRef { index, .. } = &scene.ir_arena.values[value_id.get() as usize] else {
                continue;
            };
            if let Some(&type_id) = types.get(*index as usize) {
                updates.push((value_id, type_id));
            }
        }
    }
    updates
}

pub(in crate::inference) fn sync_this_locals(scene: &mut Scene) {
    let mut updates = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let (ValueData::Local(local), ValueData::ThisRef { type_id }) = (scene.ir_arena.value(*left), scene.ir_arena.value(*right)) else {
            continue;
        };
        if crate::base::ir::local_str(&scene.ir_arena.strings, local) == "this" {
            updates.push((*left, *type_id));
        }
    }
    for (left, type_id) in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
            local.type_id = type_id;
        }
    }
}

pub(in crate::inference) fn sync_super_locals(scene: &mut Scene) {
    // The builder keeps the implicit `super` receiver as a bare Local without declaring a
    // body local for it, so derive its type from the superclass method it invokes
    // (`super.move(...)`'s declaring class is the base class).
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for value in &scene.ir_arena.values {
        let ValueData::InstanceInvokeExpr { base, invoke } = value else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*base) else {
            continue;
        };
        if crate::base::ir::local_str(&scene.ir_arena.strings, local) != crate::base::names::source::SUPER_NAME || !is_unclear(local.type_id) {
            continue;
        }
        let signature = invoke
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
            });
        let Some(signature) = signature else {
            continue;
        };
        let class_id = signature.declaring_class_sig_id;
        if class_id <= 0 {
            continue;
        }
        let Some(class_signature) = scene.registry.class_sig_canonicalizer.get_ref(class_id as usize).cloned() else {
            continue;
        };
        updates.push(((*base).into(), scene.registry.class_type_id(&class_signature, None)));
    }
    for (value_id, type_id) in updates {
        if let Some(ValueData::Local(local)) = scene.ir_arena.values.get_mut(value_id as usize) {
            local.type_id = type_id;
        }
    }
}

pub(in crate::inference) fn resolve_array_refs(scene: &mut Scene) {
    let mut local_by_name: std::collections::HashMap<String, ValueId> = std::collections::HashMap::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::Local(local) = value else {
            continue;
        };
        // Later locals overwrite, matching HashMap::collect. Repeated names do not allocate.
        if let Some(slot) = local_by_name.get_mut(crate::base::ir::local_str(&scene.ir_arena.strings, local)) {
            *slot = ValueId::from(index as u32);
        } else {
            local_by_name.insert(crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string(), ValueId::from(index as u32));
        }
    }
    let candidates: Vec<(usize, ValueId, u32, String)> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::InstanceFieldRef { base, field } if field.is_dynamic() => {
                let base_type = match scene.ir_arena.value(*base) {
                    ValueData::Local(local) => local.type_id,
                    _ => return None,
                };
                // Dynamic indexing on an array union (Array<T> | undefined, e.g. Map.get's
                // return) is an array access; TS narrows the union before field inference.
                let is_array = match scene.registry.type_canonicalizer.get_ref(base_type) {
                    Some(TypeData::Array { .. }) => true,
                    Some(TypeData::Union { type_ids, .. }) => type_ids.iter().any(|member| matches!(scene.registry.type_canonicalizer.get_ref(*member), Some(TypeData::Array { .. }))),
                    _ => false,
                };
                if !is_array {
                    return None;
                }
                Some((index, *base, base_type, field_name_for_ref(scene, field)))
            }
            _ => None,
        })
        .collect();
    for (index, base, _base_type, name) in candidates {
        let index_value = if let Some(value) = local_by_name.get(&name).copied() {
            value
        } else if name.parse::<f64>().is_ok() {
            let type_id = scene.registry.number_type_id();
            scene.ir_arena.add_constant(&name, type_id)
        } else {
            continue;
        };
        rewrite_value(scene, index, ValueData::ArrayRef { base, index: index_value });
    }
}

pub(in crate::inference) fn propagate_local_types(scene: &mut Scene) {
    for _ in 0..3 {
        let mut changed = false;
        let mut updates = Vec::new();
        for stmt in &scene.ir_arena.stmts {
            let StmtKind::Assign { left, right } = &stmt.kind else {
                continue;
            };
            let ValueData::Local(right_local) = scene.ir_arena.value(*right) else {
                continue;
            };
            let right_type = right_local.type_id;
            if is_unclear(right_type) {
                continue;
            }
            let ValueData::Local(left_local) = scene.ir_arena.value(*left) else {
                continue;
            };
            if is_unclear(left_local.type_id) {
                updates.push((*left, right_type));
            }
        }
        for (left, type_id) in updates {
            if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
                local.type_id = type_id;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut known: HashMap<u32, u32> = HashMap::new();
    for value in &scene.ir_arena.values {
        let ValueData::Local(local) = value else {
            continue;
        };
        if is_unclear(local.type_id) || crate::base::ir::local_str(&scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
            continue;
        }
        // Later locals overwrite. name_id is the intern key, so the same text still shares one entry.
        known.insert(local.name_id, local.type_id);
    }
    // A local assigned from an expression (field/invoke/new/...) gets its type from later
    // resolution passes (resolve_instance_field_refs, bind handling, ...); do not pre-fill it
    // from an unrelated same-named local in another method. A plain alias of a local whose
    // type is not resolved yet (`const a = foo`) also waits for the source/function-reference
    // passes instead of taking a same-named local's type from another method.
    let expression_assigned: std::collections::HashSet<ValueId> = scene
        .ir_arena
        .stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Assign { left, right } => match scene.ir_arena.value(*right) {
                ValueData::Local(local) if is_unclear(local.type_id) => Some(*left),
                ValueData::Local(_) | ValueData::Constant(_) => None,
                _ => Some(*left),
            },
            _ => None,
        })
        .collect();
    let mut updates = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::Local(local) = value else {
            continue;
        };
        if !is_unclear(local.type_id)
            || crate::base::ir::local_str(&scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX)
            || expression_assigned.contains(&ValueId::from(index as u32))
        {
            continue;
        }
        if let Some(type_id) = known.get(&local.name_id) {
            updates.push((index as u32, *type_id));
        }
    }
    for (value_id, type_id) in updates {
        if let ValueData::Local(local) = &mut scene.ir_arena.values[value_id as usize] {
            local.type_id = type_id;
        }
    }
}

/// TS's anonymous-class `%instInit` `this` local keeps the enclosing class type (the
/// anonymous class is not registered yet when its ValueTransformer is created), while its
/// `this` ref takes the anonymous class type. Later inference passes normalize the local
/// to the ref type; restore the build-time enclosing type here.
pub(in crate::inference) fn restore_anonymous_init_this_types(scene: &mut Scene) {
    let overrides: Vec<(u32, u32)> = scene.registry.anon_init_this_types.iter().map(|(&method, &type_id)| (method, type_id)).collect();
    for (method_sig_id, this_type_id) in overrides {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_sig_id as usize).cloned() else {
            continue;
        };
        let Some(&local_id) = method.get_body().and_then(|body| body.get_locals().get(&scene.ir_arena.strings, "this")) else {
            continue;
        };
        match scene.ir_arena.value(local_id.into()) {
            ValueData::Local(local) if local.type_id != this_type_id => {}
            _ => continue,
        }
        if let ValueData::Local(local) = scene.ir_arena.value_mut(local_id.into()) {
            local.type_id = this_type_id;
        }
    }
}

pub(in crate::inference) fn resolve_accessor_assignments(scene: &mut Scene) {
    let mut updates: Vec<(u32, Option<ValueId>, ValueId, ValueId, InvokeExprData)> = Vec::new();
    for (stmt_index, stmt) in scene.ir_arena.stmts.iter().enumerate() {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let (base, invoke) = match scene.ir_arena.value(*left) {
            ValueData::InstanceInvokeExpr { base, invoke } => (Some(*base), invoke),
            ValueData::StaticInvokeExpr { invoke } => (None, invoke),
            _ => continue,
        };
        let name = invoke
            .method_name
            .as_deref()
            .map(str::to_string)
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()))
            .or_else(|| {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.method_name.to_string())
            })
            .unwrap_or_default();
        let Some(field_name) = name.strip_prefix(crate::base::names::synthetic::GETTER_PREFIX) else {
            continue;
        };
        let setter_name = format!("{}{}", crate::base::names::synthetic::SETTER_PREFIX, field_name);
        let declaring_class_sig_id = invoke.signature.as_ref().map(|signature| signature.declaring_class_sig_id).unwrap_or(-1);
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(declaring_class_sig_id.max(0) as usize).cloned() else {
            continue;
        };
        let Some(method) = class
            .get_method_with_name(&scene.registry, &setter_name)
            .or_else(|| class.get_static_method_with_name(&scene.registry, &setter_name))
        else {
            continue;
        };
        let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
            continue;
        };
        signature.declaring_class_sig_id = class.get_class_sig_id();
        signature.declaring_class_temp_sig_id = None;
        let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
        let mut invoke_expr = (**invoke).clone();
        invoke_expr.signature = Some(SharedMethodSignature::new(signature));
        invoke_expr.method_name = Some(SharedStr::from(setter_name.as_str()));
        invoke_expr.method_sig_id = method_sig_id;
        invoke_expr.temp_method_sig_id = temp_method_sig_id;
        updates.push((stmt_index as u32, base, *left, *right, invoke_expr));
    }
    for (stmt_index, base, left, right, mut invoke_expr) in updates {
        invoke_expr.args = scene.ir_arena.intern_invoke_args(&[right]);
        *scene.ir_arena.value_mut(left) = match base {
            Some(base) => ValueData::InstanceInvokeExpr { base, invoke: Box::new(invoke_expr) },
            None => ValueData::StaticInvokeExpr { invoke: Box::new(invoke_expr) },
        };
        scene.ir_arena.stmts[stmt_index as usize].kind = StmtKind::Invoke { invoke_expr: left };
    }
}

pub(in crate::inference) fn union_is_class_null_undefined(reg: &Registry, type_id: u32) -> bool {
    let Some(TypeData::Union { type_ids, .. }) = reg.type_canonicalizer.get(type_id) else {
        return false;
    };
    let mut classes = 0;
    for member in type_ids {
        match reg.type_canonicalizer.get(member) {
            Some(TypeData::Null) | Some(TypeData::Undefined) => continue,
            Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => {
                classes += 1;
                if classes > 1 {
                    return false;
                }
            }
            _ => return false,
        }
    }
    classes == 1
}

pub(in crate::inference) fn resolve_unclear_locals(scene: &mut Scene) {
    let mut updates: Vec<(u32, u32)> = Vec::new();
    let mut candidates = scratch_unclear_locals();
    candidates.clear();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        if let crate::base::ir::ValueData::Local(local) = value {
            if is_unclear(local.type_id) {
                candidates.push((index as u32, local.type_id));
            }
        }
    }
    // A local whose declared type is an alias reference and whose defining statement is an
    // instance invoke needs the receiver generic arguments substituted before resolution:
    // `%19: IteratorResult<T, TReturn> = %18.next()` with `%18: IterableIterator<T>` becomes
    // `IteratorResult<T, any>`. `resolve_invoke` cannot do this when the receiver was still
    // an unresolved temp class when it ran, so redo the specialization here.
    let mut candidates = candidates;
    for (index, type_id) in candidates.iter_mut() {
        let Some(crate::base::ir::ValueData::Local(local)) = scene.ir_arena.values.get(*index as usize) else {
            continue;
        };
        let Some(stmt_id) = local.get_declaring_stmt() else {
            continue;
        };
        let right = match &scene.ir_arena.stmt(stmt_id).kind {
            crate::base::ir::StmtKind::Assign { right, .. } => *right,
            _ => continue,
        };
        let (base, sig_id) = match scene.ir_arena.value(right) {
            crate::base::ir::ValueData::InstanceInvokeExpr { base, invoke } => (*base, invoke.method_sig_id),
            _ => continue,
        };
        let base_type = match scene.ir_arena.value(base) {
            crate::base::ir::ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if sig_id < 0 || base_type == 0 {
            continue;
        }
        // The receiver may still be a temp class (`IterableIterator<T>` before the
        // `[Symbol.iterator]()` invoke result propagates); its real generic arguments are
        // still enough for `specialize_return_type`.
        let base_has_generics = matches!(
            scene.registry.type_canonicalizer.get_ref(base_type),
            Some(TypeData::Class { real_generic_type_ids: Some(_), .. }) | Some(TypeData::UnclearReference { real_generic_type_ids: Some(_), .. }) | Some(TypeData::Array { .. })
        );
        if !base_has_generics {
            continue;
        }
        let is_alias = matches!(scene.registry.type_canonicalizer.get_ref(*type_id), Some(TypeData::UnclearReference { name, .. }) if scene.type_alias_id(name).is_some());
        if !is_alias {
            continue;
        }
        *type_id = specialize_return_type(scene, base_type, sig_id, *type_id);
    }
    for &(index, type_id) in candidates.iter() {
        if !is_unclear(type_id) {
            // Specialization produced a fully resolved alias; the unclear resolver is a
            // no-op for it.
            if matches!(scene.ir_arena.values.get(index as usize), Some(crate::base::ir::ValueData::Local(l)) if l.type_id != type_id) {
                updates.push((index, type_id));
            }
            continue;
        }
        if let Some(resolved) = resolve_unclear_type_at(scene, type_id, 0, None) {
            if !is_unclear(resolved) && resolved != type_id {
                updates.push((index, resolved));
            }
        }
    }
    for (value_id, type_id) in updates {
        if let crate::base::ir::ValueData::Local(local) = scene.ir_arena.value_mut(value_id.into()) {
            local.type_id = type_id;
        }
    }
}
