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

use super::LoweringEnv;
use super::ValueAndStmts;
use super::ValueTransformer;
use super::lookup::binop_type_id;
use super::lookup::value_type_id_with_reg;
use crate::base::ir::BinopExprData;
use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::operators::token_to_binary_operator;
use crate::base::operators::token_to_unary_operator;
use crate::base::position::FullPosition;
use crate::base::r#type::TypeData;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

#[doc(alias = "isCompoundAssignmentOperator")]
pub fn is_compound_assignment_operator(token: u16) -> bool {
    matches!(token, 64..=78)
}

pub fn more_than_one_address(value: &ValueData) -> bool {
    matches!(
        value,
        ValueData::ConditionExpr { .. }
            | ValueData::NormalBinopExpr { .. }
            | ValueData::InstanceInvokeExpr { .. }
            | ValueData::StaticInvokeExpr { .. }
            | ValueData::PtrInvokeExpr { .. }
            | ValueData::InstanceFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::ArrayRef { .. }
            | ValueData::CastExpr { .. }
            | ValueData::UnopExpr { .. }
    )
}

impl ValueTransformer {
    pub fn binary_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let op_token = n.node_field("operatorToken").unwrap();
        let op_kind = ast.get(op_token).kind;
        let left = n.node_field("left").unwrap();
        let right = n.node_field("right").unwrap();
        if op_kind == 63 {
            let unknown = reg.unknown_type_id();
            return self.assignment_to_value_and_stmts(LoweringEnv { arena, reg, ast, text }, left, Some(right), false, false, unknown);
        }
        if is_compound_assignment_operator(op_kind) {
            return self.compound_assignment_to_value_and_stmts(arena, reg, ast, node, text);
        }
        let binary_position = self.node_position(ast, node, text);
        let mut stmts = Vec::new();
        let left_result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, left, text);
        stmts.extend(left_result.stmts);
        if op_kind == 103 {
            let right_text = get_text(ast, right, text);
            let check_type_id = reg.unclear_reference_type_id(&right_text, None);
            let expr = arena.add_value(ValueData::InstanceOfExpr { op: left_result.value, check_type_id });
            let mut inst_positions = vec![binary_position];
            inst_positions.extend(left_result.positions);
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, expr, &inst_positions, &mut stmts);
            if let ValueData::Local(l) = arena.value_mut(v)
                && l.type_id == 0
            {
                l.type_id = reg.boolean_type_id();
            }
            return ValueAndStmts { value: v, positions: p, stmts };
        }
        let right_result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, right, text);
        stmts.extend(right_result.stmts);
        if op_kind == 27 {
            return ValueAndStmts {
                value: right_result.value,
                positions: vec![binary_position],
                stmts,
            };
        }
        let (value, positions) = match token_to_binary_operator(op_kind) {
            Some(op) => {
                let type_id = binop_type_id(reg, arena, left_result.value, right_result.value, op.as_str());
                let binop = BinopExprData::new(left_result.value, right_result.value, type_id, op);
                let v = if op.is_relational() {
                    arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) })
                } else {
                    arena.add_value(ValueData::NormalBinopExpr { binop: Box::new(binop) })
                };
                let mut pos = vec![binary_position];
                pos.extend(left_result.positions);
                pos.extend(right_result.positions);
                (v, pos)
            }
            None => {
                let v = arena.add_constant("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false));
                (v, vec![binary_position, binary_position])
            }
        };
        ValueAndStmts { value, positions, stmts }
    }

    pub(crate) fn undefined_const(&self, arena: &mut IrArena, reg: &mut Registry) -> ValueId {
        arena.add_constant("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false))
    }

    pub fn prefix_unary_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let operand = n.node_field("operand").unwrap();
        let op_kind = n.int_field("operator").unwrap_or(0) as u16;
        let mut stmts = Vec::new();
        let origin = self.ts_node_to_value_and_stmts(arena, reg, ast, operand, text);
        stmts.extend(origin.stmts.clone());
        let (operand_value, operand_positions) = if more_than_one_address(arena.value(origin.value)) {
            self.generate_assign_stmt_for_value_into(arena, origin.value, &origin.positions, &mut stmts)
        } else {
            (origin.value, origin.positions.clone())
        };
        let prefix_position = self.node_position(ast, node, text);
        if op_kind == 45 || op_kind == 46 {
            let binary_operator = if op_kind == 45 {
                crate::base::operators::BinaryOperator::Addition
            } else {
                crate::base::operators::BinaryOperator::Subtraction
            };
            let one = arena.add_constant("1", reg.number_type_id());
            let binop = BinopExprData::new(operand_value, one, reg.unknown_type_id(), binary_operator);
            let binop_expr = arena.add_value(ValueData::NormalBinopExpr { binop: Box::new(binop) });
            let mut operand_positions_for_stmt = operand_positions.clone();
            operand_positions_for_stmt.push(prefix_position);
            operand_positions_for_stmt.extend(operand_positions.iter().copied());
            operand_positions_for_stmt.push(FullPosition::DEFAULT);
            let assign_stmt = arena.add_stmt(StmtKind::Assign {
                left: operand_value,
                right: binop_expr,
            });
            arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions_for_stmt);
            stmts.push(assign_stmt);
            if operand_value != origin.value {
                let mut last_positions = origin.positions.clone();
                last_positions.extend(operand_positions.iter().copied());
                let last_stmt = arena.add_stmt(StmtKind::Assign {
                    left: origin.value,
                    right: operand_value,
                });
                arena.set_stmt_operand_original_positions(last_stmt, &last_positions);
                stmts.push(last_stmt);
            }
            return ValueAndStmts {
                value: origin.value,
                positions: origin.positions.clone(),
                stmts,
            };
        }
        if op_kind == 39 {
            return ValueAndStmts {
                value: operand_value,
                positions: operand_positions,
                stmts,
            };
        }
        match token_to_unary_operator(op_kind) {
            Some(op) => {
                let type_id = value_type_id_with_reg(arena, reg, origin.value);
                let unop = arena.add_value(ValueData::UnopExpr {
                    op: operand_value,
                    operator: op,
                    type_id,
                });
                let mut positions = vec![prefix_position];
                positions.extend(operand_positions);
                ValueAndStmts { value: unop, positions, stmts }
            }
            None => {
                let v = self.undefined_const(arena, reg);
                ValueAndStmts {
                    value: v,
                    positions: vec![FullPosition::DEFAULT],
                    stmts,
                }
            }
        }
    }

    fn generate_assignment_for_postfix_operator(
        &mut self,
        arena: &mut IrArena,
        ast: &Arena,
        node: NodeId,
        origin_operand_value: ValueId,
        origin_operand_positions: &[FullPosition],
        stmts: &mut Vec<StmtId>,
    ) -> Option<ValueId> {
        let mut parent = ast.get(node).parent;
        let mut parent_child = node;
        while let Some(p) = parent {
            if ast.get(p).kind == 217 {
                parent_child = p;
                parent = ast.get(p).parent;
            } else {
                break;
            }
        }
        let mut should_skip_assignment = false;
        if let Some(p) = parent {
            let pkind = ast.get(p).kind;
            if pkind == 245 {
                should_skip_assignment = true;
            }
            if pkind == 249 && ast.get(p).node_field("condition") != Some(parent_child) {
                should_skip_assignment = true;
            }
        }
        if !should_skip_assignment {
            let (temp_value, _) = self.generate_assign_stmt_for_value_into(arena, origin_operand_value, origin_operand_positions, stmts);
            return Some(temp_value);
        }
        None
    }

    pub fn postfix_unary_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let operand = ast.get(node).node_field("operand").unwrap();
        let op_kind = ast.get(node).int_field("operator").unwrap_or(0) as u16;
        let mut stmts = Vec::new();
        let origin = self.ts_node_to_value_and_stmts(arena, reg, ast, operand, text);
        stmts.extend(origin.stmts.clone());
        let (operand_value, operand_positions) = if more_than_one_address(arena.value(origin.value)) {
            self.generate_assign_stmt_for_value_into(arena, origin.value, &origin.positions, &mut stmts)
        } else {
            (origin.value, origin.positions.clone())
        };
        if op_kind == 45 || op_kind == 46 {
            let mut return_value = self.generate_assignment_for_postfix_operator(arena, ast, node, origin.value, &origin.positions, &mut stmts);
            let binary_operator = if op_kind == 45 {
                crate::base::operators::BinaryOperator::Addition
            } else {
                crate::base::operators::BinaryOperator::Subtraction
            };
            let one = arena.add_constant("1", reg.number_type_id());
            let binop = BinopExprData::new(operand_value, one, reg.unknown_type_id(), binary_operator);
            let binop_expr = arena.add_value(ValueData::NormalBinopExpr { binop: Box::new(binop) });
            let postfix_position = self.node_position(ast, node, text);
            let mut operand_positions_for_stmt = operand_positions.clone();
            operand_positions_for_stmt.push(postfix_position);
            operand_positions_for_stmt.extend(operand_positions.iter().copied());
            operand_positions_for_stmt.push(FullPosition::DEFAULT);
            let assign_stmt = arena.add_stmt(StmtKind::Assign {
                left: operand_value,
                right: binop_expr,
            });
            arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions_for_stmt);
            stmts.push(assign_stmt);
            if operand_value != origin.value {
                let mut last_positions = origin.positions.clone();
                last_positions.extend(operand_positions.iter().copied());
                let last_stmt = arena.add_stmt(StmtKind::Assign {
                    left: origin.value,
                    right: operand_value,
                });
                arena.set_stmt_operand_original_positions(last_stmt, &last_positions);
                stmts.push(last_stmt);
            }
            if return_value.is_none() {
                return_value = Some(origin.value);
            }
            return ValueAndStmts {
                value: return_value.unwrap(),
                positions: origin.positions.clone(),
                stmts,
            };
        }
        let v = self.undefined_const(arena, reg);
        ValueAndStmts {
            value: v,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    pub fn conditional_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        if self.in_builder_method {
            return self.builder_conditional_expression_to_value_and_stmts(arena, reg, ast, node, text);
        }
        let mut stmts = Vec::new();
        let index = self.conditional_operator_no;
        self.conditional_operator_no += 1;
        let condition = ast.get(node).node_field("condition").unwrap();
        let cond_result = self.condition_to_value_and_stmts(arena, reg, ast, condition, text);
        stmts.extend(cond_result.stmts);
        let if_stmt = arena.add_stmt(StmtKind::If { condition_expr: cond_result.value });
        arena.set_stmt_operand_original_positions(if_stmt, &cond_result.positions);
        stmts.push(if_stmt);
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT, index)));
        let when_true = ast.get(node).node_field("whenTrue").unwrap();
        let true_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_true, text);
        stmts.extend(true_result.stmts);
        let result_local = self.generate_temp_local(arena, reg.unknown_type_id());
        let result_position = true_result.positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let mut true_positions = vec![result_position];
        true_positions.extend(true_result.positions.iter().copied());
        let true_stmt = arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: true_result.value,
        });
        arena.set_stmt_operand_original_positions(true_stmt, &true_positions);
        stmts.push(true_stmt);
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT, index)));
        let when_false = ast.get(node).node_field("whenFalse").unwrap();
        let false_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_false, text);
        stmts.extend(false_result.stmts);
        let mut false_positions = vec![result_position];
        false_positions.extend(false_result.positions.iter().copied());
        let false_stmt = arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: false_result.value,
        });
        arena.set_stmt_operand_original_positions(false_stmt, &false_positions);
        stmts.push(false_stmt);
        let false_type = value_type_id_with_reg(arena, reg, false_result.value);
        if let ValueData::Local(local) = arena.value_mut(result_local) {
            if local.type_id == 0 {
                local.type_id = false_type;
            }
        }
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_END_STMT, index)));
        ValueAndStmts {
            value: result_local,
            positions: vec![result_position],
            stmts,
        }
    }

    fn builder_conditional_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let condition = ast.get(node).node_field("condition").unwrap();
        let cond_result = self.condition_to_value_and_stmts(arena, reg, ast, condition, text);
        stmts.extend(cond_result.stmts);
        let (condition_local, condition_positions) = self.generate_assign_stmt_for_value_into(arena, cond_result.value, &cond_result.positions, &mut stmts);
        let position = condition_positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let (_, create_stmts) = self.generate_component_creation_stmts(
            arena,
            reg,
            crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_IF,
            &[condition_local],
            &condition_positions,
            position,
        );
        stmts.extend(create_stmts);
        stmts.push(self.generate_builder_if_branch(arena, reg, 0, Some(position)));
        let when_true = ast.get(node).node_field("whenTrue").unwrap();
        let true_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_true, text);
        stmts.extend(true_result.stmts);
        let result_local = self.generate_temp_local(arena, reg.unknown_type_id());
        let result_position = true_result.positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let mut true_positions = vec![result_position];
        true_positions.extend(true_result.positions.iter().copied());
        let true_stmt = arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: true_result.value,
        });
        arena.set_stmt_operand_original_positions(true_stmt, &true_positions);
        stmts.push(true_stmt);
        let when_false = ast.get(node).node_field("whenFalse").unwrap();
        let false_position = self.node_position(ast, when_false, text);
        stmts.push(self.generate_builder_if_branch(arena, reg, 1, Some(false_position)));
        let false_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_false, text);
        stmts.extend(false_result.stmts);
        let mut false_positions = vec![result_position];
        false_positions.extend(false_result.positions.iter().copied());
        let false_stmt = arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: false_result.value,
        });
        arena.set_stmt_operand_original_positions(false_stmt, &false_positions);
        stmts.push(false_stmt);
        let false_type = value_type_id_with_reg(arena, reg, false_result.value);
        if let ValueData::Local(local) = arena.value_mut(result_local) {
            if local.type_id == 0 {
                local.type_id = false_type;
            }
        }
        stmts.push(self.generate_component_pop_stmt(arena, reg, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_IF, None));
        ValueAndStmts {
            value: result_local,
            positions: vec![result_position],
            stmts,
        }
    }

    pub fn await_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(inner.stmts);
        let (promise_value, promise_positions) = if more_than_one_address(arena.value(inner.value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, inner.value, &inner.positions, &mut stmts);
            let promise_type_id = value_type_id_with_reg(arena, reg, inner.value);
            if let ValueData::Local(l) = arena.value_mut(v) {
                l.type_id = promise_type_id;
            }
            (v, p)
        } else {
            (inner.value, inner.positions)
        };
        let await_expr = arena.add_value(ValueData::AwaitExpr { promise: promise_value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(promise_positions);
        ValueAndStmts { value: await_expr, positions, stmts }
    }

    pub fn yield_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let (yield_value, yield_positions) = match ast.get(node).node_field("expression") {
            Some(expression) => {
                let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
                stmts.extend(inner.stmts);
                (inner.value, inner.positions)
            }
            None => (self.undefined_const(arena, reg), vec![FullPosition::DEFAULT]),
        };
        let yield_expr = arena.add_value(ValueData::YieldExpr { yield_value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(yield_positions);
        ValueAndStmts { value: yield_expr, positions, stmts }
    }

    pub fn delete_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let delete_expr = arena.add_value(ValueData::DeleteExpr { field: inner.value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(inner.positions);
        ValueAndStmts {
            value: delete_expr,
            positions,
            stmts: inner.stmts,
        }
    }

    pub fn void_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(inner.stmts);
        self.generate_assign_stmt_for_value_into(arena, inner.value, &inner.positions, &mut stmts);
        let v = self.undefined_const(arena, reg);
        ValueAndStmts {
            value: v,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    pub fn type_of_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let type_of_expr = arena.add_value(ValueData::TypeOfExpr { op: inner.value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(inner.positions);
        ValueAndStmts {
            value: type_of_expr,
            positions,
            stmts: inner.stmts,
        }
    }

    pub fn as_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], materialize: bool) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let type_node = n.node_field("type").unwrap();
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(inner.stmts);
        let (expr_value, expr_positions) = if materialize && more_than_one_address(arena.value(inner.value)) {
            self.generate_assign_stmt_for_value_into(arena, inner.value, &inner.positions, &mut stmts)
        } else {
            (inner.value, inner.positions)
        };
        let type_id = self.resolve_type_node(arena, reg, ast, type_node, text);
        let cast_expr = arena.add_value(ValueData::CastExpr { op: expr_value, type_id });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(expr_positions);
        ValueAndStmts { value: cast_expr, positions, stmts }
    }
}
