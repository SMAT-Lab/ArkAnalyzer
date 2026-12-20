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
use super::super::calls::lookup::invoke_name;
use super::super::calls::resolve_invoke;
use super::super::closures::is_anonymous_function_type;
use super::super::closures::is_project_anonymous_class_type;
use super::super::passes::values::union_is_class_null_undefined;
use super::method::is_unknown_type;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg;
use crate::inference::scratch::scratch_assign_right;
use crate::inference::scratch::scratch_field_inferred;
use crate::inference::scratch::scratch_invoke_assigns;
use crate::registry::SdkGlobal;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

/// TS dataflow `transferRight2Left`: when a local's declared type is a project anonymous
/// class (the type-literal class from `let x: { a?: number } = { a: 42 }`), the clear
/// initializer type (the object-literal class) replaces it.
pub(in crate::inference) fn propagate_anonymous_assignment_types(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(left) else {
            continue;
        };
        let left_type = local.type_id;
        if !is_project_anonymous_class_type(scene, left_type) {
            continue;
        }
        let source_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
        if is_unclear(source_type) || source_type == 0 || source_type == unknown {
            continue;
        }
        if matches!(scene.registry.type_canonicalizer.get_ref(source_type), Some(TypeData::Undefined | TypeData::Null)) {
            continue;
        }
        updates.push((left.into(), source_type));
    }
    for (left, source_type) in updates {
        let current = match &scene.ir_arena.values[left as usize] {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if !is_project_anonymous_class_type(scene, current) {
            continue;
        }
        if let ValueData::Local(local) = &mut scene.ir_arena.values[left as usize] {
            local.type_id = source_type;
        }
    }
}

pub(in crate::inference) fn propagate_assigned_types(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(left) else {
            continue;
        };
        if !is_unclear(local.type_id) && local.type_id != unknown && !is_anonymous_function_type(scene, local.type_id) {
            continue;
        }
        let source_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
        if !is_unclear(source_type) && source_type != 0 && source_type != unknown {
            updates.push((left.into(), source_type));
        }
    }
    for (left, source_type) in updates {
        let replace = match scene.ir_arena.value(left.into()) {
            ValueData::Local(local) => is_unclear(local.type_id) || local.type_id == unknown || is_anonymous_function_type(scene, local.type_id),
            _ => false,
        };
        if replace {
            if let ValueData::Local(local) = &mut scene.ir_arena.values[left as usize] {
                local.type_id = source_type;
            }
        }
    }
}

/// A for-of loop lowers to `value = iter.next().value; item = <T>value` with T unknown when
/// the iterable's type was unknown at lowering (`nums = [1,2,3,4]` inside a closure). Once
/// closure fields/array types resolve, recover the element type from the iterable local.
pub(in crate::inference) fn resolve_for_of_cast_types(scene: &mut Scene) {
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::CastExpr { op, type_id } = value else {
            continue;
        };
        if !is_unclear(*type_id) && *type_id != scene.registry.unknown_type_id() {
            continue;
        }
        let Some(field_ref) = local_defining_instance_field_ref(scene, *op) else {
            continue;
        };
        let ValueData::InstanceFieldRef { base: result_local, field, .. } = scene.ir_arena.value(field_ref) else {
            continue;
        };
        if field_name_for_ref(scene, field) != "value" {
            continue;
        }
        let Some(next_invoke) = local_defining_invoke(scene, *result_local) else {
            continue;
        };
        let ValueData::InstanceInvokeExpr {
            base: iterator_local,
            invoke: next_invoke,
        } = scene.ir_arena.value(next_invoke)
        else {
            continue;
        };
        if invoke_name(scene, next_invoke) != "next" {
            continue;
        }
        let Some(iterator_invoke) = local_defining_invoke(scene, *iterator_local) else {
            continue;
        };
        let ValueData::InstanceInvokeExpr {
            base: iterable_local,
            invoke: iterator_invoke,
        } = scene.ir_arena.value(iterator_invoke)
        else {
            continue;
        };
        if !invoke_name(scene, iterator_invoke).ends_with("Symbol.iterator") {
            continue;
        }
        let iterable_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, *iterable_local);
        if let Some(TypeData::Array { base_type_id, .. }) = scene.registry.type_canonicalizer.get_ref(iterable_type) {
            if !is_unclear(*base_type_id) && *base_type_id != scene.registry.unknown_type_id() {
                updates.push((index, *base_type_id));
            }
        }
    }
    for (index, type_id) in updates {
        if let ValueData::CastExpr { type_id: slot, .. } = &mut scene.ir_arena.values[index] {
            *slot = type_id;
        }
    }
}

fn local_defining_assign_right(scene: &Scene, value_id: ValueId) -> Option<ValueId> {
    let ValueData::Local(local) = scene.ir_arena.value(value_id) else {
        return None;
    };
    let declaring_stmt = local.get_declaring_stmt()?;
    match scene.ir_arena.stmt(declaring_stmt).kind {
        StmtKind::Assign { left, right } if left == value_id => Some(right),
        _ => None,
    }
}

fn local_defining_instance_field_ref(scene: &Scene, value_id: ValueId) -> Option<ValueId> {
    let right = local_defining_assign_right(scene, value_id)?;
    matches!(scene.ir_arena.value(right), ValueData::InstanceFieldRef { .. }).then_some(right)
}

fn local_defining_invoke(scene: &Scene, value_id: ValueId) -> Option<ValueId> {
    let right = local_defining_assign_right(scene, value_id)?;
    matches!(scene.ir_arena.value(right), ValueData::InstanceInvokeExpr { .. }).then_some(right)
}

pub(in crate::inference) fn resolve_cast_exprs(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::CastExpr { op, type_id } = value else {
            continue;
        };
        if !is_unclear(*type_id) && *type_id != unknown {
            continue;
        }
        let op_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, *op);
        if is_unclear(op_type) || op_type == unknown {
            continue;
        }
        updates.push((index, op_type));
    }
    if updates.is_empty() {
        return;
    }
    let cast_ids: HashSet<usize> = updates.iter().map(|(index, _)| *index).collect();
    let mut receivers: HashMap<usize, Vec<usize>> = HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let right_index = right.get() as usize;
        if !cast_ids.contains(&right_index) {
            continue;
        }
        if let ValueData::Local(local) = scene.ir_arena.value(left) {
            if is_unclear(local.type_id) {
                receivers.entry(right_index).or_default().push(left.get() as usize);
            }
        }
    }
    for (index, type_id) in updates {
        apply_cast_update(scene, index, type_id, &receivers);
    }
}

fn apply_cast_update(scene: &mut Scene, index: usize, type_id: u32, receivers: &HashMap<usize, Vec<usize>>) {
    if let ValueData::CastExpr { type_id: slot, .. } = &mut scene.ir_arena.values[index] {
        *slot = type_id;
    }
    let Some(locals) = receivers.get(&index) else {
        return;
    };
    for &local_index in locals {
        let ValueData::Local(local) = &mut scene.ir_arena.values[local_index] else {
            continue;
        };
        if is_unclear(local.type_id) {
            local.type_id = type_id;
        }
    }
}

/// Recompute NormalBinopExpr types once operand types are known (closure captures / fields
/// resolve after lowering, so `count + size + globalValue` was typed Unknown at build time).
/// Assign-left locals of a generic method invoke may still carry the method's unclear Generic
/// return type (the assign ran before the invoke resolved). Recompute the specialized return
/// from the now-known receiver/argument types and update those locals (`%0 = m.gen(t)` -> number).
pub(in crate::inference) fn resolve_invoke_assign_locals(scene: &mut Scene) {
    let mut candidates = scratch_invoke_assigns();
    candidates.clear();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(left) else {
            continue;
        };
        if !is_unclear(local.type_id) && !matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(TypeData::Generic { .. })) {
            continue;
        }
        let ValueData::InstanceInvokeExpr { base, invoke } = scene.ir_arena.value(right) else {
            continue;
        };
        let base_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, *base);
        if is_unclear(base_type) {
            continue;
        }
        candidates.push((left.into(), base_type, invoke.as_ref().clone()));
    }
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for (left, base_type, invoke) in candidates.drain(..) {
        if let Some((_, return_type)) = resolve_invoke(scene, Some(base_type), &invoke) {
            if !is_unclear(return_type) {
                updates.push((left, return_type));
            }
        }
    }
    for (left, type_id) in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left.into()) {
            local.type_id = type_id;
        }
    }
}

/// After convergence, a method's return type that stayed unclear (e.g. an arrow returning a
/// generic-call local whose type was resolved later) is recomputed from its Return statements.
/// TS's `postInfer` recomputes every unclear return type from the return values and falls back to
/// void when none of them is clear, so an annotated unresolved composite type (e.g. a union with
/// an unresolved namespace member) also becomes void.
pub(in crate::inference) fn resolve_return_types_from_locals(scene: &mut Scene) {
    let class_count = scene.registry.class_sig_canonicalizer.size() as i32;
    let void_id = scene.registry.void_type_id();
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for class_id in 0..class_count {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize) else {
            continue;
        };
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
            let Some(signature_id) = method.get_method_sig_id() else {
                continue;
            };
            let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(signature_id as usize) else {
                continue;
            };
            let current = signature.method_sub_signature.return_type_id;
            if matches!(scene.registry.type_canonicalizer.get_ref(current), Some(TypeData::Generic { .. }))
                || !(is_unclear(current) || matches!(scene.registry.type_canonicalizer.get_ref(current), Some(TypeData::Unknown)))
            {
                continue;
            }
            let return_type = first_clear_return_type(scene, cfg);
            if let Some(type_id) = return_type {
                updates.push((signature_id as usize, type_id));
            }
            if return_type.is_none() && matches!(scene.registry.type_canonicalizer.get_ref(current), Some(TypeData::Union { .. } | TypeData::Intersection { .. })) {
                updates.push((signature_id as usize, void_id));
            }
        }
    }
    for (signature_id, type_id) in updates {
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(signature_id) {
            if !matches!(scene.registry.type_canonicalizer.get_ref(signature.method_sub_signature.return_type_id), Some(TypeData::Generic { .. }))
                && (is_unclear(signature.method_sub_signature.return_type_id)
                    || matches!(scene.registry.type_canonicalizer.get_ref(signature.method_sub_signature.return_type_id), Some(TypeData::Unknown)))
            {
                signature.method_sub_signature.return_type_id = type_id;
            }
        }
    }
}

fn first_clear_return_type(scene: &Scene, cfg: &crate::graph::cfg::Cfg) -> Option<u32> {
    for block in &cfg.blocks {
        for stmt_id in &block.stmts {
            let StmtKind::Return { op } = scene.ir_arena.stmt(*stmt_id).kind else {
                continue;
            };
            let type_id = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, op);
            if is_unclear(type_id) || matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Unknown)) {
                continue;
            }
            return Some(type_id);
        }
    }
    None
}

pub(in crate::inference) fn resolve_binop_types(scene: &mut Scene) {
    // TS's ArkConditionExpr.inferType/fillType always pins the expression type to
    // BooleanType; the builder leaves the synthesized `cond != 0` form unknown.
    let boolean_type_id = scene.registry.boolean_type_id();
    for value in &mut scene.ir_arena.values {
        if let ValueData::ConditionExpr { binop } = value {
            binop.type_id = boolean_type_id;
        }
    }
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        let ValueData::NormalBinopExpr { binop } = &scene.ir_arena.values[index] else {
            continue;
        };
        if binop.type_id != scene.registry.unknown_type_id() {
            continue;
        }
        let op1 = binop.op1;
        let op2 = binop.op2;
        let operator = binop.operator;
        let new_type = crate::frontend::arkts::lowering::value_transformer::binop_type_id(&mut scene.registry, &scene.ir_arena, op1, op2, operator.as_str());
        if new_type != scene.registry.unknown_type_id() {
            updates.push((index, new_type));
        }
    }
    for (index, type_id) in updates {
        if let ValueData::NormalBinopExpr { binop } = &mut scene.ir_arena.values[index] {
            binop.type_id = type_id;
        }
    }
}

/// Type TS assigns to the operand of a negated local `%1 = !x` before the condition-expr
/// rewrite. TS's `UnopExpr` takes the operand's inferred type, and a local assigned from an
/// invoke takes the invoke's specialized return type (generic arguments preserved, so
/// `Map.get` on an alias-valued map yields `V | undefined` whose member is an `AliasType`).
/// The Rust builder can collapse that local to the concrete class, so re-resolve the invoke
/// before deciding whether the class/union branch applies.
fn negated_operand_type(scene: &mut Scene, op1: ValueId) -> Option<u32> {
    let ValueData::Local(local) = scene.ir_arena.value(op1) else {
        return None;
    };
    let stmt_id = local.get_declaring_stmt()?;
    let StmtKind::Assign { left, right } = scene.ir_arena.stmt(stmt_id).kind else {
        return None;
    };
    if left != op1 {
        return None;
    }
    let ValueData::UnopExpr { op, operator, .. } = scene.ir_arena.value(right) else {
        return None;
    };
    if *operator != crate::base::operators::UnaryOperator::LogicalNot {
        return None;
    }
    let operand = *op;
    let ValueData::Local(operand_local) = scene.ir_arena.value(operand) else {
        return Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, operand));
    };
    let Some(def_stmt) = operand_local.get_declaring_stmt() else {
        return Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, operand));
    };
    let StmtKind::Assign { left: def_left, right: def_right } = scene.ir_arena.stmt(def_stmt).kind else {
        return Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, operand));
    };
    if def_left != operand {
        return Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, operand));
    }
    let (base_type, invoke) = match scene.ir_arena.value(def_right) {
        ValueData::InstanceInvokeExpr { base, invoke } => (Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, *base)), invoke.clone()),
        ValueData::StaticInvokeExpr { invoke } => (None, invoke.clone()),
        _ => return Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, operand)),
    };
    if let Some((_, return_type)) = resolve_invoke(scene, base_type, &invoke) {
        if return_type != 0 {
            return Some(return_type);
        }
    }
    Some(value_type_id_with_reg(&scene.ir_arena, &scene.registry, operand))
}

pub(in crate::inference) fn resolve_condition_exprs(scene: &mut Scene) {
    let mut updates: Vec<(usize, crate::base::constant::Constant, Option<ValueId>, crate::base::operators::BinaryOperator)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        let ValueData::ConditionExpr { binop } = &scene.ir_arena.values[index] else {
            continue;
        };
        if binop.operator != crate::base::operators::BinaryOperator::Inequality {
            continue;
        }
        let is_zero = matches!(
            scene.ir_arena.value(binop.op2),
            ValueData::Constant(constant) if constant.get_value(&scene.ir_arena.strings) == "0" && constant.get_type_id() == scene.registry.number_type_id()
        );
        if !is_zero {
            continue;
        }
        let op1 = binop.op1;
        // A negated operand (`%1 = !%0`) takes the operand's inferred type: for `!boolean`
        // TS keeps `%1 != false` rather than flipping to `%0 == undefined`, and an
        // invoke-defined operand keeps its specialized return type.
        let op1_type = negated_operand_type(scene, op1).unwrap_or_else(|| value_type_id_with_reg(&scene.ir_arena, &scene.registry, op1));
        // TS only unwraps `x = !y` to `y == undefined` in the Class/Unknown/Unclear/Union
        // branches; string/boolean comparisons keep the `!= ''` / `!= false` form.
        let (replacement, flip_eligible) = match scene.registry.type_canonicalizer.get(op1_type) {
            Some(TypeData::String) => (Some(crate::base::constant::Constant::string(&mut scene.ir_arena.strings, "", scene.registry.string_type_id())), false),
            Some(TypeData::Boolean) => (
                Some(crate::base::constant::Constant::boolean(&mut scene.ir_arena.strings, false, scene.registry.boolean_type_id())),
                false,
            ),
            Some(TypeData::Class { .. }) | Some(TypeData::Unknown) | Some(TypeData::UnclearReference { .. }) => (
                Some(crate::base::constant::Constant::new(
                    &mut scene.ir_arena.strings,
                    "undefined",
                    scene.registry.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false),
                )),
                true,
            ),
            Some(TypeData::Union { .. }) if union_is_class_null_undefined(&scene.registry, op1_type) => (
                Some(crate::base::constant::Constant::new(
                    &mut scene.ir_arena.strings,
                    "undefined",
                    scene.registry.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false),
                )),
                true,
            ),
            _ => (None, false),
        };
        let Some(replacement) = replacement else {
            continue;
        };
        let mut new_op1 = None;
        let mut operator = crate::base::operators::BinaryOperator::Inequality;
        if flip_eligible {
            if let Some((op, new_operator)) = flipped_negated_operand(scene, op1) {
                new_op1 = Some(op);
                operator = new_operator;
            }
        }
        updates.push((index, replacement, new_op1, operator));
    }
    for (index, constant, new_op1, operator) in updates {
        let op2 = scene.ir_arena.add_value(ValueData::Constant(constant));
        if let ValueData::ConditionExpr { binop } = &mut scene.ir_arena.values[index] {
            binop.op2 = op2;
            if let Some(op1) = new_op1 {
                binop.op1 = op1;
            }
            binop.operator = operator;
        }
    }
}

fn flipped_negated_operand(scene: &Scene, op1: ValueId) -> Option<(ValueId, crate::base::operators::BinaryOperator)> {
    let ValueData::Local(local) = scene.ir_arena.value(op1) else {
        return None;
    };
    let stmt_id = local.get_declaring_stmt()?;
    let StmtKind::Assign { left, right } = scene.ir_arena.stmt(stmt_id).kind else {
        return None;
    };
    if left != op1 {
        return None;
    }
    let ValueData::UnopExpr { op, operator: unop, .. } = scene.ir_arena.value(right) else {
        return None;
    };
    if *unop != crate::base::operators::UnaryOperator::LogicalNot {
        return None;
    }
    Some((*op, crate::base::operators::BinaryOperator::Equality))
}

pub(in crate::inference) fn propagate_assigned_source_types(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(left) else {
            continue;
        };
        if !is_unclear(local.type_id) && local.type_id != unknown && !is_anonymous_function_type(scene, local.type_id) {
            continue;
        }
        let source_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
        if source_type == 0 || source_type == unknown {
            continue;
        }
        if matches!(scene.registry.type_canonicalizer.get_ref(source_type), Some(TypeData::Unknown) | None) {
            continue;
        }
        // TS never assigns a generic call's unresolved array return (e.g. `[string, T][]`
        // from `Object.entries(o)`) to the receiving local: the generic tuple member keeps
        // the return type unclear through every inference round, so the local stays Unknown.
        // Leaving such locals Unknown also keeps their member lookups on the `%unk` stub.
        let generic_tuple_array = match scene.registry.type_canonicalizer.get_ref(source_type) {
            Some(TypeData::Array { base_type_id, .. }) => {
                let base_type_id = *base_type_id;
                let mut generic_member = false;
                crate::base::r#type::for_each_held_type_id(&scene.registry, base_type_id, &mut |id| {
                    generic_member |= matches!(scene.registry.type_canonicalizer.get_ref(id), Some(TypeData::Generic { .. }));
                });
                matches!(scene.registry.type_canonicalizer.get_ref(base_type_id), Some(TypeData::Tuple { .. })) && generic_member
            }
            _ => false,
        };
        if generic_tuple_array {
            continue;
        }
        updates.push((left.into(), source_type));
    }
    for (left, source_type) in updates {
        let replace = match scene.ir_arena.value(left.into()) {
            ValueData::Local(local) => is_unclear(local.type_id) || local.type_id == unknown || is_anonymous_function_type(scene, local.type_id),
            _ => false,
        };
        if replace {
            if let ValueData::Local(local) = &mut scene.ir_arena.values[left as usize] {
                local.type_id = source_type;
            }
        }
    }
}

pub(in crate::inference) fn infer_async_return_promises(scene: &mut Scene) {
    let Some(SdkGlobal::Class(promise_class_id)) = crate::sdk::get_sdk_global(&scene.registry, crate::base::names::source::PROMISE) else {
        return;
    };
    let Some(promise_signature) = scene.registry.class_sig_canonicalizer.get(promise_class_id as usize) else {
        return;
    };
    let void_type_id = scene.registry.type_canonicalizer.get_or_create_id(&crate::base::r#type::TypeData::Void, false);
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(model) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if model.get_modifiers() & crate::model::ark_base_model::modifier_type::ASYNC == 0 || model.get_asterisk_token() {
            continue;
        }
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let return_type_id = signature.method_sub_signature.return_type_id;
        let needs_promise = match scene.registry.type_canonicalizer.get(return_type_id) {
            Some(TypeData::Unknown) | None => true,
            Some(TypeData::Class {
                class_sig_id,
                real_generic_type_ids: None,
                ..
            }) => scene
                .registry
                .class_sig_canonicalizer
                .get(class_sig_id.max(0) as usize)
                .map(|signature| signature.class_name == crate::base::names::source::PROMISE)
                .unwrap_or(false),
            _ => false,
        };
        if needs_promise {
            let returned = method_first_return_type(scene, model);
            let inner = returned.unwrap_or(void_type_id);
            updates.push((id, scene.registry.class_type_id(&promise_signature, Some(vec![inner]))));
        }
    }
    for (id, type_id) in updates {
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) {
            signature.method_sub_signature.return_type_id = type_id;
        }
    }
}

fn method_first_return_type(scene: &Scene, model: &crate::model::ark_method::ArkMethod) -> Option<u32> {
    let body = model.get_body()?;
    let cfg = scene.cfgs.get(body.get_cfg()? as usize)?;
    cfg.iter_stmts().find_map(|stmt_id| match &scene.ir_arena.stmt(stmt_id).kind {
        StmtKind::Return { op } if *op != 0.into() => {
            let type_id = crate::frontend::arkts::lowering::value_transformer::value_type_id(&scene.ir_arena, *op);
            (!is_unknown_type(scene, type_id)).then_some(type_id)
        }
        _ => None,
    })
}

pub(in crate::inference) fn resolve_field_assignment_types(scene: &mut Scene) {
    let mut assign_right = scratch_assign_right();
    assign_right.clear();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            assign_right.entry((*left).into()).or_insert((*right).into());
        }
    }
    let mut inferred = scratch_field_inferred();
    inferred.clear();
    let threads = scene.options.resolved_parse_threads();
    let stmt_count = scene.ir_arena.stmts.len();
    if threads <= 1 || stmt_count < 2 {
        collect_field_assignment_candidates(scene, &assign_right, 0, stmt_count, &mut inferred);
    } else {
        let scene_ref: &Scene = scene;
        let assign = &assign_right;
        let chunk_size = stmt_count.div_ceil(threads);
        let chunks: Vec<Vec<((i32, String), u32)>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..stmt_count)
                .step_by(chunk_size)
                .map(|start| {
                    let end = (start + chunk_size).min(stmt_count);
                    scope.spawn(move || collect_field_assignment_candidates_vec(scene_ref, assign, start, end))
                })
                .collect();
            handles.into_iter().map(|handle| handle.join().expect("field assignment worker panicked")).collect()
        });
        for chunk in chunks {
            for (key, type_id) in chunk {
                inferred.entry(key).or_insert(type_id);
            }
        }
    }
    if inferred.is_empty() {
        return;
    }
    let mut updates: Vec<(i32, u32)> = Vec::new();
    for id in 0..scene.registry.field_sig_canonicalizer.size() {
        let Some(field) = scene.registry.field_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let type_id = field.get_type_id(&scene.registry);
        if !is_unknown_type(scene, type_id) && !is_anonymous_function_type(scene, type_id) && !matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Any)) {
            continue;
        }
        let Some(class_id) = field.get_signature(&scene.registry).declaring_class_sig_id else {
            continue;
        };
        if let Some(&new_type) = inferred.get(&(class_id, field.get_name(&scene.registry))) {
            updates.push((id as i32, new_type));
        }
    }
    for (field_sig_id, type_id) in updates {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
            signature.type_id = type_id;
        }
    }
}

fn collect_field_assignment_candidates(scene: &Scene, assign_right: &std::collections::HashMap<u32, u32>, start: usize, end: usize, inferred: &mut std::collections::HashMap<(i32, String), u32>) {
    for stmt in &scene.ir_arena.stmts[start..end] {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let field = match scene.ir_arena.value(*left) {
            ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => Some(field.clone()),
            _ => None,
        };
        let Some(field) = field else {
            continue;
        };
        let signature = if field.get_field_sig_id() >= 0 {
            scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize)
        } else {
            field.temp_sig().and_then(|id| scene.registry.temp_field_sig_canonicalizer.get(id.get() as usize))
        };
        let Some(signature) = signature else {
            continue;
        };
        let Some(class_id) = signature.declaring_class_sig_id else {
            continue;
        };
        let source = resolve_assign_chain(assign_right, (*right).into());
        let mut type_id = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, source.into());
        if is_unknown_type(scene, type_id) || is_unclear(type_id) || matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Any)) {
            if let Some(direct) = clear_direct_local_type(scene, *right) {
                type_id = direct;
            }
        }
        if is_unknown_type(scene, type_id) || is_unclear(type_id) {
            continue;
        }
        inferred.entry((class_id, signature.field_name.clone())).or_insert(type_id);
    }
}

fn collect_field_assignment_candidates_vec(scene: &Scene, assign_right: &std::collections::HashMap<u32, u32>, start: usize, end: usize) -> Vec<((i32, String), u32)> {
    let mut inferred = std::collections::HashMap::new();
    collect_field_assignment_candidates(scene, assign_right, start, end, &mut inferred);
    inferred.into_iter().collect()
}

fn resolve_assign_chain(assign_right: &std::collections::HashMap<u32, u32>, mut value: u32) -> u32 {
    for _ in 0..4 {
        let Some(&next) = assign_right.get(&value) else {
            break;
        };
        if next == value {
            break;
        }
        value = next;
    }
    value
}

fn clear_direct_local_type(scene: &Scene, right: ValueId) -> Option<u32> {
    let ValueData::Local(local) = scene.ir_arena.value(right) else {
        return None;
    };
    let direct = local.type_id;
    if is_unknown_type(scene, direct) || is_unclear(direct) || matches!(scene.registry.type_canonicalizer.get_ref(direct), Some(TypeData::Any)) {
        return None;
    }
    Some(direct)
}
