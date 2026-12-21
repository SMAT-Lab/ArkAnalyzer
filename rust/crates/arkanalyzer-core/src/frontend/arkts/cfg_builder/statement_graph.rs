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

use super::CfgBuilder;
use super::SBId;
use crate::base::ir::IrArena;
use crate::base::ir::StmtKind;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

impl CfgBuilder {
    fn ast_node_for_of_in_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let code = "for (...)".to_string();
        self.ast_node_loop_statement(c, last, scope, ast, text, code)
    }

    fn ast_node_break_statement(&mut self, last: SBId, node: NodeId) {
        if let Some(&target) = self.break_stack.last() {
            self.link_abrupt_completion(last, target, "breakStatement", node);
            return;
        }
        panic!("break outside loop/switch");
    }

    fn add_return_in_empty_method(&mut self) {
        if self.stmts[self.entry as usize].next == Some(self.exit) {
            let ret = self.add_sb("returnStatement", "return;".to_string(), None, self.stmts[self.entry as usize].scope_id);
            self.stmts[self.entry as usize].next = Some(ret);
            self.stmts[ret as usize].lasts.insert(self.entry);
            self.stmts[ret as usize].next = Some(self.exit);
            self.stmts[self.exit as usize].lasts.clear();
            self.stmts[self.exit as usize].lasts.insert(ret);
        }
    }

    fn ast_node_while_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let condition = ast.get(c).node_field("expression").unwrap();
        let code = format!("while ({})", get_text(ast, condition, text));
        self.ast_node_loop_statement(c, last, scope, ast, text, code)
    }

    fn ast_node_do_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let loopstm = self.add_sb("loopStatement", String::new(), Some(c), scope);
        self.loop_stack.push(loopstm);
        let loop_exit = self.add_sb("loopExit", String::new(), Some(c), scope);
        self.exits.push(loop_exit);
        self.break_stack.push(loop_exit);
        self.stmts[loopstm as usize].next_f = Some(loop_exit);
        self.stmts[loop_exit as usize].lasts.insert(loopstm);
        let condition = ast.get(c).node_field("expression").unwrap();
        self.stmts[loopstm as usize].code = format!("while ({})", get_text(ast, condition, text));
        self.stmts[loopstm as usize].is_do_while = true;
        self.stmts[loopstm as usize].has_do_while_body = false;
        let body = ast.get(c).node_field("statement").unwrap();
        let body_nodes = if ast.get(body).kind == 242 { ast.get(body).nodes_field("statements") } else { vec![body] };
        self.walk_ast(last, loopstm, &body_nodes, ast, text);
        let last_type = self.stmts[last as usize].type_tag.clone();
        if last_type == "ifStatement" || last_type == "loopStatement" {
            let next_t = self.stmts[last as usize].next_t;
            self.stmts[loopstm as usize].next_t = next_t;
            if let Some(nt) = next_t {
                self.stmts[nt as usize].lasts.insert(loopstm);
            }
        } else {
            let next = self.stmts[last as usize].next;
            self.stmts[loopstm as usize].next_t = next;
            if let Some(n) = next {
                self.stmts[n as usize].lasts.insert(loopstm);
            }
        }
        let next_t = self.stmts[loopstm as usize].next_t;
        if let Some(nt) = next_t {
            if nt != loopstm {
                self.stmts[loopstm as usize].has_do_while_body = true;
                self.stmts[nt as usize].is_do_while = true;
                self.stmts[loopstm as usize].do_statement = Some(nt);
            }
        }
        self.break_stack.pop();
        self.loop_stack.pop();
        loop_exit
    }

    fn handle_builder(&mut self, body_stmts: &[NodeId], ast: &Arena, text: &[u16]) {
        let mut last = self.entry;
        for &stmt in body_stmts {
            let code = arkanalyzer_parser::utilities::get_text(ast, stmt, text);
            let sb = self.add_sb("statement", code, Some(stmt), 0);
            self.stmts[last as usize].next = Some(sb);
            self.stmts[sb as usize].lasts.insert(last);
            last = sb;
        }
        self.stmts[last as usize].next = Some(self.exit);
        self.stmts[self.exit as usize].lasts.insert(last);
    }

    pub fn walk_ast(&mut self, mut last: SBId, next: SBId, nodes: &[NodeId], ast: &Arena, text: &[u16]) {
        let scope = self.scopes_count;
        self.scopes_count += 1;
        for &c in nodes {
            let kind = ast.get(c).kind;
            if kind == 244 || kind == 245 || kind == 258 || kind == 268 || kind == 168 {
                let s = self.add_sb("statement", get_text(ast, c, text), Some(c), scope);
                self.judge_last_type(s, last);
                last = s;
            } else if kind == 263 {
                let s = self.add_sb("functionDeclarationStatement", get_text(ast, c, text), Some(c), scope);
                self.judge_last_type(s, last);
                last = s;
            } else if kind == 264 {
                let s = self.add_sb("classDeclarationStatement", get_text(ast, c, text), Some(c), scope);
                self.judge_last_type(s, last);
                last = s;
            } else if kind == 254 {
                let s = self.add_sb("returnStatement", get_text(ast, c, text), Some(c), scope);
                self.judge_last_type(s, last);
                last = s;
                break;
            } else if kind == 242 {
                let block_exit = self.add_sb("blockExit", String::new(), Some(c), scope);
                self.exits.push(block_exit);
                let inner = ast.get(c).nodes_field("statements");
                self.walk_ast(last, block_exit, &inner, ast, text);
                last = block_exit;
            } else if kind == 246 {
                last = self.ast_node_if_statement(c, last, scope, ast, text);
            } else if kind == 248 {
                last = self.ast_node_while_statement(c, last, scope, ast, text);
            } else if kind == 249 {
                last = self.ast_node_for_statement(c, last, scope, ast, text);
            } else if kind == 257 {
                last = self.ast_node_labeled_statement(c, last, scope, ast, text);
            } else if kind == 247 {
                last = self.ast_node_do_statement(c, last, scope, ast, text);
            } else if kind == 256 {
                last = self.ast_node_switch_statement(c, last, scope, ast, text);
            } else if kind == 259 {
                last = self.ast_node_try_statement(c, last, scope, ast, text);
            } else if kind == 253 {
                self.ast_node_break_statement(last, c);
                return;
            } else if kind == 252 {
                let last_loop = *self.loop_stack.last().expect("continue outside loop");
                self.link_abrupt_completion(last, last_loop, "continueStatement", c);
                return;
            } else if kind == 250 || kind == 251 {
                last = self.ast_node_for_of_in_statement(c, last, scope, ast, text);
            } else if kind == 280 {
                last = self.ast_node_expression_statement(c, last, scope, ast, text);
            }
        }
        let last_type = self.stmts[last as usize].type_tag.clone();
        if last_type != "breakStatement" && last_type != "continueStatement" && last_type != "returnStatement" {
            self.stmts[last as usize].next = Some(next);
            self.stmts[next as usize].lasts.insert(last);
        }
    }

    fn ast_node_labeled_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let Some(inner) = ast.get(c).node_field("statement") else {
            return last;
        };
        let label_exit = self.add_sb("labelExit", String::new(), Some(c), scope);
        self.exits.push(label_exit);
        self.break_stack.push(label_exit);
        self.walk_ast(last, label_exit, &[inner], ast, text);
        self.break_stack.pop();
        label_exit
    }

    fn ast_node_expression_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let Some(expr) = ast.get(c).node_field("expression") else {
            return last;
        };
        let expr_kind = ast.get(expr).kind;
        if expr_kind != 214 && expr_kind != 210 {
            return last;
        }
        let s = self.add_sb("statement", get_text(ast, c, text), Some(c), scope);
        self.judge_last_type(s, last);
        s
    }

    fn ast_node_loop_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16], code: String) -> SBId {
        let loopstm = self.add_sb("loopStatement", String::new(), Some(c), scope);
        self.loop_stack.push(loopstm);
        self.judge_last_type(loopstm, last);
        let loop_exit = self.add_sb("loopExit", String::new(), Some(c), scope);
        self.exits.push(loop_exit);
        self.break_stack.push(loop_exit);
        self.stmts[loopstm as usize].next_f = Some(loop_exit);
        self.stmts[loop_exit as usize].lasts.insert(loopstm);
        self.stmts[loopstm as usize].code = code;
        let body = ast.get(c).node_field("statement").unwrap();
        let body_nodes = if ast.get(body).kind == 242 { ast.get(body).nodes_field("statements") } else { vec![body] };
        self.walk_ast(loopstm, loopstm, &body_nodes, ast, text);
        if self.stmts[loopstm as usize].next_f.is_none() {
            self.stmts[loopstm as usize].next_f = Some(loop_exit);
            self.stmts[loop_exit as usize].lasts.insert(loopstm);
        }
        if self.stmts[loopstm as usize].next_t.is_none() {
            self.stmts[loopstm as usize].next_t = Some(loop_exit);
            self.stmts[loop_exit as usize].lasts.insert(loopstm);
        }
        self.break_stack.pop();
        self.loop_stack.pop();
        loop_exit
    }

    fn ast_node_switch_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let switchstm = self.add_sb("switchStatement", String::new(), Some(c), scope);
        self.judge_last_type(switchstm, last);
        let switch_exit = self.add_sb("switchExit", String::new(), None, scope);
        self.exits.push(switch_exit);
        self.break_stack.push(switch_exit);
        self.stmts[switch_exit as usize].lasts.insert(switchstm);
        let expr = ast.get(c).node_field("expression").unwrap();
        self.stmts[switchstm as usize].code = format!("switch ({})", get_text(ast, expr, text));
        let case_block = ast.get(c).node_field("caseBlock").unwrap();
        let clauses = ast.get(case_block).nodes_field("clauses");
        let num_clauses = clauses.len();
        let mut last_case_exit: Option<SBId> = None;
        for (i, &clause) in clauses.iter().enumerate() {
            let is_case = ast.get(clause).kind == 298;
            let casestm_code = if is_case {
                let case_expr = ast.get(clause).node_field("expression").unwrap();
                format!("case {}:", get_text(ast, case_expr, text))
            } else {
                "default:".to_string()
            };
            let casestm = self.add_sb("statement", casestm_code.clone(), Some(clause), scope);
            self.stmts[casestm as usize].ast_is_case = true;
            self.stmts[switchstm as usize].nexts.push(casestm);
            self.stmts[casestm as usize].lasts.insert(switchstm);
            let case_exit = self.add_sb("caseExit", String::new(), None, scope);
            self.exits.push(case_exit);
            let clause_stmts = ast.get(clause).nodes_field("statements");
            self.walk_ast(casestm, case_exit, &clause_stmts, ast, text);
            let casestm_next = self.stmts[casestm as usize].next;
            if is_case {
                let case_expr = ast.get(clause).node_field("expression").unwrap();
                let case_position = self.case_position(ast, case_expr, text);
                self.stmts[switchstm as usize].switch_case_positions.push(case_position);
                self.stmts[switchstm as usize].switch_case_labels.push(casestm_code.clone());
                self.stmts[switchstm as usize].switch_cases.extend(casestm_next);
            } else {
                self.stmts[switchstm as usize].switch_default = casestm_next;
            }
            if let Some(cn) = casestm_next {
                let last_idx = self.stmts[switchstm as usize].nexts.len() - 1;
                self.stmts[switchstm as usize].nexts[last_idx] = cn;
                let casestm_lasts: Vec<SBId> = self.stmts[casestm as usize].lasts.iter().copied().collect();
                self.stmts[cn as usize].lasts.extend(casestm_lasts);
                self.stmts[cn as usize].lasts.shift_remove(&casestm);
            }
            if let Some(lce) = last_case_exit {
                self.link_case_exit(lce, casestm_next);
            }
            last_case_exit = Some(case_exit);
            if i == num_clauses - 1 {
                self.stmts[case_exit as usize].next = Some(switch_exit);
                self.stmts[switch_exit as usize].lasts.insert(case_exit);
            }
        }
        self.break_stack.pop();
        switch_exit
    }

    fn case_position(&self, ast: &Arena, case_expr: NodeId, text: &[u16]) -> crate::base::position::FullPosition {
        if self.line_starts.is_empty() {
            return crate::base::position::FullPosition::DEFAULT;
        }
        crate::frontend::arkts::builder::method_builder::full_position_from_node(ast, case_expr, text, &self.line_starts)
    }

    fn link_case_exit(&mut self, lce: SBId, casestm_next: Option<SBId>) {
        self.stmts[lce as usize].next = casestm_next;
        if let Some(cn) = casestm_next {
            self.stmts[cn as usize].lasts.insert(lce);
        }
    }

    fn ast_node_try_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let trystm = self.add_sb("tryStatement", "try".to_string(), Some(c), scope);
        self.judge_last_type(trystm, last);
        let try_exit = self.add_sb("tryExit", String::new(), Some(c), scope);
        self.exits.push(try_exit);
        self.stmts[trystm as usize].try_exit = Some(try_exit);
        let try_block = ast.get(c).node_field("tryBlock").unwrap();
        let try_stmts = ast.get(try_block).nodes_field("statements");
        self.walk_ast(trystm, try_exit, &try_stmts, ast, text);
        let try_first = self.stmts[trystm as usize].next;
        self.stmts[trystm as usize].try_first = try_first;
        if let Some(tf) = try_first {
            self.stmts[tf as usize].lasts.insert(trystm);
        }
        if let Some(catch_clause) = ast.get(c).node_field("catchClause") {
            let mut catch_text = "catch".to_string();
            if let Some(var_decl) = ast.get(catch_clause).node_field("variableDeclaration") {
                catch_text += &format!("({})", get_text(ast, var_decl, text));
            }
            let catch_or_not = self.add_sb("catchOrNot", catch_text.clone(), Some(c), scope);
            let catch_exit = self.add_sb("catch exit", String::new(), Some(c), scope);
            self.stmts[catch_or_not as usize].next_f = Some(catch_exit);
            self.stmts[catch_exit as usize].lasts.insert(catch_or_not);
            let catch_block = ast.get(catch_clause).node_field("block").unwrap();
            let catch_stmts = ast.get(catch_block).nodes_field("statements");
            self.walk_ast(catch_or_not, catch_exit, &catch_stmts, ast, text);
            if self.stmts[catch_or_not as usize].next_t.is_none() {
                self.stmts[catch_or_not as usize].next_t = Some(catch_exit);
                self.stmts[catch_exit as usize].lasts.insert(catch_or_not);
            }
            let catch_next_t = self.stmts[catch_or_not as usize].next_t.unwrap();
            let catch_scope = self.stmts[catch_next_t as usize].scope_id;
            let catch_statement = self.add_sb("statement", catch_text, Some(catch_clause), catch_scope);
            self.stmts[catch_statement as usize].next = Some(catch_next_t);
            self.stmts[trystm as usize].catch_statement = Some(catch_statement);
            self.stmts[catch_statement as usize].lasts.insert(trystm);
            let catch_error = match ast.get(catch_clause).node_field("variableDeclaration") {
                Some(var_decl) => get_text(ast, var_decl, text),
                None => "Error".to_string(),
            };
            self.stmts[trystm as usize].catch_error = catch_error;
        }
        let final_stmt = self.add_sb("statement", "finally".to_string(), Some(c), scope);
        let final_exit = self.add_sb("finallyExit", String::new(), Some(c), scope);
        self.exits.push(final_exit);
        let finally_stmts = ast.get(c).node_field("finallyBlock").map(|fb| ast.get(fb).nodes_field("statements")).unwrap_or_default();
        if !finally_stmts.is_empty() {
            self.walk_ast(final_stmt, final_exit, &finally_stmts, ast, text);
        } else {
            let dummy_scope = self.scopes_count;
            self.scopes_count += 1;
            let dummy_finally = self.add_sb("statement", "dummyFinally".to_string(), Some(c), dummy_scope);
            self.stmts[final_stmt as usize].next = Some(dummy_finally);
            self.stmts[dummy_finally as usize].lasts.insert(final_stmt);
            self.stmts[dummy_finally as usize].next = Some(final_exit);
            self.stmts[final_exit as usize].lasts.insert(dummy_finally);
        }
        let final_next = self.stmts[final_stmt as usize].next;
        self.stmts[trystm as usize].finally_statement = final_next;
        self.stmts[try_exit as usize].next = final_next;
        if let Some(fn_) = final_next {
            self.stmts[fn_ as usize].lasts.insert(try_exit);
        }
        self.stmts[trystm as usize].next = Some(final_exit);
        self.stmts[final_exit as usize].lasts.insert(trystm);
        final_exit
    }

    #[doc(alias = "buildStatementGraph")]
    pub fn build_statement_graph(&mut self, body_stmts: &[NodeId], ast: &Arena, text: &[u16]) {
        let mut stmts: Vec<NodeId> = Vec::new();
        if let Some(root) = self.ast_root {
            stmts.extend(ast.get(root).nodes_field("parameters").into_iter().filter(|p| ast.get(*p).node_field("initializer").is_some()));
        }
        stmts.extend_from_slice(body_stmts);
        if self.in_builder_method {
            self.handle_builder(&stmts, ast, text);
        } else {
            self.walk_ast(self.entry, self.exit, &stmts, ast, text);
        }
        self.add_return_in_empty_method();
        self.delete_exit();
        self.cfg_builder_to_array(self.entry);
        self.build_blocks();
        self.build_blocks_next_last();
        self.add_return_stmt(ast);
    }

    fn link_abrupt_completion(&mut self, last: SBId, target: SBId, kind: &str, node: NodeId) {
        if !self.stmts[last as usize].is_try() && self.stmts[last as usize].type_tag != "catchOrNot" {
            self.judge_last_type(target, last);
            self.stmts[target as usize].lasts.insert(last);
            return;
        }
        let code = if kind == "breakStatement" { "break" } else { "continue" };
        let abrupt = self.add_sb(kind, code.to_string(), Some(node), self.stmts[last as usize].scope_id);
        self.judge_last_type(abrupt, last);
        self.stmts[abrupt as usize].next = Some(target);
        self.stmts[target as usize].lasts.insert(abrupt);
    }

    pub(super) fn generate_return_stmt(&self, arena: &mut IrArena, reg: &mut Registry, it: &crate::frontend::arkts::lowering::ir_transformer::IrTransformer) -> crate::base::ir::StmtId {
        let Some(sig_id) = self.declaring_method_sig_id else {
            return arena.add_stmt(StmtKind::ReturnVoid);
        };
        let Some(sig) = reg.method_sig_canonicalizer.get(sig_id as usize) else {
            return arena.add_stmt(StmtKind::ReturnVoid);
        };
        let name = sig.method_sub_signature.method_name.to_string();
        if name == crate::base::names::source::CONSTRUCTOR_NAME {
            let this_type = match arena.value(it.vt.this_local) {
                crate::base::ir::ValueData::Local(l) => l.type_id,
                _ => 0,
            };
            if let Some(s) = reg.method_sig_canonicalizer.get_mut(sig_id as usize) {
                s.method_sub_signature.return_type_id = this_type;
            }
            return arena.add_stmt(StmtKind::Return { op: it.vt.this_local });
        }
        let ret_id = sig.method_sub_signature.return_type_id;
        let (asterisk, is_async) = match reg.method_sig_canonicalizer.get_model(sig_id as usize) {
            Some(m) => (m.get_asterisk_token(), m.base.contains_modifier(crate::model::ark_base_model::modifier_type::ASYNC)),
            None => (false, false),
        };
        if ret_id == reg.unknown_type_id() && !asterisk {
            let new_ret = if is_async { async_return_type(reg) } else { reg.void_type_id() };
            if let Some(s) = reg.method_sig_canonicalizer.get_mut(sig_id as usize) {
                s.method_sub_signature.return_type_id = new_ret;
            }
        }
        arena.add_stmt(StmtKind::ReturnVoid)
    }

    fn ast_node_for_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let code = "for (...)".to_string();
        self.ast_node_loop_statement(c, last, scope, ast, text, code)
    }

    fn ast_node_if_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let ifstm = self.add_sb("ifStatement", String::new(), Some(c), scope);
        self.judge_last_type(ifstm, last);
        let ifexit = self.add_sb("ifExit", String::new(), Some(c), scope);
        self.exits.push(ifexit);
        let condition = ast.get(c).node_field("expression").unwrap();
        let cond_text = get_text(ast, condition, text);
        self.stmts[ifstm as usize].code = format!("if ({})", cond_text);
        let then_stmt = ast.get(c).node_field("thenStatement").unwrap();
        let then_nodes = if ast.get(then_stmt).kind == 242 {
            ast.get(then_stmt).nodes_field("statements")
        } else {
            vec![then_stmt]
        };
        self.walk_ast(ifstm, ifexit, &then_nodes, ast, text);
        if self.stmts[ifstm as usize].next_t.is_none() {
            self.stmts[ifstm as usize].next_t = Some(ifexit);
            self.stmts[ifexit as usize].lasts.insert(ifstm);
        }
        if let Some(else_stmt) = ast.get(c).node_field("elseStatement") {
            let else_nodes = if ast.get(else_stmt).kind == 242 {
                ast.get(else_stmt).nodes_field("statements")
            } else {
                vec![else_stmt]
            };
            self.walk_ast(ifstm, ifexit, &else_nodes, ast, text);
        }
        if self.stmts[ifstm as usize].next_f.is_none() {
            self.stmts[ifstm as usize].next_f = Some(ifexit);
            self.stmts[ifexit as usize].lasts.insert(ifstm);
        }
        ifexit
    }
}

fn async_return_type(reg: &mut Registry) -> u32 {
    match crate::sdk::get_sdk_global(reg, crate::base::names::source::PROMISE) {
        Some(crate::registry::SdkGlobal::Class(class_sig_id)) => match reg.class_sig_canonicalizer.get(class_sig_id as usize) {
            Some(psig) => reg.class_type_id(&psig, None),
            None => {
                let void_id = reg.void_type_id();
                reg.unclear_reference_type_id(crate::base::names::source::PROMISE, Some(vec![void_id]))
            }
        },
        _ => {
            let void_id = reg.void_type_id();
            reg.unclear_reference_type_id(crate::base::names::source::PROMISE, Some(vec![void_id]))
        }
    }
}
