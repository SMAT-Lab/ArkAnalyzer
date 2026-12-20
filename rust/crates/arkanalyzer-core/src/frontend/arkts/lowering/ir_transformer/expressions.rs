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

use super::DUMMY_IF_OPERATOR_AND_SIGNAL;
use super::DUMMY_IF_OPERATOR_END;
use super::DUMMY_IF_OPERATOR_OR_SIGNAL;
use super::IrTransformer;
use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

impl IrTransformer {
    pub(super) fn process_logical_binary_expr_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        self.process_logical_binary_expr_depth(arena, reg, ast, node, text, 0)
    }

    fn process_logical_binary_expr_depth(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], depth: u32) -> Vec<StmtId> {
        let mut expr = node;
        if ast.get(expr).kind == 217 {
            expr = ast.get(expr).node_field("expression").unwrap();
        }
        if ast.get(expr).kind != 227 {
            return self.condition_to_stmts(arena, reg, ast, expr, text);
        }
        let op_token = ast.get(expr).node_field("operatorToken").unwrap();
        let op_kind = ast.get(op_token).kind;
        if op_kind != 55 && op_kind != 56 {
            return self.condition_to_stmts(arena, reg, ast, expr, text);
        }
        let left = ast.get(expr).node_field("left").unwrap();
        let right = ast.get(expr).node_field("right").unwrap();
        let mut stmts = self.process_logical_binary_expr_depth(arena, reg, ast, left, text, depth + 1);
        let signal = if op_kind == 55 { DUMMY_IF_OPERATOR_AND_SIGNAL } else { DUMMY_IF_OPERATOR_OR_SIGNAL };
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", signal, depth)));
        stmts.extend(self.process_logical_binary_expr_depth(arena, reg, ast, right, text, depth + 1));
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", DUMMY_IF_OPERATOR_END, depth)));
        stmts
    }
}
