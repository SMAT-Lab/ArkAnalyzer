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

use super::IrTransformer;
use crate::base::ir::BinopExprData;
use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::position::FullPosition;
use crate::frontend::arkts::lowering::value_transformer::is_compound_assignment_operator;
use crate::frontend::arkts::lowering::value_transformer::more_than_one_address;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

pub fn should_generate_extra_assign_stmt(ast: &Arena, node: NodeId) -> bool {
    let kind = ast.get(node).kind;
    if kind == 217 {
        let inner = ast.get(node).node_field("expression").unwrap();
        return should_generate_extra_assign_stmt(ast, inner);
    }
    if kind == 227 {
        let op_token = ast.get(node).node_field("operatorToken").unwrap();
        let op_kind = ast.get(op_token).kind;
        if op_kind == 63 || is_compound_assignment_operator(op_kind) {
            return false;
        }
    }
    if kind == 223 || kind == 214 || kind == 213 || kind == 220 {
        return false;
    }
    if kind == 225 || kind == 226 {
        let op = ast.get(node).int_field("operator").unwrap_or(0) as u16;
        if op == 45 || op == 46 {
            return false;
        }
    }
    true
}

impl IrTransformer {
    pub fn generate_if_stmt_for_values(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        left_value: crate::base::ir::ValueId,
        right_value: crate::base::ir::ValueId,
        left_positions: &[FullPosition],
        right_positions: &[FullPosition],
    ) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        let mut left = left_value;
        let mut right = right_value;
        let mut left_positions = left_positions.to_vec();
        let mut right_positions = right_positions.to_vec();
        if more_than_one_address(arena.value(left)) {
            let (v, p) = self.vt.generate_assign_stmt_for_value_into(arena, left, &left_positions, &mut stmts);
            left = v;
            left_positions = p;
        }
        if more_than_one_address(arena.value(right)) {
            let (v, p) = self.vt.generate_assign_stmt_for_value_into(arena, right, &right_positions, &mut stmts);
            right = v;
            right_positions = p;
        }
        let binop = BinopExprData::new(left, right, reg.unknown_type_id(), crate::base::operators::BinaryOperator::Equality);
        let cond = arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) });
        let mut condition_positions = left_positions.clone();
        condition_positions.extend(right_positions.iter().copied());
        let if_stmt = arena.add_stmt(StmtKind::If { condition_expr: cond });
        arena.set_stmt_operand_original_positions(if_stmt, &condition_positions);
        let origin = right_positions
            .iter()
            .find(|p| **p != FullPosition::DEFAULT)
            .or_else(|| left_positions.iter().find(|p| **p != FullPosition::DEFAULT));
        if let Some(origin) = origin {
            arena.stmt_mut(if_stmt).common.set_origin_full_position(*origin);
        }
        stmts.push(if_stmt);
        stmts
    }
}
