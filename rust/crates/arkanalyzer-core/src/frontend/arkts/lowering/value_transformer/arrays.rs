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

use super::ArrayLiteral;
use super::ArrayPayload;
use super::ArrayShape;
use super::LoweringState;
use super::ValueAndStmts;
use super::ValueTransformer;
use super::lookup::value_type_id;
use super::lookup::value_type_id_with_reg;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::position::FullPosition;
use crate::base::r#type::TypeData;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

impl ValueTransformer {
    pub(super) fn new_array_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let mut base_type_id = reg.unknown_type_id();
        let type_args = n.nodes_field("typeArguments");
        if !type_args.is_empty() {
            let arg_type_id = self.resolve_type_node(arena, reg, ast, type_args[0], text);
            if arg_type_id != reg.any_type_id() && arg_type_id != reg.unknown_type_id() {
                base_type_id = arg_type_id;
            }
        }
        let mut stmts = Vec::new();
        let argument_nodes = n.nodes_field("arguments");
        let args = self.parse_arguments(arena, reg, ast, &argument_nodes, text, &mut stmts);
        let arg_values = args.arg_values;
        let arg_positions = args.arg_positions;
        let arguments_length = arg_values.len();
        let mut array_length_value = arena.add_constant(&arguments_length.to_string(), reg.number_type_id());
        let mut array_length = arguments_length;
        if arguments_length == 1 {
            let first_arg_type_id = value_type_id(arena, arg_values[0]);
            if first_arg_type_id == reg.number_type_id() || first_arg_type_id == reg.unknown_type_id() {
                array_length_value = arg_values[0];
                array_length = 0;
            }
        }
        base_type_id = array_base_type_id(reg, arena, base_type_id, &arg_values, arguments_length);
        let new_array_position = self.node_position(ast, node, text);
        self.generate_array_expr_and_stmts(
            LoweringState { arena, reg },
            ArrayShape {
                base_type_id,
                length_value: array_length_value,
                array_length,
            },
            ArrayPayload {
                values: &arg_values,
                positions: &arg_positions,
            },
            stmts,
            new_array_position,
            false,
        )
    }

    pub fn array_destructuring_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], is_const: bool) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let array_temp = self.generate_temp_local(arena, reg.unknown_type_id());
        let whole_position = self.node_position(ast, node, text);
        let is_binding = ast.get(node).kind == 207;
        let elements = ast.get(node).nodes_field("elements");
        let mut state = DestructureState {
            arena,
            reg,
            ast,
            text,
            array_temp,
            whole_position,
            is_binding,
            is_const,
        };
        for (i, &element) in elements.iter().enumerate() {
            if state.ast.get(element).kind == 233 {
                continue;
            }
            self.destructure_element(&mut state, element, i, &mut stmts);
        }
        ValueAndStmts {
            value: array_temp,
            positions: vec![whole_position],
            stmts,
        }
    }

    fn destructure_element(&mut self, state: &mut DestructureState<'_>, element: NodeId, index: usize, stmts: &mut Vec<StmtId>) {
        let ek = state.ast.get(element).kind;
        let is_spread = ek == 231;
        let is_rest_binding = ek == 208 && state.ast.get(element).node_field("dotDotDotToken").is_some();
        if is_spread || is_rest_binding {
            self.destructure_rest_element(state, element, index, stmts);
            return;
        }
        let index_value = state.arena.add_constant(&index.to_string(), state.reg.number_type_id());
        let array_ref = state.arena.add_value(ValueData::ArrayRef {
            base: state.array_temp,
            index: index_value,
        });
        let item_name = get_text(state.ast, element, state.text);
        let target_local = if state.is_binding {
            let local = self.add_new_local(state.arena, &item_name, state.reg.unknown_type_id());
            if let ValueData::Local(local_data) = state.arena.value_mut(local) {
                local_data.set_const_flag(state.is_const);
            }
            local
        } else {
            self.get_or_create_local(state.arena, state.reg, &item_name, state.reg.unknown_type_id())
        };
        let target_position = self.node_position(state.ast, element, state.text);
        let assign_stmt = state.arena.add_stmt(StmtKind::Assign { left: target_local, right: array_ref });
        state
            .arena
            .set_stmt_operand_original_positions(assign_stmt, &[target_position, state.whole_position, state.whole_position, FullPosition::DEFAULT]);
        stmts.push(assign_stmt);
    }

    fn destructure_rest_element(&mut self, state: &mut DestructureState<'_>, element: NodeId, index: usize, stmts: &mut Vec<StmtId>) {
        let is_spread = state.ast.get(element).kind == 231;
        let node_inside_rest = if is_spread {
            state.ast.get(element).node_field("expression").unwrap()
        } else {
            state.ast.get(element).node_field("name").unwrap()
        };
        let inside_kind = state.ast.get(node_inside_rest).kind;
        let target_local;
        let mut stmts_inside_rest = Vec::new();
        if inside_kind == 207 || inside_kind == 209 {
            let r = self.array_destructuring_to_value_and_stmts(state.arena, state.reg, state.ast, node_inside_rest, state.text, state.is_const);
            target_local = r.value;
            stmts_inside_rest = r.stmts;
        } else {
            let element_name = get_text(state.ast, node_inside_rest, state.text);
            target_local = if state.ast.get(element).kind == 208 {
                self.add_new_local(state.arena, &element_name, state.reg.unknown_type_id())
            } else {
                self.get_or_create_local(state.arena, state.reg, &element_name, state.reg.unknown_type_id())
            };
        }
        let array_sig = crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_ARRAY);
        let (array_sig_id, array_temp_id) = state.reg.route_class_signature(&array_sig);
        let slice_sub = MethodSubSignature::new("slice", Vec::new(), state.reg.unknown_type_id(), false);
        let slice_sig = MethodSignature::new(array_sig_id, slice_sub, array_temp_id);
        let (slice_sig_id, slice_temp_id) = state.reg.route_method_signature(&slice_sig);
        let index_value = state.arena.add_constant(&index.to_string(), state.reg.number_type_id());
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(slice_sig.clone())),
            method_name: None,
            method_sig_id: slice_sig_id,
            temp_method_sig_id: slice_temp_id,
            args: state.arena.intern_invoke_args(&[index_value]),
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        let slice_invoke = state.arena.add_value(ValueData::InstanceInvokeExpr {
            base: state.array_temp,
            invoke: Box::new(invoke),
        });
        let target_position = self.node_position(state.ast, element, state.text);
        let assign_stmt = state.arena.add_stmt(StmtKind::Assign {
            left: target_local,
            right: slice_invoke,
        });
        state.arena.set_stmt_operand_original_positions(assign_stmt, &[target_position, state.whole_position, target_position]);
        stmts.push(assign_stmt);
        stmts.extend(stmts_inside_rest);
    }

    pub fn array_literal_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let elements = ast.get(node).nodes_field("elements");
        let array_length = elements.len();
        let mut stmts = Vec::new();
        let mut element_values = Vec::new();
        let mut element_types = Vec::new();
        let mut element_positions = Vec::new();
        let mut first_spread_idx: i32 = -1;
        for (i, &elem) in elements.iter().enumerate() {
            if ast.get(elem).kind == 231 && first_spread_idx == -1 {
                first_spread_idx = i as i32;
            }
            let r = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, elem, text);
            stmts.extend(r.stmts);
            element_types.push(value_type_id_with_reg(arena, reg, r.value));
            element_values.push(r.value);
            element_positions.push(r.positions.first().copied().unwrap_or(FullPosition::DEFAULT));
        }
        let whole_position = self.node_position(ast, node, text);
        if first_spread_idx != -1 {
            let fs = first_spread_idx as usize;
            if fs == 0 {
                let (method_name, args) = array_spread_invoke_args(array_length, &element_values);
                let (sig_id, temp_id) = self.build_array_method_signature(reg, method_name);
                let invoke = InvokeExprData {
                    signature: None,
                    method_name: None,
                    method_sig_id: sig_id,
                    temp_method_sig_id: temp_id,
                    args: arena.intern_invoke_args(&args),
                    real_generic_type_ids: None,
                    instantiated_type_id: None,
                    spread_flags: None,
                };
                let invoke_expr = arena.add_value(ValueData::InstanceInvokeExpr {
                    base: element_values[0],
                    invoke: Box::new(invoke),
                });
                let mut positions = vec![whole_position];
                positions.extend(element_positions.iter().copied());
                return ValueAndStmts { value: invoke_expr, positions, stmts };
            }
            let begin = self.generate_array_expr_from_literal(
                LoweringState { arena, reg },
                ArrayLiteral {
                    values: &element_values,
                    types: &element_types,
                    positions: &element_positions,
                },
                whole_position,
                0,
                fs,
                stmts,
            );
            let (sig_id, temp_id) = self.build_array_method_signature(reg, "concat");
            let invoke = InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: sig_id,
                temp_method_sig_id: temp_id,
                args: arena.intern_invoke_args(&element_values[fs..]),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            };
            let invoke_expr = arena.add_value(ValueData::InstanceInvokeExpr {
                base: begin.value,
                invoke: Box::new(invoke),
            });
            let mut positions = vec![whole_position, begin.positions[0]];
            positions.extend(element_positions[fs..].iter().copied());
            return ValueAndStmts {
                value: invoke_expr,
                positions,
                stmts: begin.stmts,
            };
        }
        self.generate_array_expr_from_literal(
            LoweringState { arena, reg },
            ArrayLiteral {
                values: &element_values,
                types: &element_types,
                positions: &element_positions,
            },
            whole_position,
            0,
            array_length,
            stmts,
        )
    }

    fn build_array_method_signature(&self, reg: &mut Registry, method_name: &str) -> (i32, Option<u32>) {
        if let Some(crate::registry::SdkGlobal::Class(cid)) = crate::sdk::get_sdk_global(reg, crate::registry::type_ids::BUILTIN_ARRAY) {
            let sig_opt = {
                let cls = reg.class_sig_canonicalizer.get_model(cid as usize);
                cls.and_then(|c| c.get_method_with_name(reg, method_name)).and_then(|m| m.get_signature(reg).cloned())
            };
            if let Some(sig) = sig_opt {
                return reg.route_method_signature(&sig);
            }
        }
        let array_sig = crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_ARRAY);
        let (array_sig_id, array_temp_id) = reg.route_class_signature(&array_sig);
        let sub = MethodSubSignature::new(method_name, Vec::new(), reg.unknown_type_id(), false);
        let sig = MethodSignature::new(array_sig_id, sub, array_temp_id);
        reg.route_method_signature(&sig)
    }

    fn array_literal_temp_new_instance_type(reg: &mut Registry, type_id: u32) -> u32 {
        let Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        }) = reg.type_canonicalizer.get(type_id)
        else {
            return type_id;
        };
        if class_sig_id <= 0 || temp_sig_id.is_some() {
            return type_id;
        }
        let Some(class_name) = reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name) else {
            return type_id;
        };
        // TS builds object-literal and `new Object()` class types directly from their formal class
        // signatures; only named `new C()` expressions start as an unknown-file temp class.
        if class_name == crate::registry::type_ids::BUILTIN_OBJECT || class_name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
            return type_id;
        }
        let temp_type_id = reg.class_type_id(&ClassSignature::new(&class_name, 0, None), real_generic_type_ids);
        if let Some(TypeData::Class { temp_sig_id: Some(temp_id), .. }) = reg.type_canonicalizer.get(temp_type_id) {
            reg.temp_class_sig_canonicalizer.retire_with_replacement(temp_id as usize, class_sig_id);
        }
        temp_type_id
    }

    fn generate_array_expr_from_literal(&mut self, state: LoweringState<'_>, literal: ArrayLiteral<'_>, whole_position: FullPosition, start: usize, end: usize, stmts: Vec<StmtId>) -> ValueAndStmts {
        let LoweringState { arena, reg } = state;
        let ArrayLiteral {
            values: element_values,
            types: element_types,
            positions: element_positions,
        } = literal;
        let unknown_element = reg.unknown_type_id();
        let defines = Self::array_literal_defines(arena, &stmts);
        let mut unique: Vec<u32> = Vec::new();
        let mut distinct_class_locals: std::collections::HashSet<ValueId> = std::collections::HashSet::new();
        let mut new_instance_types: std::collections::HashMap<ValueId, u32> = std::collections::HashMap::new();
        for (offset, &t) in element_types[start..end].iter().enumerate() {
            let mut element_type = t;
            let original_value = element_values[start + offset];
            let value = resolve_literal_chain(&defines, original_value);
            if Self::array_literal_static_field_is_enum(arena, reg, value) {
                element_type = unknown_element;
            }
            let distinct_local_from_new = Self::array_literal_distinct_new_local(arena, reg, original_value, &mut distinct_class_locals);
            let fresh_new_instance = matches!(arena.value(value), ValueData::NewExpr { .. }) || distinct_local_from_new;
            if fresh_new_instance || new_instance_types.contains_key(&original_value) {
                let temp_type = *new_instance_types
                    .entry(original_value)
                    .or_insert_with(|| Self::array_literal_temp_new_instance_type(reg, element_type));
                element_type = temp_type;
            }
            if fresh_new_instance || !unique.contains(&element_type) {
                unique.push(element_type);
            }
        }
        let base_type_id = if unique.is_empty() {
            reg.any_type_id()
        } else if unique.len() == 1 {
            unique[0]
        } else {
            let unknown = reg.unknown_type_id();
            reg.union_type_id(&unique, unknown)
        };
        let length = end - start;
        let length_value = arena.add_constant(&length.to_string(), reg.number_type_id());
        self.generate_array_expr_and_stmts(
            LoweringState { arena, reg },
            ArrayShape {
                base_type_id,
                length_value,
                array_length: length,
            },
            ArrayPayload {
                values: &element_values[start..end],
                positions: &element_positions[start..end],
            },
            stmts,
            whole_position,
            true,
        )
    }

    fn array_literal_defines(arena: &IrArena, stmts: &[StmtId]) -> std::collections::HashMap<ValueId, ValueId> {
        let mut defines: std::collections::HashMap<ValueId, ValueId> = std::collections::HashMap::new();
        for &stmt_id in stmts {
            let StmtKind::Assign { left, right } = &arena.stmt(stmt_id).kind else {
                continue;
            };
            if matches!(arena.value(*left), ValueData::Local(_)) {
                defines.entry(*left).or_insert(*right);
            }
        }
        defines
    }

    fn array_literal_static_field_is_enum(arena: &IrArena, reg: &Registry, value: ValueId) -> bool {
        let ValueData::StaticFieldRef { field } = arena.value(value) else {
            return false;
        };
        let class_id = if field.get_field_sig_id() >= 0 {
            reg.field_sig_canonicalizer
                .get(field.get_field_sig_id() as usize)
                .and_then(|signature| signature.declaring_class_sig_id)
        } else {
            field
                .temp_sig()
                .and_then(|id| reg.temp_field_sig_canonicalizer.get(id.get() as usize))
                .and_then(|signature| signature.declaring_class_sig_id)
        };
        class_id
            .and_then(|class_id| reg.class_sig_canonicalizer.get_model(class_id.max(0) as usize))
            .map(|class| class.get_category() == crate::model::ark_class::class_category::ENUM)
            .unwrap_or(false)
    }

    fn array_literal_distinct_new_local(arena: &IrArena, reg: &Registry, original_value: ValueId, distinct_class_locals: &mut std::collections::HashSet<ValueId>) -> bool {
        // TS's array-literal Set deduplicates canonical Type instances, but each `new C()`
        // expression carries a fresh class Type instance; `[new C(), new C()]` therefore
        // records C|C (the resolved name repeats) instead of collapsing to C.
        let ValueData::Local(local) = arena.value(original_value) else {
            return false;
        };
        if !matches!(reg.type_canonicalizer.get_ref(local.type_id), Some(crate::base::r#type::TypeData::Class { .. })) {
            return false;
        }
        let mut current = original_value;
        let mut from_new = false;
        for _ in 0..4 {
            match arena.value(current) {
                ValueData::NewExpr { .. } => {
                    from_new = true;
                    break;
                }
                // `new C(...)` lowers to NewExpr plus a constructor instance-invoke; the
                // assignment target holds the constructor invoke's result.
                ValueData::InstanceInvokeExpr { invoke, .. }
                    if invoke.method_name.as_deref() == Some("constructor") || invoke.signature.as_ref().map(|s| s.method_sub_signature.method_name == "constructor").unwrap_or(false) =>
                {
                    from_new = true;
                    break;
                }
                _ => {}
            }
            if !matches!(arena.value(current), ValueData::Local(_)) {
                break;
            }
            let Some(right) = arena.stmts.iter().rev().find_map(|stmt| match &stmt.kind {
                StmtKind::Assign { left, right } if *left == current => Some(*right),
                _ => None,
            }) else {
                break;
            };
            current = right;
        }
        from_new && distinct_class_locals.insert(original_value)
    }

    pub(super) fn generate_array_expr_and_stmts(
        &mut self,
        state: LoweringState<'_>,
        shape: ArrayShape,
        payload: ArrayPayload<'_>,
        mut stmts: Vec<StmtId>,
        new_array_position: FullPosition,
        from_literal: bool,
    ) -> ValueAndStmts {
        let LoweringState { arena, reg } = state;
        let ArrayShape {
            base_type_id,
            length_value,
            array_length,
        } = shape;
        let ArrayPayload {
            values: initializer_values,
            positions: initializer_positions,
        } = payload;
        let new_array_expr = arena.add_value(ValueData::NewArrayExpr {
            base_type_id,
            size: length_value,
            from_literal,
        });
        let (array_local, array_local_positions) = self.generate_assign_stmt_for_value_into(arena, new_array_expr, &[new_array_position, FullPosition::DEFAULT], &mut stmts);
        let array_type = reg.array_type_id(base_type_id, 1, None);
        if let ValueData::Local(l) = arena.value_mut(array_local) {
            l.type_id = array_type;
        }
        for (i, &init) in initializer_values.iter().enumerate().take(array_length) {
            let index_value = arena.add_constant(&i.to_string(), reg.number_type_id());
            let array_ref = arena.add_value(ValueData::ArrayRef {
                base: array_local,
                index: index_value,
            });
            let mut array_ref_positions = vec![array_local_positions[0]];
            array_ref_positions.extend(array_local_positions.iter().copied());
            array_ref_positions.push(FullPosition::DEFAULT);
            let mut assign_positions = array_ref_positions;
            assign_positions.push(initializer_positions.get(i).copied().unwrap_or(FullPosition::DEFAULT));
            let assign_stmt = arena.add_stmt(StmtKind::Assign { left: array_ref, right: init });
            arena.set_stmt_operand_original_positions(assign_stmt, &assign_positions);
            stmts.push(assign_stmt);
        }
        ValueAndStmts {
            value: array_local,
            positions: array_local_positions,
            stmts,
        }
    }
}

struct DestructureState<'a> {
    arena: &'a mut IrArena,
    reg: &'a mut Registry,
    ast: &'a Arena,
    text: &'a [u16],
    array_temp: ValueId,
    whole_position: FullPosition,
    is_binding: bool,
    is_const: bool,
}

fn array_base_type_id(reg: &mut Registry, arena: &IrArena, base_type_id: u32, arg_values: &[ValueId], arguments_length: usize) -> u32 {
    if base_type_id != reg.unknown_type_id() {
        return base_type_id;
    }
    if arguments_length <= 1 {
        return reg.any_type_id();
    }
    let first_arg_type_id = value_type_id(arena, arg_values[0]);
    if first_arg_type_id == reg.unknown_type_id() {
        return base_type_id;
    }
    first_arg_type_id
}

fn array_spread_invoke_args(array_length: usize, element_values: &[ValueId]) -> (&'static str, Vec<ValueId>) {
    if array_length == 1 {
        return ("slice", Vec::new());
    }
    ("concat", element_values[1..].to_vec())
}

fn resolve_literal_chain(defines: &std::collections::HashMap<ValueId, ValueId>, value: ValueId) -> ValueId {
    let mut value = value;
    for _ in 0..4 {
        let Some(&next) = defines.get(&value) else {
            break;
        };
        value = next;
    }
    value
}
