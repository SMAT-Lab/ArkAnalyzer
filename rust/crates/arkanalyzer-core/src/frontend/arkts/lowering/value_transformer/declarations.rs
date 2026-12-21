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

use super::EnumFieldInfo;
use super::EnumFieldSpec;
use super::LoweringEnv;
use super::ValueAndStmts;
use super::ValueTransformer;
use super::expressions::more_than_one_address;
use super::literals::format_enum_number;
use super::lookup::function_method_id_of_type;
use super::lookup::unify_declared_type_with_initializer;
use super::lookup::unify_field_type_with_initializer;
use super::lookup::value_type_id;
use super::lookup::value_type_id_with_reg;
use crate::base::ir::BinopExprData;
use crate::base::ir::FieldRefData;
use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::operators::compound_assignment_token_to_binary_operator;
use crate::base::position::FullPosition;
use crate::base::r#type::TypeData;
use crate::model::ark_signature::FieldSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

impl ValueTransformer {
    pub fn field_initializer_to_stmts(&mut self, env: LoweringEnv<'_>, field_sig: &FieldSignature, init_node: NodeId, stmts: &mut Vec<StmtId>, field_origin_position: Option<FullPosition>) {
        let LoweringEnv { arena, reg, ast, text } = env;
        let start_len = stmts.len();
        let init_result = self.ts_node_to_value_and_stmts(arena, reg, ast, init_node, text);
        stmts.extend(init_result.stmts);
        let mut init_value = init_result.value;
        let mut init_positions = init_result.positions.clone();
        if more_than_one_address(arena.value(init_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, init_value, &init_result.positions, stmts);
            init_value = v;
            init_positions = p;
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(field_sig);
        let init_type_id = value_type_id(arena, init_value);
        let new_type_id = if field_sig.type_id == reg.unknown_type_id() {
            init_type_id
        } else {
            unify_field_type_with_initializer(reg, field_sig.type_id, init_type_id)
        };
        if new_type_id != field_sig.type_id && field_sig_id > 0 {
            if let Some(fs) = reg.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
                fs.type_id = new_type_id;
            }
        }
        let field_ref_data = FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None);
        let is_static = field_sig.static_flag || (field_sig_id >= 0 && reg.field_sig_canonicalizer.get_model(field_sig_id as usize).map(|field| field.is_static()).unwrap_or(false));
        let field_ref = if is_static {
            arena.add_value(ValueData::StaticFieldRef { field: field_ref_data })
        } else {
            arena.add_value(ValueData::InstanceFieldRef {
                base: self.this_local,
                field: field_ref_data,
            })
        };
        let mut operand_positions = vec![FullPosition::DEFAULT, FullPosition::DEFAULT];
        operand_positions.extend(init_positions.iter().copied());
        let assign_stmt = arena.add_stmt(StmtKind::Assign { left: field_ref, right: init_value });
        arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions);
        stmts.push(assign_stmt);
        for &s in &stmts[start_len..] {
            if arena.stmt(s).common.get_origin_full_position().is_none()
                && let Some(position) = field_origin_position
            {
                arena.stmt_mut(s).common.set_origin_full_position(position);
            }
        }
    }

    pub fn enum_member_to_stmts(
        &mut self,
        env: LoweringEnv<'_>,
        field_spec: EnumFieldSpec<'_>,
        init_node: Option<NodeId>,
        stmts: &mut Vec<StmtId>,
        field_origin_position: Option<FullPosition>,
        enum_info: &mut EnumFieldInfo,
    ) {
        let LoweringEnv { arena, reg, ast, text } = env;
        let EnumFieldSpec { field_sig, field_name } = field_spec;
        let start_len = stmts.len();
        let (init_value, init_positions) = if let Some(init_node) = init_node {
            let init_result = self.ts_node_to_value_and_stmts(arena, reg, ast, init_node, text);
            stmts.extend(init_result.stmts);
            let mut v = init_result.value;
            let mut init_positions = init_result.positions.clone();
            if more_than_one_address(arena.value(v)) {
                let (nv, p) = self.generate_assign_stmt_for_value_into(arena, v, &init_result.positions, stmts);
                v = nv;
                init_positions = p;
            }
            let number_value = match arena.value(v) {
                ValueData::Constant(c) if c.get_type_id() == reg.number_type_id() => Some(c.get_value(&arena.strings).to_string()),
                _ => None,
            };
            if let Some(nv) = number_value {
                enum_info.cur_value = nv.parse::<f64>().unwrap_or(0.0) + 1.0;
                enum_info.is_cur_value_valid = true;
            } else {
                enum_info.last_field_name = field_name.to_string();
                enum_info.is_cur_value_valid = false;
            }
            (v, init_positions)
        } else if enum_info.is_cur_value_valid {
            let v = arena.add_constant(&format_enum_number(enum_info.cur_value), reg.number_type_id());
            enum_info.cur_value += 1.0;
            (v, vec![FullPosition::DEFAULT])
        } else {
            let last_local = self.add_new_local(arena, &enum_info.last_field_name, reg.unknown_type_id());
            let one = arena.add_constant("1", reg.number_type_id());
            let binop = BinopExprData::new(last_local, one, reg.unknown_type_id(), crate::base::operators::BinaryOperator::Addition);
            let v = arena.add_value(ValueData::NormalBinopExpr { binop: Box::new(binop) });
            enum_info.last_field_name = field_name.to_string();
            (v, vec![FullPosition::DEFAULT])
        };
        let mut field_sig = field_sig.clone();
        let init_type_id = value_type_id_with_reg(arena, reg, init_value);
        if init_type_id == reg.number_type_id() || init_type_id == reg.string_type_id() {
            field_sig.type_id = init_type_id;
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        let field_ref = arena.add_value(ValueData::InstanceFieldRef {
            base: self.this_local,
            field: FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), Some(crate::base::ids::TypeId::from(init_type_id))),
        });
        let mut operand_positions = vec![FullPosition::DEFAULT, FullPosition::DEFAULT];
        operand_positions.extend(init_positions.iter().copied());
        let assign_stmt = arena.add_stmt(StmtKind::Assign { left: field_ref, right: init_value });
        arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions);
        stmts.push(assign_stmt);
        for &s in &stmts[start_len..] {
            if arena.stmt(s).common.get_origin_full_position().is_none()
                && let Some(position) = field_origin_position
            {
                arena.stmt_mut(s).common.set_origin_full_position(position);
            }
        }
    }

    pub fn object_destructuring_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], is_const: bool) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let object_temp = self.generate_temp_local(arena, reg.unknown_type_id());
        let left_position = self.node_position(ast, node, text);
        let is_binding = ast.get(node).kind == 206;
        let elements = if is_binding {
            ast.get(node).nodes_field("elements")
        } else {
            ast.get(node).nodes_field("properties")
        };
        for &element in &elements {
            let ek = ast.get(element).kind;
            let (field_name, target_name) = if ek == 208 {
                let name_node = ast.get(element).node_field("name").unwrap();
                let target = get_text(ast, name_node, text);
                let field = match ast.get(element).node_field("propertyName") {
                    Some(pn) => get_text(ast, pn, text),
                    None => target.clone(),
                };
                (field, target)
            } else if ek == 305 {
                let name_node = ast.get(element).node_field("name").unwrap();
                let init_node = ast.get(element).node_field("initializer").unwrap();
                (get_text(ast, name_node, text), get_text(ast, init_node, text))
            } else if ek == 306 {
                let name_node = ast.get(element).node_field("name").unwrap();
                let n = get_text(ast, name_node, text);
                (n.clone(), n)
            } else {
                continue;
            };
            let field_sig = FieldSignature::new_class(&field_name, 0, reg.unknown_type_id(), false, None);
            let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
            let field = FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None);
            let field_ref = arena.add_value(ValueData::InstanceFieldRef { base: object_temp, field });
            let target_local = if is_binding {
                self.new_binding_local(arena, reg, &target_name, is_const)
            } else {
                self.get_or_create_local(arena, reg, &target_name, reg.unknown_type_id())
            };
            let target_position = self.node_position(ast, element, text);
            let assign_stmt = arena.add_stmt(StmtKind::Assign { left: target_local, right: field_ref });
            arena.set_stmt_operand_original_positions(assign_stmt, &[target_position, left_position, left_position]);
            stmts.push(assign_stmt);
        }
        ValueAndStmts {
            value: object_temp,
            positions: vec![left_position],
            stmts,
        }
    }

    fn new_binding_local(&mut self, arena: &mut IrArena, reg: &mut Registry, name: &str, is_const: bool) -> crate::base::ir::ValueId {
        let l = self.add_new_local(arena, name, reg.unknown_type_id());
        if let ValueData::Local(ld) = arena.value_mut(l) {
            ld.set_const_flag(is_const);
        }
        l
    }

    pub fn assignment_to_value_and_stmts(
        &mut self,
        env: LoweringEnv<'_>,
        left_node: NodeId,
        right_node: Option<NodeId>,
        variable_def_flag: bool,
        is_const: bool,
        declaration_type_id: u32,
    ) -> ValueAndStmts {
        let LoweringEnv { arena, reg, ast, text } = env;
        let left_kind = ast.get(left_node).kind;
        let destructuring = matches!(left_kind, 206 | 207 | 209 | 210);
        let left_result = match left_kind {
            207 | 209 => self.array_destructuring_to_value_and_stmts(arena, reg, ast, left_node, text, is_const),
            206 | 210 => self.object_destructuring_to_value_and_stmts(arena, reg, ast, left_node, text, is_const),
            79 => self.identifier_to_value_and_stmts(arena, reg, ast, left_node, text, variable_def_flag),
            _ => self.ts_node_to_value_and_stmts(arena, reg, ast, left_node, text),
        };
        if variable_def_flag {
            if let ValueData::Local(l) = arena.value_mut(left_result.value) {
                l.set_const_flag(is_const);
                l.type_id = declaration_type_id;
            }
        }
        let (mut right_value, mut right_positions, mut stmts) = match right_node {
            Some(rn) => {
                let rr = self.ts_node_to_value_and_stmts(arena, reg, ast, rn, text);
                (rr.value, rr.positions, rr.stmts)
            }
            None => (self.undefined_const(arena, reg), vec![FullPosition::DEFAULT], Vec::new()),
        };
        if more_than_one_address(arena.value(left_result.value)) && more_than_one_address(arena.value(right_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, right_value, &right_positions, &mut stmts);
            right_value = v;
            right_positions = p;
        }
        if matches!(arena.value(left_result.value), ValueData::Local(_)) {
            self.unify_assignment_local_type(arena, reg, left_result.value, declaration_type_id, right_value);
        }
        let assign_stmt = arena.add_stmt(StmtKind::Assign {
            left: left_result.value,
            right: right_value,
        });
        if variable_def_flag {
            if let Some(&p) = left_result.positions.first() {
                arena.stmt_mut(assign_stmt).common.set_origin_full_position(p);
            }
        }
        let mut operand_positions = left_result.positions.clone();
        operand_positions.extend(right_positions.iter().copied());
        arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions);
        if destructuring {
            stmts.push(assign_stmt);
            stmts.extend(left_result.stmts);
        } else {
            let mut ordered = Vec::with_capacity(left_result.stmts.len() + stmts.len() + 1);
            ordered.extend(left_result.stmts);
            ordered.extend(stmts);
            ordered.push(assign_stmt);
            stmts = ordered;
        }
        ValueAndStmts {
            value: left_result.value,
            positions: left_result.positions,
            stmts,
        }
    }

    fn unify_assignment_local_type(&mut self, arena: &mut IrArena, reg: &mut Registry, left_value: crate::base::ir::ValueId, declaration_type_id: u32, right_value: crate::base::ir::ValueId) {
        let left_type_id = match arena.value(left_value) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let right_type_id = value_type_id_with_reg(arena, reg, right_value);
        let unknown_id = reg.unknown_type_id();
        let undefined_id = reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false);
        let declared = if left_type_id == unknown_id && right_type_id != unknown_id && right_type_id != undefined_id {
            right_type_id
        } else {
            left_type_id
        };
        let unified = unify_declared_type_with_initializer(reg, declared, right_type_id);
        if unified != left_type_id {
            if let ValueData::Local(l) = arena.value_mut(left_value) {
                l.type_id = unified;
            }
        }
        Self::unify_assignment_function_signature(reg, declaration_type_id, right_type_id, unknown_id);
        self.record_default_ark_method_type(arena, reg, left_value, unified);
    }

    fn unify_assignment_function_signature(reg: &mut Registry, declaration_type_id: u32, right_type_id: u32, unknown_id: u32) {
        let (Some(declared_sig_id), Some(actual_sig_id)) = (function_method_id_of_type(reg, declaration_type_id), function_method_id_of_type(reg, right_type_id)) else {
            return;
        };
        if declared_sig_id == actual_sig_id {
            return;
        }
        let declared_params = reg
            .method_sig_canonicalizer
            .get(declared_sig_id as usize)
            .map(|signature| signature.method_sub_signature.parameters.clone())
            .unwrap_or_default();
        if declared_params.is_empty() {
            return;
        }
        let Some(actual) = reg.method_sig_canonicalizer.get_mut(actual_sig_id as usize) else {
            return;
        };
        for (index, parameter) in actual.method_sub_signature.parameters.iter_mut().enumerate() {
            if parameter.type_id != unknown_id && parameter.type_id != 0 {
                continue;
            }
            if let Some(declared_parameter) = declared_params.get(index) {
                parameter.type_id = declared_parameter.type_id;
            }
        }
    }

    fn record_default_ark_method_type(&mut self, arena: &IrArena, reg: &mut Registry, left_value: crate::base::ir::ValueId, unified: u32) {
        if self.declaring_method_name.as_deref() != Some(crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME) {
            return;
        }
        let unknown_id = reg.unknown_type_id();
        let name = match arena.value(left_value) {
            ValueData::Local(l) => Some(crate::base::ir::local_str(&arena.strings, l).to_string()),
            _ => None,
        };
        let (Some(file_id), Some(name)) = (self.declaring_class.as_ref().map(|class| class.declaring_file_id), name) else {
            return;
        };
        if unified != unknown_id && unified != 0 {
            reg.file_scope_types.entry(file_id).or_default().insert(name, unified);
        }
    }

    pub fn variable_declaration_list_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let is_const = ast.get(node).flags & 2 != 0;
        let mut stmts = Vec::new();
        for decl in ast.get(node).nodes_field("declarations") {
            let r = self.variable_declaration_to_value_and_stmts(arena, reg, ast, decl, text, is_const);
            stmts.extend(r.stmts);
        }
        let v = self.undefined_const(arena, reg);
        ValueAndStmts {
            value: v,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    pub fn variable_declaration_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], is_const: bool) -> ValueAndStmts {
        let n = ast.get(node);
        let left_node = n.node_field("name").unwrap();
        let right_node = n.node_field("initializer");
        let declaration_type_id = match n.node_field("type") {
            Some(t) => self.resolve_type_node(arena, reg, ast, t, text),
            None => reg.unknown_type_id(),
        };
        self.assignment_to_value_and_stmts(LoweringEnv { arena, reg, ast, text }, left_node, right_node, true, is_const, declaration_type_id)
    }

    pub fn compound_assignment_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let op_token = n.node_field("operatorToken").unwrap();
        let op_kind = ast.get(op_token).kind;
        let left = n.node_field("left").unwrap();
        let right = n.node_field("right").unwrap();
        let mut stmts = Vec::new();
        let left_orig = self.ts_node_to_value_and_stmts(arena, reg, ast, left, text);
        stmts.extend(left_orig.stmts);
        let is_numeric_dynamic_field = match arena.value(left_orig.value) {
            ValueData::InstanceFieldRef { field, .. } if field.is_dynamic() => {
                let is_numeric = |name: &str| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit());
                if field.get_field_sig_id() >= 0 {
                    reg.field_sig_canonicalizer
                        .get(field.get_field_sig_id() as usize)
                        .map(|signature| is_numeric(&signature.field_name))
                        .unwrap_or(false)
                } else {
                    field
                        .temp_sig()
                        .and_then(|id| reg.temp_field_sig_canonicalizer.get(id.get() as usize))
                        .map(|signature| is_numeric(&signature.field_name))
                        .unwrap_or(false)
                }
            }
            _ => false,
        };
        // `obj.arr[0] += 5` may still be a dynamic field ref (`0`) because the element access
        // base type is unknown at lowering time; TS's type checker knows it is an array and emits
        // `%x[0] = %x[0] + 5` without the field-ref temp.
        let is_field_ref = !is_numeric_dynamic_field && matches!(arena.value(left_orig.value), ValueData::InstanceFieldRef { .. } | ValueData::StaticFieldRef { .. });
        let (left_value, left_positions) = if is_field_ref {
            let temp = self.generate_temp_local(arena, reg.unknown_type_id());
            stmts.push(arena.add_stmt(StmtKind::Assign { left: temp, right: left_orig.value }));
            (temp, vec![left_orig.positions[0]])
        } else {
            (left_orig.value, left_orig.positions.clone())
        };
        let right_result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, right, text);
        stmts.extend(right_result.stmts);
        if let Some(op) = compound_assignment_token_to_binary_operator(op_kind) {
            let binop = BinopExprData::new(left_value, right_result.value, reg.unknown_type_id(), op);
            let expr_value = arena.add_value(ValueData::NormalBinopExpr { binop: Box::new(binop) });
            let assign_target = if is_field_ref { left_orig.value } else { left_value };
            let expr_value_position = self.node_position(ast, node, text);
            let mut operand_positions = left_orig.positions.clone();
            operand_positions.push(expr_value_position);
            operand_positions.extend(left_positions.iter().copied());
            operand_positions.extend(right_result.positions.iter().copied());
            let assign_stmt = arena.add_stmt(StmtKind::Assign {
                left: assign_target,
                right: expr_value,
            });
            arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions);
            stmts.push(assign_stmt);
        }
        ValueAndStmts {
            value: left_orig.value,
            positions: left_orig.positions,
            stmts,
        }
    }

    pub fn condition_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, node, text);
        stmts.extend(inner.stmts);
        let mut condition_value = inner.value;
        let mut condition_positions = inner.positions;
        if matches!(arena.value(condition_value), ValueData::ConditionExpr { .. }) {
            return ValueAndStmts {
                value: condition_value,
                positions: condition_positions,
                stmts,
            };
        }
        if more_than_one_address(arena.value(condition_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, condition_value, &condition_positions, &mut stmts);
            condition_value = v;
            condition_positions = p;
        }
        let zero = arena.add_constant("0", reg.number_type_id());
        let binop = BinopExprData::new(condition_value, zero, reg.unknown_type_id(), crate::base::operators::BinaryOperator::Inequality);
        let condition_expr = arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) });
        let mut positions = vec![condition_positions[0]];
        positions.extend(condition_positions);
        positions.push(FullPosition::DEFAULT);
        ValueAndStmts {
            value: condition_expr,
            positions,
            stmts,
        }
    }
}
