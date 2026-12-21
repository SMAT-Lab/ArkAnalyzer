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

use crate::base::ir::InvokeExprData;
use crate::inference::scratch::ASSIGN_NANOS;
use crate::inference::scratch::RESOLVED_NEWARRAY_BASES;
use crate::inference::scratch::STMT_NANOS;
use crate::inference::scratch::VALUE_CLONE_NANOS;
use crate::inference::scratch::VALUE_KIND_NANOS;
use crate::inference::scratch::VALUE_STACK;
use crate::model::ark_class::ArkClass;
pub(super) mod method;
pub(super) mod propagate;

use super::add_ibranch_nanos;
use super::add_nanos;
use super::calls::InvokeConversion;
use super::calls::classify_invoke_conversion;
use super::calls::lookup::element_type;
use super::calls::lookup::field_name_for_ref;
use super::calls::lookup::find_scoped_invoke_method;
use super::calls::lookup::invoke_name;
use super::calls::lookup::invoke_return_type;
use super::calls::lookup::set_field_type;
use super::calls::lookup::set_field_type_by_id;
use super::calls::lookup::set_method_return_type;
use super::calls::overload::template_to_string_stub_retired;
use super::calls::resolve_invoke;
use super::detail_timer;
use super::imports::default_import_type;
use super::imports::dynamic_import_promise_type;
use super::imports::namespace_import_type;
use super::lookup::find_class_by_name;
use super::lookup::find_class_in_inference_scope;
use super::lookup::namespace_default_class_in_inference_scope;
use super::lookup::resolve_class;
use super::lookup::resolved_constructor_signature;
use super::members::enum_field_value_type;
use super::members::enum_value_underlying_type;
use super::members::field_type;
use super::members::namespace_export_method;
use super::members::resolve_instance_field;
use super::passes::calls::function_method_sig_id;
use super::passes::static_invokes::retire_new_expr_temp_class;
use super::rewrite_value;
use super::timer;
use super::types::alias::class_file_of;
use super::types::resolve::find_namespace_by_name;
use super::types::resolve::resolve_keyof_operands_in_file;
use super::types::resolve::resolve_unclear_type;
use super::types::resolve::resolve_unclear_type_at;
use super::types::resolve::resolve_unclear_type_in_file;
use super::value_kind_index;
use crate::base::ir::FieldRefData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::scene::Scene;
use method::InferMethod;
use std::collections::HashSet;

pub(in crate::inference) fn infer_stmt(scene: &mut Scene, method: Option<&InferMethod>, stmt_id: u32, visited: &mut HashSet<ValueId>) {
    enum Shape {
        Assign(u32, u32),
        Invoke(u32),
        Condition(u32),
        Return(u32),
        Throw(u32),
        None,
    }

    let shape = match &scene.ir_arena.stmts[stmt_id as usize].kind {
        StmtKind::Assign { left, right } => Shape::Assign((*left).into(), (*right).into()),
        StmtKind::Invoke { invoke_expr } => Shape::Invoke((*invoke_expr).into()),
        StmtKind::If { condition_expr } => Shape::Condition((*condition_expr).into()),
        StmtKind::Return { op } => Shape::Return((*op).into()),
        StmtKind::Throw { op } => Shape::Throw((*op).into()),
        StmtKind::ReturnVoid | StmtKind::Dummy { .. } | StmtKind::AliasTypeDefine(_) => Shape::None,
    };

    let shape_index = match &shape {
        Shape::Assign(..) => 1,
        Shape::Invoke(..) => 2,
        Shape::Condition(..) => 3,
        Shape::Return(..) => 4,
        Shape::Throw(..) => 5,
        Shape::None => 0,
    };
    let started = timer(scene);
    let detail_started = detail_timer(scene);
    match shape {
        Shape::Assign(left, right) => {
            let right_started = detail_timer(scene);
            let right_type = infer_value(scene, right, visited);
            ASSIGN_NANOS.with(|cells| add_nanos(cells, 0, right_started));
            let assign_started = detail_timer(scene);
            assign_type(scene, left, right_type, visited);
            ASSIGN_NANOS.with(|cells| add_nanos(cells, 1, assign_started));
            let left_started = detail_timer(scene);
            let _ = infer_value(scene, left, visited);
            ASSIGN_NANOS.with(|cells| add_nanos(cells, 2, left_started));
            let field_started = detail_timer(scene);
            let instance_field = match &scene.ir_arena.values[left as usize] {
                ValueData::InstanceFieldRef { base, field } => Some((*base, field.clone(), field.is_dynamic())),
                _ => None,
            };
            if let Some((base, field, dynamic)) = instance_field {
                assign_instance_field_type(scene, left, right_type, base, field, dynamic, visited);
            }
            ASSIGN_NANOS.with(|cells| add_nanos(cells, 3, field_started));
        }
        Shape::Invoke(invoke_expr) => {
            infer_value(scene, invoke_expr, visited);
        }
        Shape::Condition(condition_expr) => {
            infer_value(scene, condition_expr, visited);
        }
        Shape::Return(op) => {
            let type_id = infer_value(scene, op, visited);
            if let Some(method) = method {
                set_method_return_type(scene, method, type_id);
            }
        }
        Shape::Throw(op) => {
            infer_value(scene, op, visited);
        }
        Shape::None => {}
    }
    if let Some(started) = started {
        let elapsed = started.elapsed().as_millis() as u64;
        match &scene.ir_arena.stmts[stmt_id as usize].kind {
            StmtKind::Assign { .. } => scene.statistics.count("infer.assign_ms", elapsed),
            StmtKind::Invoke { .. } => scene.statistics.count("infer.invoke_ms", elapsed),
            StmtKind::If { .. } => scene.statistics.count("infer.if_ms", elapsed),
            StmtKind::Return { .. } => scene.statistics.count("infer.return_ms", elapsed),
            _ => scene.statistics.count("infer.other_ms", elapsed),
        }
    }
    if let Some(detail_started) = detail_started {
        STMT_NANOS.with(|cells| {
            let nanos = detail_started.elapsed().as_nanos() as u64;
            cells[0].set(cells[0].get() + nanos);
            cells[shape_index].set(cells[shape_index].get() + nanos);
        });
    }
}

fn assign_type(scene: &mut Scene, left: u32, right_type: u32, visited: &mut HashSet<ValueId>) {
    let right_type = upgrade_retired_type(scene, right_type);
    if is_unclear(right_type) {
        return;
    }
    let enum_value = matches!(scene.registry.type_canonicalizer.get(right_type), Some(TypeData::EnumValue { .. }));
    let local_is_enum_value = matches!(
        scene.registry.type_canonicalizer.get_ref(match scene.ir_arena.value(left.into()) {
            ValueData::Local(local) => local.type_id,
            _ => 0,
        }),
        Some(TypeData::EnumValue { .. })
    );
    if let ValueData::Local(local) = scene.ir_arena.value_mut(left.into()) {
        if is_unclear(local.type_id) || (enum_value && !local_is_enum_value) {
            local.type_id = right_type;
        }
    }
    let _ = visited;
}

fn assign_instance_field_type(scene: &mut Scene, left: u32, right_type: u32, base: ValueId, field: FieldRefData, dynamic: bool, visited: &mut HashSet<ValueId>) {
    if is_unclear(right_type) {
        return;
    }
    let base_type = infer_value(scene, base.into(), visited);
    let Some((field_sig_id, _, temp_field_sig_id)) = resolve_instance_field(scene, base_type, &field, dynamic) else {
        set_field_type(scene, &field, right_type);
        return;
    };
    let temp_field_sig_id = temp_field_sig_id.map(crate::base::ids::TempFieldSigId::from);
    if let ValueData::InstanceFieldRef { field: value_field, .. } = &mut scene.ir_arena.values[left as usize] {
        value_field.set_field_sig_id(field_sig_id);
        value_field.set_temp_sig(temp_field_sig_id);
    }
    set_field_type_by_id(scene, field_sig_id, right_type);
}

/// TS's `upgradeRetiredType`: a retired temp class row reads as its formal class, and containers
/// holding such rows are rebuilt with the formal members. TS applies this before comparing or
/// assigning a right-hand type, so holders never keep the retired temp row in their own type.
fn upgrade_retired_type(scene: &mut Scene, type_id: u32) -> u32 {
    if !is_unclear(type_id) {
        return type_id;
    }
    match scene.registry.type_canonicalizer.get(type_id) {
        Some(TypeData::Class {
            temp_sig_id: Some(temp_id),
            real_generic_type_ids,
            ..
        }) => {
            let formal_id = scene.registry.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
            if formal_id > 0 {
                if let Some(signature) = scene.registry.class_sig_canonicalizer.get(formal_id as usize) {
                    return scene.registry.class_type_id(&signature, real_generic_type_ids);
                }
            }
            type_id
        }
        Some(TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        }) => {
            let new_base = upgrade_retired_type(scene, base_type_id);
            if new_base != base_type_id {
                scene.registry.array_type_id(new_base, dimension, readonly_flag)
            } else {
                type_id
            }
        }
        Some(TypeData::Union { type_ids, curr_type_id }) => {
            let new_ids: Vec<u32> = type_ids.iter().map(|&id| upgrade_retired_type(scene, id)).collect();
            if new_ids != type_ids { scene.registry.union_type_id(&new_ids, curr_type_id) } else { type_id }
        }
        Some(TypeData::Intersection { type_ids }) => {
            let new_ids: Vec<u32> = type_ids.iter().map(|&id| upgrade_retired_type(scene, id)).collect();
            if new_ids != type_ids { scene.registry.intersection_type_id(&new_ids) } else { type_id }
        }
        Some(TypeData::Tuple { type_ids, readonly_flag }) => {
            let new_ids: Vec<u32> = type_ids.iter().map(|&id| upgrade_retired_type(scene, id)).collect();
            if new_ids != type_ids { scene.registry.tuple_type_id(&new_ids, readonly_flag) } else { type_id }
        }
        _ => type_id,
    }
}

pub(in crate::inference) fn infer_value(scene: &mut Scene, id: u32, visited: &mut HashSet<ValueId>) -> u32 {
    if !crate::dfx::statistics::StageStatistics::detailed_timing_enabled() || !scene.statistics.is_enabled() {
        return infer_value_timed(scene, id, visited);
    }
    let started = std::time::Instant::now();
    let kind = value_kind_index(scene.ir_arena.value(id.into()));
    VALUE_STACK.with(|stack| stack.borrow_mut().push((kind, 0)));
    let result = infer_value_timed(scene, id, visited);
    let elapsed = started.elapsed().as_nanos() as u64;
    VALUE_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        if let Some((kind, children)) = stack.pop() {
            let exclusive = elapsed.saturating_sub(children);
            VALUE_KIND_NANOS.with(|cells| cells[kind].set(cells[kind].get() + exclusive));
            if let Some(parent) = stack.last_mut() {
                parent.1 = parent.1.saturating_add(elapsed);
            }
        }
    });
    result
}

fn infer_value_timed(scene: &mut Scene, id: u32, visited: &mut HashSet<ValueId>) -> u32 {
    if !visited.insert(id.into()) {
        return 0;
    }
    match &scene.ir_arena.values[id as usize] {
        ValueData::Local(local) => {
            return infer_local_type(scene, id, local.type_id, local.name_id);
        }
        ValueData::Constant(constant) => return constant.get_type_id(),
        ValueData::ThisRef { type_id } => return *type_id,
        ValueData::CaughtExceptionRef { type_id } => return *type_id,
        ValueData::ClosureFieldRef { type_id, .. } => return *type_id,
        ValueData::ParameterRef { param_type_id, .. } => {
            let type_id = *param_type_id;
            if !is_unclear(type_id) {
                return type_id;
            }
            let scope_file = class_file_of(scene, scene.current_inference_class);
            let resolved = match scope_file {
                Some(file_id) => resolve_unclear_type_in_file(scene, type_id, file_id),
                None => resolve_unclear_type(scene, type_id),
            };
            let Some(resolved) = resolved else {
                return type_id;
            };
            if let ValueData::ParameterRef { param_type_id: value, .. } = &mut scene.ir_arena.values[id as usize] {
                *value = resolved;
            }
            return resolved;
        }
        _ => {}
    }
    let clone_started = detail_timer(scene);
    let value = scene.ir_arena.value(id.into()).clone();
    if let Some(clone_started) = clone_started {
        VALUE_CLONE_NANOS.with(|nanos| nanos.set(nanos.get() + clone_started.elapsed().as_nanos() as u64));
    }
    match value {
        ValueData::Local(_) | ValueData::Constant(_) | ValueData::ThisRef { .. } | ValueData::ParameterRef { .. } | ValueData::CaughtExceptionRef { .. } | ValueData::ClosureFieldRef { .. } => 0,
        ValueData::ArrayRef { base, .. } => infer_array_ref_value(scene, base, visited),
        ValueData::InstanceFieldRef { base, field } => {
            let dynamic = field.is_dynamic();
            infer_instance_field_ref_value(scene, id, base, field, dynamic, visited)
        }
        ValueData::StaticFieldRef { field } => infer_static_field_ref_value(scene, field),
        ValueData::InstanceInvokeExpr { base, invoke } => infer_instance_invoke_expr_value(scene, id, base, invoke, visited),
        ValueData::PtrInvokeExpr { ptr, invoke } => infer_ptr_invoke_expr_value(scene, id, ptr, invoke, visited),
        ValueData::StaticInvokeExpr { invoke } => infer_static_invoke_expr_value(scene, id, invoke),
        ValueData::NewExpr { class_type_id } => infer_new_expr_value(scene, id, class_type_id),
        ValueData::NewArrayExpr { base_type_id, .. } => infer_new_array_expr_value(scene, id, base_type_id),
        ValueData::ConditionExpr { binop } => infer_condition_expr_value(scene, *binop, visited),
        ValueData::NormalBinopExpr { binop } => infer_normal_binop_expr_value(scene, *binop, visited),
        ValueData::CastExpr { type_id, .. } => type_id,
        ValueData::InstanceOfExpr { .. } => scene.registry.boolean_type_id(),
        ValueData::TypeOfExpr { .. } => scene.registry.string_type_id(),
        ValueData::UnopExpr { op, type_id, .. } => infer_unop_expr_value(scene, op, type_id, visited),
        ValueData::PhiExpr(phi) => phi.args.first().map(|&arg| infer_value(scene, arg.into(), visited)).unwrap_or(0),
        ValueData::YieldExpr { yield_value } => infer_value(scene, yield_value.into(), visited),
        // TS `ArkDeleteExpr.getType()` is BooleanType.
        ValueData::DeleteExpr { .. } => scene.registry.boolean_type_id(),
        ValueData::AwaitExpr { .. } => 0,
        ValueData::GlobalRef { .. } => 0,
    }
}

fn infer_array_ref_value(scene: &mut Scene, base: ValueId, visited: &mut HashSet<ValueId>) -> u32 {
    let base_type = infer_value(scene, base.into(), visited);
    element_type(scene, base_type)
}

fn infer_instance_field_ref_value(scene: &mut Scene, id: u32, base: ValueId, field: FieldRefData, dynamic: bool, visited: &mut HashSet<ValueId>) -> u32 {
    if let Some(type_id) = namespace_static_field_ref(scene, id, base, &field) {
        return type_id;
    }
    let base_type = infer_value(scene, base.into(), visited);
    let base_type = enum_value_underlying_type(scene, base_type).unwrap_or(base_type);
    let field_name = field_name_for_ref(scene, &field);
    let class_resolution = resolve_class(scene, base_type);
    if let Some(type_id) = dynamic_enum_field_ref(scene, &field, &field_name, &class_resolution, dynamic) {
        return type_id;
    }
    if let Some(type_id) = dynamic_array_field_ref(scene, id, base, base_type, &field_name, dynamic) {
        return type_id;
    }
    if let Some(type_id) = static_field_ref_type(scene, id, &class_resolution, &field_name) {
        return type_id;
    }
    if let Some((field_sig_id, type_id, temp_field_sig_id)) = resolve_instance_field(scene, base_type, &field, dynamic) {
        let temp_field_sig_id = temp_field_sig_id.map(crate::base::ids::TempFieldSigId::from);
        if let ValueData::InstanceFieldRef { field: value_field, .. } = scene.ir_arena.value_mut(id.into()) {
            value_field.set_field_sig_id(field_sig_id);
            value_field.set_temp_sig(temp_field_sig_id);
        }
        if let Some(type_id) = static_field_ref_type(scene, id, &class_resolution, &field_name) {
            return type_id;
        }
        if let Some((class, _)) = &class_resolution {
            if let Some(resolved_field) = class.get_field_with_name(&mut scene.registry, &field_name)
                && resolved_field.is_static()
            {
                let mut static_field = field.clone();
                static_field.set_field_sig_id(field_sig_id);
                rewrite_value(scene, id as usize, ValueData::StaticFieldRef { field: static_field });
            }
            if let Some(type_id) = static_method_field_ref_type(scene, id, class, &field_name) {
                return type_id;
            }
        }
        type_id
    } else {
        if let Some((class, _)) = &class_resolution {
            if let Some(type_id) = static_method_field_ref_type(scene, id, class, &field_name) {
                return type_id;
            }
        }
        field_type(&scene.registry, &field)
    }
}

fn namespace_static_field_ref(scene: &mut Scene, id: u32, base: ValueId, field: &FieldRefData) -> Option<u32> {
    let ValueData::Local(local) = scene.ir_arena.value(base) else {
        return None;
    };
    let member_name = field_name_for_ref(scene, field);
    let local_name = crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string();
    let namespace = find_namespace_by_name(scene, &local_name)?;
    let member = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == member_name)?;
    let signature = scene.registry.class_sig_canonicalizer.get(member.get_class_sig_id() as usize)?;
    let type_id = scene.registry.class_type_id(&signature, None);
    let field_signature = crate::model::ark_signature::FieldSignature::new_namespace(&member_name, namespace.get_namespace_sig_id(), type_id, true);
    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&field_signature);
    rewrite_value(
        scene,
        id as usize,
        ValueData::StaticFieldRef {
            field: FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), Some(crate::base::ids::TypeId::from(type_id))),
        },
    );
    Some(type_id)
}

fn infer_local_type(scene: &mut Scene, id: u32, type_id: u32, name_id: u32) -> u32 {
    // A generic parameter's local (`t: T`) must stay Generic T; guessing a class by
    // the local's name would bind it to an unrelated class named `t` / `T`.
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Generic { .. })) {
        return type_id;
    }
    if !is_unclear(type_id) {
        return type_id;
    }
    let name = scene.ir_arena.strings.get_shared(name_id);
    let name = name.as_str();
    if let Some(resolved) = resolve_local_by_class(scene, id, type_id, name) {
        return resolved;
    }
    if let Some(resolved) = resolve_local_by_namespace(scene, id, type_id, name) {
        return resolved;
    }
    if let Some(resolved) = resolve_local_by_file_scope(scene, id, type_id, name) {
        return resolved;
    }
    type_id
}

fn resolve_local_by_class(scene: &mut Scene, id: u32, type_id: u32, name: &str) -> Option<u32> {
    let class = find_class_in_inference_scope(scene, name).or_else(|| find_class_by_name(scene, name))?;
    let resolved = match scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
        Some(signature) => scene.registry.class_type_id(&signature, None),
        None => type_id,
    };
    set_local_type(scene, id, resolved);
    Some(resolved)
}

fn resolve_local_by_namespace(scene: &mut Scene, id: u32, type_id: u32, name: &str) -> Option<u32> {
    let namespace_class_id = namespace_default_class_in_inference_scope(scene, name)?;
    let resolved = match scene.registry.class_sig_canonicalizer.get(namespace_class_id as usize) {
        Some(signature) => scene.registry.class_type_id(&signature, None),
        None => type_id,
    };
    set_local_type(scene, id, resolved);
    Some(resolved)
}

fn resolve_local_by_file_scope(scene: &mut Scene, id: u32, type_id: u32, name: &str) -> Option<u32> {
    // A free local naming a file-level variable (e.g. a file variable accessed
    // from a namespace function) takes the variable's declared type; a local
    // naming a default import takes the exporting file's default variable type.
    let file_id = class_file_of(scene, scene.current_inference_class)?;
    let mut scope_type = scene
        .registry
        .file_scope_types
        .get(&file_id)
        .and_then(|types| types.get(name).copied())
        .or_else(|| default_import_type(scene, file_id, name));
    if scope_type.is_none() {
        scope_type = namespace_import_type(scene, file_id, name);
    }
    let Some(scope_type) = scope_type else {
        return Some(type_id);
    };
    if is_unclear(scope_type) {
        return Some(type_id);
    }
    set_local_type(scene, id, scope_type);
    Some(scope_type)
}

fn set_local_type(scene: &mut Scene, id: u32, type_id: u32) {
    if let ValueData::Local(value) = &mut scene.ir_arena.values[id as usize] {
        value.type_id = type_id;
    }
}

fn dynamic_enum_field_ref(scene: &mut Scene, field: &FieldRefData, field_name: &str, class_resolution: &Option<(ArkClass, u32)>, dynamic: bool) -> Option<u32> {
    if !dynamic {
        return None;
    }
    let (class, _) = class_resolution.as_ref()?;
    if class.get_category() != crate::model::ark_class::class_category::ENUM {
        return None;
    }
    let member = class
        .get_fields(&scene.registry)
        .into_iter()
        .find(|candidate| candidate.get_name(&scene.registry).eq_ignore_ascii_case(field_name))?;
    let enum_type = scene.registry.enum_value_type_id(member.get_field_sig_id(), None);
    if field.get_field_sig_id() >= 0 {
        if let Some(sig) = scene.registry.field_sig_canonicalizer.get_mut(field.get_field_sig_id() as usize) {
            sig.type_id = enum_type;
        }
    } else if let Some(temp_id) = field.temp_sig() {
        if let Some(sig) = scene.registry.temp_field_sig_canonicalizer.get_mut(temp_id.get() as usize) {
            sig.type_id = enum_type;
        }
    }
    Some(enum_type)
}

fn dynamic_array_field_ref(scene: &mut Scene, id: u32, base: ValueId, base_type: u32, field_name: &str, dynamic: bool) -> Option<u32> {
    if !dynamic {
        return None;
    }
    let base_type_id = match scene.registry.type_canonicalizer.get_ref(base_type) {
        Some(TypeData::Array { base_type_id, .. }) => Some(*base_type_id),
        _ => None,
    }?;
    let index = match scene.local_name_index.get(field_name) {
        Some(index) => Some(*index),
        None if scene.local_name_index.is_empty() => scene
            .ir_arena
            .values
            .iter()
            .position(|value| matches!(value, ValueData::Local(local) if crate::base::ir::local_str(&scene.ir_arena.strings, local) == field_name))
            .map(|index| index as u32),
        None => None,
    };
    let index = index?;
    rewrite_value(scene, id as usize, ValueData::ArrayRef { base, index: index.into() });
    Some(base_type_id)
}

fn static_field_ref_type(scene: &mut Scene, id: u32, class_resolution: &Option<(ArkClass, u32)>, field_name: &str) -> Option<u32> {
    let (class, _) = class_resolution.as_ref()?;
    let resolved_field = class.get_static_field_with_name(&mut scene.registry, field_name)?;
    let field_sig_id = resolved_field.get_field_sig_id();
    let field_type_id = if class.get_category() == crate::model::ark_class::class_category::ENUM {
        scene.registry.enum_value_type_id(field_sig_id, None)
    } else {
        resolved_field.get_type_id(&scene.registry)
    };
    rewrite_value(
        scene,
        id as usize,
        ValueData::StaticFieldRef {
            field: FieldRefData::new(field_sig_id, None, Some(crate::base::ids::TypeId::from(field_type_id))),
        },
    );
    Some(field_type_id)
}

fn static_method_field_ref_type(scene: &mut Scene, id: u32, class: &ArkClass, field_name: &str) -> Option<u32> {
    let method = class.get_static_method_with_name(&scene.registry, field_name)?;
    let method_signature = method.get_signature(&scene.registry).cloned()?;
    let function_type = scene.registry.function_type_id(&method_signature, None);
    let field_signature = crate::model::ark_signature::FieldSignature::new_class(field_name, class.get_class_sig_id(), function_type, true, None);
    let mut model = crate::model::ark_field::ArkField::new(class.get_class_sig_id());
    model.set_signature(&mut scene.registry, &field_signature);
    let method_ref_id = model.get_field_sig_id();
    rewrite_value(
        scene,
        id as usize,
        ValueData::StaticFieldRef {
            field: FieldRefData::new(method_ref_id, None, Some(crate::base::ids::TypeId::from(function_type))),
        },
    );
    Some(function_type)
}

fn infer_static_field_ref_value(scene: &mut Scene, field: FieldRefData) -> u32 {
    let field = field.clone();
    enum_field_value_type(scene, &field).unwrap_or_else(|| field_type(&scene.registry, &field))
}

fn infer_instance_invoke_expr_value(scene: &mut Scene, id: u32, base: ValueId, invoke: Box<InvokeExprData>, visited: &mut HashSet<ValueId>) -> u32 {
    let base_type = infer_value(scene, base.into(), visited);
    let base_type = enum_value_underlying_type(scene, base_type).unwrap_or(base_type);
    if let Some(return_type) = namespace_annotation_invoke(scene, id, base_type, &invoke) {
        return return_type;
    }
    let ctor_started = detail_timer(scene);
    let is_constructor = invoke
        .signature
        .as_ref()
        .map(|signature| signature.method_sub_signature.method_name == "constructor")
        .or_else(|| {
            scene
                .registry
                .method_sig_canonicalizer
                .get_ref(invoke.method_sig_id.max(0) as usize)
                .map(|signature| signature.method_sub_signature.method_name == "constructor")
        })
        .unwrap_or(false);
    add_ibranch_nanos(0, ctor_started);
    if is_constructor && !is_unclear(base_type) {
        return resolve_constructor_instance_invoke(scene, id, base_type, &invoke, is_constructor);
    }
    if invoke.method_name.is_none()
        && scene.ir_arena.invoke_args_of(&invoke).is_empty()
        && invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name == "toString").unwrap_or(false)
        && (template_to_string_stub_retired(scene, &invoke)
            || matches!(
                scene.registry.type_canonicalizer.get_ref(base_type),
                Some(TypeData::Any) | Some(TypeData::Unknown) | Some(TypeData::Generic { .. }) | None
            ))
    {
        return invoke_return_type(&scene.registry, &invoke);
    }
    if matches!(scene.ir_arena.value(base), ValueData::Local(local) if crate::base::ir::local_str(&scene.ir_arena.strings, local) == "console") && is_unclear(base_type) {
        // `console` is an unresolved global object in the SDK model; TS leaves
        // console.log unresolved instead of scoping it to a same-named local function.
        return invoke_return_type(&scene.registry, &invoke);
    }
    let resolve_started = detail_timer(scene);
    let resolved = resolve_invoke(scene, Some(base_type), &invoke);
    add_ibranch_nanos(1, resolve_started);
    if let Some((method_sig_id, return_type)) = resolved {
        return apply_resolved_instance_invoke(
            scene,
            ResolvedInstanceInvoke {
                id,
                base,
                base_type,
                invoke,
                method_sig_id,
                return_type,
                is_constructor,
            },
        );
    }
    let tail_started = detail_timer(scene);
    let result = invoke_return_type(&scene.registry, &invoke);
    add_ibranch_nanos(4, tail_started);
    result
}

fn namespace_annotation_invoke(scene: &mut Scene, id: u32, base_type: u32, invoke: &InvokeExprData) -> Option<u32> {
    if let Some(TypeData::AnnotationNamespace { namespace_sig_id }) = scene.registry.type_canonicalizer.get_ref(base_type).cloned() {
        let method_name = invoke
            .method_name
            .as_deref()
            .map(str::to_string)
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()))
            .unwrap_or_default();
        if !method_name.is_empty() {
            if let Some(mut signature) = namespace_export_method(scene, namespace_sig_id, &method_name) {
                signature.declaring_class_temp_sig_id = None;
                let return_type = signature.method_sub_signature.return_type_id;
                let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
                let mut converted = invoke.clone();
                converted.signature = Some(SharedMethodSignature::new(signature));
                converted.method_name = Some(scene.ir_arena.intern_shared(&method_name));
                converted.method_sig_id = method_sig_id;
                converted.temp_method_sig_id = temp_method_sig_id;
                rewrite_value(scene, id as usize, ValueData::StaticInvokeExpr { invoke: Box::new(converted) });
                return Some(return_type);
            }
        }
    }
    None
}

fn resolve_constructor_instance_invoke(scene: &mut Scene, id: u32, base_type: u32, invoke: &InvokeExprData, is_constructor: bool) -> u32 {
    let resolve_started = detail_timer(scene);
    let resolved = resolve_invoke(scene, Some(base_type), invoke);
    add_ibranch_nanos(1, resolve_started);
    if let Some((method_sig_id, _)) = resolved {
        let qualified_stub = resolved_constructor_signature(scene, id, method_sig_id, is_constructor);
        if let ValueData::InstanceInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id.into()) {
            value_invoke.method_sig_id = method_sig_id;
            value_invoke.temp_method_sig_id = None;
            if let Some(signature) = qualified_stub {
                value_invoke.signature = Some(SharedMethodSignature::new(signature));
            }
        }
    }
    base_type
}

struct ResolvedInstanceInvoke {
    id: u32,
    base: ValueId,
    base_type: u32,
    invoke: Box<InvokeExprData>,
    method_sig_id: i32,
    return_type: u32,
    is_constructor: bool,
}

fn apply_resolved_instance_invoke(scene: &mut Scene, resolved: ResolvedInstanceInvoke) -> u32 {
    let ResolvedInstanceInvoke {
        id,
        base,
        base_type,
        invoke,
        method_sig_id,
        return_type,
        is_constructor,
    } = resolved;
    let qualified_stub = resolved_constructor_signature(scene, id, method_sig_id, is_constructor);
    if let ValueData::InstanceInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id.into()) {
        value_invoke.method_sig_id = method_sig_id;
        value_invoke.temp_method_sig_id = None;
        if let Some(signature) = qualified_stub {
            value_invoke.signature = Some(SharedMethodSignature::new(signature));
        }
    }
    let name_started = detail_timer(scene);
    let name = scene
        .registry
        .method_sig_canonicalizer
        .get_ref(method_sig_id.max(0) as usize)
        .map(|signature| signature.method_sub_signature.method_name.to_string())
        .unwrap_or_else(|| invoke_name(scene, &invoke));
    let static_invoke = scene
        .registry
        .method_sig_canonicalizer
        .get_ref(method_sig_id.max(0) as usize)
        .map(|signature| signature.method_sub_signature.static_flag)
        .unwrap_or(false);
    // TS converts an instance invoke to static when the matched method is declared in
    // a default class (namespace/module function). Require the base's class to be that
    // same default class so a mis-resolved same-name method does not flip unrelated calls.
    let declaring_default_class = scene
        .registry
        .method_sig_canonicalizer
        .get_ref(method_sig_id.max(0) as usize)
        .map(|signature| signature.declaring_class_sig_id)
        .filter(|class_id| {
            scene
                .registry
                .class_sig_canonicalizer
                .get_ref((*class_id).max(0) as usize)
                .map(|class| class.class_name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME)
                .unwrap_or(false)
        })
        .unwrap_or(0);
    add_ibranch_nanos(2, name_started);
    let class_started = detail_timer(scene);
    match classify_invoke_conversion(scene, base_type, base.into(), &name, static_invoke, declaring_default_class) {
        InvokeConversion::None => {}
        InvokeConversion::Static => {
            let resolved_invoke = match scene.ir_arena.value(id.into()) {
                ValueData::InstanceInvokeExpr { invoke, .. } => invoke.clone(),
                _ => invoke.clone(),
            };
            rewrite_value(scene, id as usize, ValueData::StaticInvokeExpr { invoke: resolved_invoke });
        }
        InvokeConversion::Ptr {
            field_sig_id,
            field_type,
            method_sig_id,
            temp_sig_id,
        } => {
            let field_ref = scene.ir_arena.add_value(ValueData::InstanceFieldRef {
                base,
                field: FieldRefData::new(field_sig_id, None, Some(crate::base::ids::TypeId::from(field_type))),
            });
            let mut ptr_invoke = invoke.clone();
            ptr_invoke.method_sig_id = method_sig_id;
            ptr_invoke.temp_method_sig_id = temp_sig_id;
            rewrite_value(scene, id as usize, ValueData::PtrInvokeExpr { ptr: field_ref, invoke: ptr_invoke });
            add_ibranch_nanos(3, class_started);
            return invoke_return_type(&scene.registry, &invoke);
        }
    }
    add_ibranch_nanos(3, class_started);
    // TS resolves a function's bind() to the same function type as its receiver
    // (which is how f1_new = f1.bind(...) keeps its ptrinvoke target).
    if name == "bind" && matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. })) {
        base_type
    } else {
        return_type
    }
}

fn infer_ptr_invoke_expr_value(scene: &mut Scene, id: u32, ptr: ValueId, invoke: Box<InvokeExprData>, visited: &mut HashSet<ValueId>) -> u32 {
    let ptr_type = infer_value(scene, ptr.into(), visited);
    if let Some(method_sig_id) = function_method_sig_id(scene, ptr_type) {
        return infer_ptr_invoke_method_signature(scene, id, method_sig_id, &invoke);
    }
    infer_unresolved_ptr_invoke_expr_value(scene, id, &invoke)
}

fn infer_ptr_invoke_method_signature(scene: &mut Scene, id: u32, method_sig_id: i32, invoke: &InvokeExprData) -> u32 {
    let formal_type = scene
        .registry
        .method_sig_canonicalizer
        .get_ref(method_sig_id.max(0) as usize)
        .map(|signature| signature.method_sub_signature.return_type_id)
        .unwrap_or_else(|| invoke_return_type(&scene.registry, invoke));
    if let ValueData::PtrInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id.into()) {
        value_invoke.method_sig_id = method_sig_id;
        value_invoke.temp_method_sig_id = None;
    }
    formal_type
}

fn infer_unresolved_ptr_invoke_expr_value(scene: &mut Scene, id: u32, invoke: &InvokeExprData) -> u32 {
    let stub_name = ptr_invoke_stub_name(invoke);
    if stub_name.as_deref() == Some("import") {
        if let Some(type_id) = dynamic_import_ptr_invoke_type(scene, invoke) {
            return type_id;
        }
    }
    if let Some(name) = stub_name {
        if let Some(return_type) = resolve_stub_ptr_invoke(scene, id, invoke, &name) {
            return return_type;
        }
    }
    invoke_return_type(&scene.registry, invoke)
}

fn ptr_invoke_stub_name(invoke: &InvokeExprData) -> Option<String> {
    if invoke.method_sig_id >= 0 {
        return None;
    }
    invoke
        .method_name
        .as_deref()
        .map(str::to_string)
        .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()))
        .filter(|name| !name.is_empty())
}

fn dynamic_import_ptr_invoke_type(scene: &mut Scene, invoke: &InvokeExprData) -> Option<u32> {
    let specifier = scene.ir_arena.invoke_args_of(invoke).first().copied().and_then(|value| match scene.ir_arena.value(value) {
        ValueData::Constant(constant) => Some(constant.get_value(&scene.ir_arena.strings).to_string()),
        _ => None,
    })?;
    dynamic_import_promise_type(scene, specifier.trim_matches(|c| c == '\'' || c == '"'))
}

fn resolve_stub_ptr_invoke(scene: &mut Scene, id: u32, invoke: &InvokeExprData, name: &str) -> Option<u32> {
    let sig_id = find_scoped_invoke_method(scene, name)?;
    let signature = scene
        .registry
        .method_sig_canonicalizer
        .get_model(sig_id as usize)
        .and_then(|method| method.get_signature(&scene.registry).cloned());
    let return_type = signature
        .as_ref()
        .map(|signature| signature.method_sub_signature.return_type_id)
        .unwrap_or_else(|| invoke_return_type(&scene.registry, invoke));
    if let ValueData::PtrInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id.into()) {
        value_invoke.method_sig_id = sig_id;
        value_invoke.temp_method_sig_id = None;
        if let Some(signature) = signature {
            value_invoke.signature = Some(SharedMethodSignature::new(signature));
        }
    }
    Some(return_type)
}

fn infer_static_invoke_expr_value(scene: &mut Scene, id: u32, invoke: Box<InvokeExprData>) -> u32 {
    if let Some((method_sig_id, return_type)) = resolve_invoke(scene, None, &invoke) {
        match scene.ir_arena.value_mut(id.into()) {
            ValueData::StaticInvokeExpr { invoke: value_invoke } => value_invoke.method_sig_id = method_sig_id,
            ValueData::PtrInvokeExpr { invoke: value_invoke, .. } => value_invoke.method_sig_id = method_sig_id,
            _ => {}
        }
        return_type
    } else {
        invoke_return_type(&scene.registry, &invoke)
    }
}

fn infer_new_expr_value(scene: &mut Scene, id: u32, class_type_id: u32) -> u32 {
    let temp_sig_id = match scene.registry.type_canonicalizer.get(class_type_id) {
        Some(TypeData::Class {
            temp_sig_id: Some(temp_id),
            class_sig_id,
            ..
        }) if class_sig_id <= 0 => Some(temp_id),
        _ => None,
    };
    if let Some((_, formal_id)) = resolve_class(scene, class_type_id) {
        retire_new_expr_temp_class(scene, temp_sig_id, formal_id);
        if let ValueData::NewExpr { class_type_id: value_type_id } = scene.ir_arena.value_mut(id.into()) {
            *value_type_id = formal_id;
        }
        formal_id
    } else {
        class_type_id
    }
}

fn infer_new_array_expr_value(scene: &mut Scene, id: u32, base_type_id: u32) -> u32 {
    let mut base_type_id = base_type_id;
    // TS's ArkNewArrayExprInference evolves the literal's base once per value.
    if is_unclear(base_type_id) && RESOLVED_NEWARRAY_BASES.with(|set| set.borrow_mut().insert(id)) {
        let scope_file = class_file_of(scene, scene.current_inference_class);
        let resolved = scope_file
            .and_then(|file_id| resolve_keyof_operands_in_file(scene, base_type_id, 0, file_id))
            .or_else(|| match scope_file {
                Some(file_id) => resolve_unclear_type_at(scene, base_type_id, 0, Some(file_id)),
                None => resolve_unclear_type_at(scene, base_type_id, 0, None),
            });
        if let Some(resolved) = resolved {
            if let ValueData::NewArrayExpr { base_type_id: slot, .. } = scene.ir_arena.value_mut(id.into()) {
                *slot = resolved;
            }
            base_type_id = resolved;
        }
    }
    scene.registry.array_type_id(base_type_id, 1, None)
}

fn infer_condition_expr_value(scene: &mut Scene, binop: crate::base::ir::BinopExprData, visited: &mut HashSet<ValueId>) -> u32 {
    let _ = infer_value(scene, binop.op1.into(), visited);
    let _ = infer_value(scene, binop.op2.into(), visited);
    scene.registry.boolean_type_id()
}

fn infer_normal_binop_expr_value(scene: &mut Scene, binop: crate::base::ir::BinopExprData, visited: &mut HashSet<ValueId>) -> u32 {
    let left = infer_value(scene, binop.op1.into(), visited);
    let right = infer_value(scene, binop.op2.into(), visited);
    if left == right && !is_unclear(left) { left } else { binop.type_id }
}

fn infer_unop_expr_value(scene: &mut Scene, op: ValueId, type_id: u32, visited: &mut HashSet<ValueId>) -> u32 {
    let operand = infer_value(scene, op.into(), visited);
    if is_unclear(type_id) { operand } else { type_id }
}
