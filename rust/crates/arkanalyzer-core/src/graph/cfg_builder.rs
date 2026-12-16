#![allow(clippy::too_many_arguments)]

use crate::base::ir::{InvokeExprData, IrArena, StmtId, StmtKind, ValueData};
use crate::common::ir_transformer::IrTransformer;
use crate::common::registry::Registry;
use crate::graph::cfg::{BasicBlock, Cfg};
use crate::model::ark_class::ArkClass;
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::get_text;
use indexmap::IndexSet;

pub type SBId = u32;
pub type BBId = u32;

#[derive(Clone, Debug)]
pub struct StmtBuilder {
    pub type_tag: String,
    pub code: String,
    pub ast_node: Option<NodeId>,
    pub scope_id: u32,
    pub next: Option<SBId>,
    pub lasts: IndexSet<SBId>,
    pub next_t: Option<SBId>,
    pub next_f: Option<SBId>,
    pub nexts: Vec<SBId>,
    pub block: Option<BBId>,
    pub walked: bool,
    pub index: u32,
    pub pass_times: u32,
    pub is_do_while: bool,
    pub has_do_while_body: bool,
    pub try_first: Option<SBId>,
    pub catch_statement: Option<SBId>,
    pub finally_statement: Option<SBId>,
    pub try_exit: Option<SBId>,
    pub catch_error: String,
    pub after_switch: Option<SBId>,
    pub after_final: Option<SBId>,
    pub do_statement: Option<SBId>,
    pub switch_cases: Vec<SBId>,
    pub switch_case_positions: Vec<crate::base::position::FullPosition>,
    pub switch_case_labels: Vec<String>,
    pub switch_default: Option<SBId>,
    pub ast_is_case: bool,
}

impl StmtBuilder {
    fn new(type_tag: &str, code: String, ast_node: Option<NodeId>, scope_id: u32) -> Self {
        Self {
            type_tag: type_tag.to_string(),
            code,
            ast_node,
            scope_id,
            next: None,
            lasts: IndexSet::new(),
            next_t: None,
            next_f: None,
            nexts: Vec::new(),
            block: None,
            walked: false,
            index: 0,
            pass_times: 0,
            is_do_while: false,
            has_do_while_body: false,
            try_first: None,
            catch_statement: None,
            finally_statement: None,
            try_exit: None,
            catch_error: String::new(),
            after_switch: None,
            after_final: None,
            do_statement: None,
            switch_cases: Vec::new(),
            switch_case_positions: Vec::new(),
            switch_case_labels: Vec::new(),
            switch_default: None,
            ast_is_case: false,
        }
    }

    pub fn is_condition(&self) -> bool {
        self.type_tag == "ifStatement" || self.type_tag == "loopStatement" || self.type_tag == "catchOrNot"
    }
    pub fn is_switch(&self) -> bool {
        self.type_tag == "switchStatement"
    }
    pub fn is_try(&self) -> bool {
        self.type_tag == "tryStatement"
    }
}

#[derive(Clone, Debug)]
pub struct BlockBuilder {
    pub id: BBId,
    pub stmts: Vec<SBId>,
    pub nexts: Vec<BBId>,
    pub lasts: Vec<BBId>,
}

pub struct CfgBuilder {
    pub stmts: Vec<StmtBuilder>,
    pub blocks: Vec<BlockBuilder>,
    pub entry: SBId,
    pub exit: SBId,
    pub exits: Vec<SBId>,
    pub loop_stack: Vec<SBId>,
    pub break_stack: Vec<SBId>,
    pub statement_array: Vec<SBId>,
    pub scopes_count: u32,
    pub empty_body: bool,
    pub declaring_method_sig_id: Option<u32>,
    pub line_starts: std::rc::Rc<Vec<u32>>,
    pub in_builder_method: bool,
    pub nested_methods: Vec<(crate::model::ark_method::ArkMethod, Cfg)>,
    pub nested_classes: Vec<(crate::model::ark_class::ArkClass, Vec<Cfg>)>,
    pub ast_root: Option<NodeId>,
    pub declaring_class: Option<ArkClass>,
}

impl CfgBuilder {
    pub fn new() -> Self {
        let mut stmts = Vec::new();
        let entry = 0;
        stmts.push(StmtBuilder::new("entry", String::new(), None, 0));
        let exit = 1;
        stmts.push(StmtBuilder::new("exit", "return;".to_string(), None, 0));
        Self {
            stmts,
            blocks: Vec::new(),
            entry,
            exit,
            exits: Vec::new(),
            loop_stack: Vec::new(),
            break_stack: Vec::new(),
            statement_array: Vec::new(),
            scopes_count: 0,
            empty_body: false,
            declaring_method_sig_id: None,
            line_starts: std::rc::Rc::new(Vec::new()),
            in_builder_method: false,
            nested_methods: Vec::new(),
            nested_classes: Vec::new(),
            ast_root: None,
            declaring_class: None,
        }
    }

    fn add_sb(&mut self, type_tag: &str, code: String, ast_node: Option<NodeId>, scope_id: u32) -> SBId {
        let id = self.stmts.len() as SBId;
        self.stmts.push(StmtBuilder::new(type_tag, code, ast_node, scope_id));
        id
    }

    fn judge_last_type(&mut self, s: SBId, last: SBId) {
        let last_type = self.stmts[last as usize].type_tag.clone();
        if last_type == "ifStatement" {
            if self.stmts[last as usize].next_t.is_none() {
                self.stmts[last as usize].next_t = Some(s);
            } else {
                self.stmts[last as usize].next_f = Some(s);
            }
            self.stmts[s as usize].lasts.insert(last);
        } else if last_type == "loopStatement" || last_type == "catchOrNot" {
            self.stmts[last as usize].next_t = Some(s);
            self.stmts[s as usize].lasts.insert(last);
        } else {
            self.stmts[last as usize].next = Some(s);
            self.stmts[s as usize].lasts.insert(last);
        }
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
                let body = ast.get(c).node_field("statement");
                if let Some(inner) = body {
                    let label_exit = self.add_sb("labelExit", String::new(), Some(c), scope);
                    self.exits.push(label_exit);
                    self.break_stack.push(label_exit);
                    self.walk_ast(last, label_exit, &[inner], ast, text);
                    self.break_stack.pop();
                    last = label_exit;
                }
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
                if let Some(expr) = ast.get(c).node_field("expression") {
                    let expr_kind = ast.get(expr).kind;
                    if expr_kind == 214 || expr_kind == 210 {
                        let s = self.add_sb("statement", get_text(ast, c, text), Some(c), scope);
                        self.judge_last_type(s, last);
                        last = s;
                    }
                }
            }
        }
        let last_type = self.stmts[last as usize].type_tag.clone();
        if last_type != "breakStatement" && last_type != "continueStatement" && last_type != "returnStatement" {
            self.stmts[last as usize].next = Some(next);
            self.stmts[next as usize].lasts.insert(last);
        }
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

    fn ast_node_while_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let condition = ast.get(c).node_field("expression").unwrap();
        let code = format!("while ({})", get_text(ast, condition, text));
        self.ast_node_loop_statement(c, last, scope, ast, text, code)
    }

    fn ast_node_for_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let code = "for (...)".to_string();
        self.ast_node_loop_statement(c, last, scope, ast, text, code)
    }

    fn ast_node_for_of_in_statement(&mut self, c: NodeId, last: SBId, scope: u32, ast: &Arena, text: &[u16]) -> SBId {
        let code = "for (...)".to_string();
        self.ast_node_loop_statement(c, last, scope, ast, text, code)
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
                let case_position = if self.line_starts.is_empty() {
                    crate::base::position::FullPosition::DEFAULT
                } else {
                    crate::model::builder::method_builder::full_position_from_node(ast, case_expr, text, &self.line_starts)
                };
                self.stmts[switchstm as usize].switch_case_positions.push(case_position);
                self.stmts[switchstm as usize].switch_case_labels.push(casestm_code.clone());
                if let Some(cn) = casestm_next {
                    self.stmts[switchstm as usize].switch_cases.push(cn);
                }
            } else {
                self.stmts[switchstm as usize].switch_default = casestm_next;
            }
            if let Some(cn) = casestm_next {
                let last_idx = self.stmts[switchstm as usize].nexts.len() - 1;
                self.stmts[switchstm as usize].nexts[last_idx] = cn;
                let casestm_lasts: Vec<SBId> = self.stmts[casestm as usize].lasts.iter().copied().collect();
                for s in casestm_lasts {
                    self.stmts[cn as usize].lasts.insert(s);
                }
                self.stmts[cn as usize].lasts.shift_remove(&casestm);
            }
            if let Some(lce) = last_case_exit {
                self.stmts[lce as usize].next = casestm_next;
                if let Some(cn) = casestm_next {
                    self.stmts[cn as usize].lasts.insert(lce);
                }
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

    fn delete_exit_default(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        self.stmts[last as usize].next = exit_next;
        if let Some(en) = exit_next {
            self.stmts[en as usize].lasts.shift_remove(&exit);
            self.stmts[en as usize].lasts.insert(last);
        }
    }

    fn delete_exit_after_condition(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        if self.stmts[last as usize].next_t == Some(exit) {
            self.stmts[last as usize].next_t = exit_next;
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.shift_remove(&exit);
                self.stmts[en as usize].lasts.insert(last);
            }
        } else if self.stmts[last as usize].next_f == Some(exit) {
            self.stmts[last as usize].next_f = exit_next;
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.shift_remove(&exit);
                self.stmts[en as usize].lasts.insert(last);
            }
        }
    }

    fn delete_exit_after_switch(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        if self.stmts[exit as usize].type_tag == "switchExit" {
            self.stmts[last as usize].after_switch = exit_next;
        }
        if let Some(en) = exit_next {
            self.stmts[en as usize].lasts.shift_remove(&exit);
        }
        self.stmts[last as usize].nexts.retain(|&item| item != exit);
        if self.stmts[last as usize].nexts.is_empty() {
            self.stmts[last as usize].next = exit_next;
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.insert(last);
            }
        }
        let exit_next_type = exit_next.map(|en| self.stmts[en as usize].type_tag.clone()).unwrap_or_default();
        if self.stmts[last as usize].switch_default.is_none() && !self.stmts[last as usize].nexts.is_empty() && exit_next_type == "exit" {
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.insert(last);
            }
            self.stmts[last as usize].next = exit_next;
        }
    }

    fn delete_exit_for_last(&mut self, last: SBId, exit: SBId) {
        if self.stmts[last as usize].is_condition() {
            self.delete_exit_after_condition(last, exit);
        } else if self.stmts[last as usize].is_switch() {
            self.delete_exit_after_switch(last, exit);
        } else if self.stmts[last as usize].is_try() && self.stmts[exit as usize].type_tag == "finallyExit" {
            self.delete_exit_after_try(last, exit);
        } else {
            self.delete_exit_default(last, exit);
        }
    }

    fn delete_exit_after_try(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        self.stmts[last as usize].after_final = exit_next;
        let try_first = self.stmts[last as usize].try_first;
        let try_first_is_exit = try_first.map(|tf| self.stmts[tf as usize].type_tag.contains("Exit")).unwrap_or(false);
        if try_first.is_some() && !try_first_is_exit {
            self.stmts[last as usize].next = try_first;
        } else {
            self.stmts[last as usize].next = self.stmts[last as usize].finally_statement;
        }
        self.stmts[exit as usize].lasts.shift_remove(&last);
    }

    fn delete_exit(&mut self) {
        let exits = self.exits.clone();
        for exit in exits {
            let lasts: Vec<SBId> = self.stmts[exit as usize].lasts.iter().copied().collect();
            for last in lasts {
                self.delete_exit_for_last(last, exit);
            }
        }
        for exit in self.exits.clone() {
            if let Some(en) = self.stmts[exit as usize].next {
                self.stmts[en as usize].lasts.shift_remove(&exit);
            }
        }
    }

    fn cfg_builder_to_array(&mut self, stmt: SBId) {
        if self.stmts[stmt as usize].walked {
            return;
        }
        self.stmts[stmt as usize].walked = true;
        self.stmts[stmt as usize].index = self.statement_array.len() as u32;
        if !self.stmts[stmt as usize].type_tag.contains(" exit") {
            self.statement_array.push(stmt);
        }
        let type_tag = self.stmts[stmt as usize].type_tag.clone();
        if self.stmts[stmt as usize].is_condition() {
            let next_f = self.stmts[stmt as usize].next_f;
            let next_t = self.stmts[stmt as usize].next_t;
            if let Some(nf) = next_f {
                self.cfg_builder_to_array(nf);
            }
            if let Some(nt) = next_t {
                self.cfg_builder_to_array(nt);
            }
        } else if type_tag == "switchStatement" {
            let nexts = self.stmts[stmt as usize].nexts.clone();
            for ss in nexts {
                self.cfg_builder_to_array(ss);
            }
        } else if type_tag == "tryStatement" {
            let tf = self.stmts[stmt as usize].try_first;
            let cs = self.stmts[stmt as usize].catch_statement;
            let fs = self.stmts[stmt as usize].finally_statement;
            let nx = self.stmts[stmt as usize].next;
            if let Some(t) = tf {
                self.cfg_builder_to_array(t);
            }
            if let Some(c) = cs {
                self.cfg_builder_to_array(c);
            }
            if let Some(f) = fs {
                self.cfg_builder_to_array(f);
            }
            if let Some(n) = nx {
                self.cfg_builder_to_array(n);
            }
        } else if let Some(n) = self.stmts[stmt as usize].next {
            self.cfg_builder_to_array(n);
        }
    }

    fn add_stmt_to_block_queue_in_special_case(&mut self, stmt: SBId, queue: &mut Vec<SBId>) -> Option<SBId> {
        let next = self.stmts[stmt as usize].next?;
        let next_type = self.stmts[next as usize].type_tag.clone();
        let stmt_type = self.stmts[stmt as usize].type_tag.clone();
        let next_block = self.stmts[next as usize].block;
        if ((stmt_type == "continueStatement" || next_type == "loopStatement") && next_block.is_some()) || next_type.contains("exit") {
            return None;
        }
        self.stmts[next as usize].pass_times += 1;
        let pass_times = self.stmts[next as usize].pass_times;
        let lasts_size = self.stmts[next as usize].lasts.len() as u32;
        let is_do_while = self.stmts[next as usize].is_do_while;
        if pass_times == lasts_size || next_type == "loopStatement" || is_do_while {
            let next_scope = self.stmts[next as usize].scope_id;
            let stmt_scope = self.stmts[stmt as usize].scope_id;
            let next_is_condition_with_do = self.stmts[next as usize].is_condition() && self.stmts[next as usize].do_statement.is_some();
            let ast_is_case = self.stmts[stmt as usize].ast_is_case;
            if next_scope != stmt_scope && !next_is_condition_with_do && !ast_is_case {
                queue.push(next);
                return None;
            }
            return Some(next);
        }
        None
    }

    fn add_stmt_to_block_queue(&mut self, stmt: SBId, queue: &mut Vec<SBId>) -> Option<SBId> {
        let sb = &self.stmts[stmt as usize];
        if sb.is_condition() {
            if let Some(nf) = sb.next_f {
                queue.push(nf);
            }
            if let Some(nt) = sb.next_t {
                queue.push(nt);
            }
            None
        } else if sb.is_switch() {
            if sb.nexts.is_empty() {
                if let Some(asw) = sb.after_switch {
                    queue.push(asw);
                }
            }
            for i in (0..sb.nexts.len()).rev() {
                queue.push(sb.nexts[i]);
            }
            if let Some(asw) = sb.after_switch {
                if self.stmts[asw as usize].lasts.is_empty() {
                    queue.push(asw);
                }
            }
            None
        } else if sb.is_try() {
            if let Some(fs) = sb.finally_statement {
                queue.push(fs);
            }
            if let Some(cs) = sb.catch_statement {
                queue.push(cs);
            }
            if let Some(tf) = sb.try_first {
                queue.push(tf);
            }
            None
        } else if sb.next.is_some() {
            self.add_stmt_to_block_queue_in_special_case(stmt, queue)
        } else {
            None
        }
    }

    fn build_blocks(&mut self) {
        let mut queue = vec![self.entry];
        let mut handled: IndexSet<SBId> = IndexSet::new();
        while let Some(mut stmt) = queue.pop() {
            if self.stmts[stmt as usize].type_tag.contains("exit") {
                continue;
            }
            if handled.contains(&stmt) {
                continue;
            }
            let block_id = self.blocks.len() as BBId;
            self.blocks.push(BlockBuilder {
                id: block_id,
                stmts: Vec::new(),
                nexts: Vec::new(),
                lasts: Vec::new(),
            });
            loop {
                if handled.contains(&stmt) {
                    break;
                }
                let type_tag = self.stmts[stmt as usize].type_tag.clone();
                let is_do_while = self.stmts[stmt as usize].is_do_while;
                let has_do_while_body = self.stmts[stmt as usize].has_do_while_body;
                if type_tag == "loopStatement" && !self.blocks[block_id as usize].stmts.is_empty() && (!is_do_while || !has_do_while_body) {
                    queue.push(stmt);
                    break;
                }
                if type_tag.contains("Exit") {
                    break;
                }
                self.blocks[block_id as usize].stmts.push(stmt);
                self.stmts[stmt as usize].block = Some(block_id);
                handled.insert(stmt);
                match self.add_stmt_to_block_queue(stmt, &mut queue) {
                    Some(next) => stmt = next,
                    None => break,
                }
            }
        }
    }

    fn build_normal_next_blocks(&mut self, origin: SBId, block: BBId, is_last: bool) {
        let next = self.stmts[origin as usize].next;
        if let Some(n) = next {
            let next_type = self.stmts[n as usize].type_tag.clone();
            if let Some(next_block) = self.stmts[n as usize].block {
                if (is_last || next_block != block) && !next_type.contains(" exit") {
                    self.blocks[block as usize].nexts.push(next_block);
                    self.blocks[next_block as usize].lasts.push(block);
                }
            }
        }
    }

    fn build_condition_next_blocks(&mut self, origin: SBId, block: BBId, is_last: bool) {
        let next_t = self.stmts[origin as usize].next_t;
        if let Some(nt) = next_t {
            let nt_type = self.stmts[nt as usize].type_tag.clone();
            if let Some(nt_block) = self.stmts[nt as usize].block {
                if (is_last || nt_block != block) && !nt_type.contains(" exit") {
                    self.blocks[block as usize].nexts.push(nt_block);
                    self.blocks[nt_block as usize].lasts.push(block);
                }
            }
        }
        let next_f = self.stmts[origin as usize].next_f;
        if let Some(nf) = next_f {
            let nf_type = self.stmts[nf as usize].type_tag.clone();
            if let Some(nf_block) = self.stmts[nf as usize].block {
                if (is_last || nf_block != block) && !nf_type.contains(" exit") {
                    self.blocks[block as usize].nexts.push(nf_block);
                    self.blocks[nf_block as usize].lasts.push(block);
                }
            }
        }
    }

    fn build_blocks_next_last(&mut self) {
        let block_ids: Vec<BBId> = (0..self.blocks.len() as BBId).collect();
        for block in block_ids {
            let stmts = self.blocks[block as usize].stmts.clone();
            let len = stmts.len();
            for (i, &origin) in stmts.iter().enumerate() {
                let is_last = i == len - 1;
                if self.stmts[origin as usize].is_condition() {
                    self.build_condition_next_blocks(origin, block, is_last);
                } else if self.stmts[origin as usize].is_switch() {
                    self.build_switch_next_blocks(origin, block, is_last);
                } else {
                    self.build_normal_next_blocks(origin, block, is_last);
                }
            }
        }
    }

    fn build_switch_next_blocks(&mut self, origin: SBId, block: BBId, is_last: bool) {
        let nexts = self.stmts[origin as usize].nexts.clone();
        if nexts.is_empty() {
            if let Some(asw) = self.stmts[origin as usize].after_switch {
                if let Some(next_block) = self.stmts[asw as usize].block {
                    if is_last || next_block != block {
                        self.blocks[block as usize].nexts.push(next_block);
                        self.blocks[next_block as usize].lasts.push(block);
                    }
                }
            }
        }
        for next in nexts {
            if let Some(next_block) = self.stmts[next as usize].block {
                if is_last || next_block != block {
                    self.blocks[block as usize].nexts.push(next_block);
                    self.blocks[next_block as usize].lasts.push(block);
                }
            }
        }
    }

    fn add_return_stmt(&mut self, ast: &Arena) {
        let exit_lasts: Vec<SBId> = self.stmts[self.exit as usize].lasts.iter().copied().collect();
        let not_return: Vec<SBId> = exit_lasts.into_iter().filter(|&s| self.stmts[s as usize].type_tag != "returnStatement").collect();
        if not_return.is_empty() {
            return;
        }
        let return_statement = self.add_sb("returnStatement", "return;".to_string(), None, self.stmts[self.exit as usize].scope_id);
        let mut try_or_switch_exit = false;
        if not_return.len() == 1 && self.stmts[not_return[0] as usize].block.is_some() {
            if let Some(node) = self.stmts[not_return[0] as usize].ast_node {
                let mut p = Some(node);
                while let Some(pid) = p {
                    if Some(pid) == self.ast_root {
                        break;
                    }
                    let k = ast.get(pid).kind;
                    if k == 259 || k == 256 {
                        try_or_switch_exit = true;
                        break;
                    }
                    p = ast.get(pid).parent;
                }
            }
        }
        if not_return.len() == 1 && !self.stmts[not_return[0] as usize].is_condition() && !try_or_switch_exit {
            let nr = not_return[0];
            self.stmts[nr as usize].next = Some(return_statement);
            self.stmts[return_statement as usize].lasts.clear();
            self.stmts[return_statement as usize].lasts.insert(nr);
            self.stmts[return_statement as usize].next = Some(self.exit);
            let mut lasts: Vec<SBId> = self.stmts[self.exit as usize].lasts.iter().copied().collect();
            if let Some(pos) = lasts.iter().position(|&s| s == nr) {
                lasts[pos] = return_statement;
            }
            self.stmts[self.exit as usize].lasts = lasts.into_iter().collect();
            if let Some(block) = self.stmts[nr as usize].block {
                self.blocks[block as usize].stmts.push(return_statement);
                self.stmts[return_statement as usize].block = Some(block);
            }
        } else {
            self.add_return_block(return_statement, &not_return);
        }
    }

    fn add_return_block(&mut self, return_statement: SBId, not_return_stmts: &[SBId]) {
        let return_block = self.blocks.len() as BBId;
        self.blocks.push(BlockBuilder {
            id: return_block,
            stmts: vec![return_statement],
            nexts: Vec::new(),
            lasts: Vec::new(),
        });
        self.stmts[return_statement as usize].block = Some(return_block);
        for &nr in not_return_stmts {
            if self.stmts[nr as usize].is_condition() {
                if self.stmts[nr as usize].next_t == Some(self.exit) {
                    self.stmts[nr as usize].next_t = Some(return_statement);
                    if let Some(b) = self.stmts[nr as usize].block {
                        self.blocks[b as usize].nexts.insert(0, return_block);
                    }
                } else if self.stmts[nr as usize].next_f == Some(self.exit) {
                    self.stmts[nr as usize].next_f = Some(return_statement);
                    if let Some(b) = self.stmts[nr as usize].block {
                        self.blocks[b as usize].nexts.push(return_block);
                    }
                }
            } else {
                self.stmts[nr as usize].next = Some(return_statement);
                if let Some(b) = self.stmts[nr as usize].block {
                    self.blocks[b as usize].nexts.push(return_block);
                }
            }
            self.stmts[return_statement as usize].lasts.insert(nr);
            self.stmts[return_statement as usize].next = Some(self.exit);
            let mut lasts: Vec<SBId> = self.stmts[self.exit as usize].lasts.iter().copied().collect();
            if let Some(pos) = lasts.iter().position(|&s| s == nr) {
                lasts[pos] = return_statement;
            }
            self.stmts[self.exit as usize].lasts = lasts.into_iter().collect();
            if let Some(b) = self.stmts[nr as usize].block {
                self.blocks[return_block as usize].lasts.push(b);
            }
        }
        self.stmts[self.exit as usize].block = Some(return_block);
    }

    pub fn build_statement_graph(&mut self, body_stmts: &[NodeId], ast: &Arena, text: &[u16]) {
        let mut stmts: Vec<NodeId> = Vec::new();
        if let Some(root) = self.ast_root {
            for p in ast.get(root).nodes_field("parameters") {
                if ast.get(p).node_field("initializer").is_some() {
                    stmts.push(p);
                }
            }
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

    fn generate_return_stmt(&self, arena: &mut IrArena, reg: &mut Registry, it: &crate::common::ir_transformer::IrTransformer) -> crate::base::ir::StmtId {
        if let Some(sig_id) = self.declaring_method_sig_id {
            let sig = reg.method_sig_canonicalizer.get(sig_id as usize);
            if let Some(sig) = sig {
                let name = sig.method_sub_signature.method_name.clone();
                if name == crate::common::ts_const::CONSTRUCTOR_NAME {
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
                    let new_ret = if is_async {
                        match crate::sdk::get_sdk_global(reg, crate::common::ts_const::PROMISE) {
                            Some(crate::common::registry::SdkGlobal::Class(class_sig_id)) => match reg.class_sig_canonicalizer.get(class_sig_id as usize) {
                                Some(psig) => reg.class_type_id(&psig, None),
                                None => {
                                    let void_id = reg.void_type_id();
                                    reg.unclear_reference_type_id(crate::common::ts_const::PROMISE, Some(vec![void_id]))
                                }
                            },
                            _ => {
                                let void_id = reg.void_type_id();
                                reg.unclear_reference_type_id(crate::common::ts_const::PROMISE, Some(vec![void_id]))
                            }
                        }
                    } else {
                        reg.void_type_id()
                    };
                    if let Some(s) = reg.method_sig_canonicalizer.get_mut(sig_id as usize) {
                        s.method_sub_signature.return_type_id = new_ret;
                    }
                }
            }
        }
        arena.add_stmt(StmtKind::ReturnVoid)
    }

    pub fn build_cfg(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        text: &[u16],
        parameters: &[(String, u32)],
        this_type_id: u32,
    ) -> (Cfg, indexmap::IndexMap<String, u32>, indexmap::IndexMap<String, u32>) {
        let active: Vec<BBId> = self.blocks.iter().enumerate().filter(|(_, b)| !b.stmts.is_empty()).map(|(i, _)| i as BBId).collect();
        let mut stable_to_cfg: std::collections::HashMap<BBId, u32> = std::collections::HashMap::new();
        for (cfg_idx, &stable) in active.iter().enumerate() {
            stable_to_cfg.insert(stable, cfg_idx as u32);
        }
        let mut it = IrTransformer::new(arena, this_type_id);
        if !self.line_starts.is_empty() {
            it.vt.set_line_starts(self.line_starts.clone());
        }
        it.vt.in_builder_method = self.in_builder_method;
        it.vt.declaring_method_sig_id = self.declaring_method_sig_id;
        let context_started = std::time::Instant::now();
        if let Some(cls) = self.declaring_class.clone() {
            let method_name = self
                .declaring_method_sig_id
                .and_then(|sig_id| reg.method_sig_canonicalizer.get(sig_id as usize))
                .map(|sig| sig.method_sub_signature.method_name.clone());
            it.vt.set_model_context(cls, method_name);
        } else {
            it.vt.restore_model_context(arena, reg);
        }
        crate::common::build_counters::add("cfg.model_context", context_started.elapsed().as_nanos() as u64);
        let prereg_started = std::time::Instant::now();
        if let Some(root) = self.ast_root {
            it.pre_register_local_classes(arena, reg, ast, root, text);
            it.collect_nested_function_names(ast, root);
        }
        crate::common::build_counters::add("cfg.pre_register", prereg_started.elapsed().as_nanos() as u64);
        let mut cfg = Cfg::new();
        let mut loop_condition_cfg_blocks: Vec<(u32, SBId)> = Vec::new();
        let mut switch_cfg_blocks: Vec<(u32, SBId)> = Vec::new();
        let mut switch_values: std::collections::HashMap<SBId, Vec<crate::common::value_transformer::ValueAndStmts>> = std::collections::HashMap::new();
        let mut try_cfg_blocks: Vec<(u32, SBId)> = Vec::new();
        let ir_loop_started = std::time::Instant::now();
        for (cfg_idx, &stable) in active.iter().enumerate() {
            let block = &self.blocks[stable as usize];
            let mut bb = BasicBlock::new();
            bb.id = cfg_idx as i32;
            if cfg_idx == 0 {
                let prebuild = it.vt.prebuild_stmts(arena, parameters);
                for stmt in prebuild {
                    bb.add_stmt(stmt);
                }
            }
            let mut loop_sb: Option<SBId> = None;
            let mut switch_sb: Option<SBId> = None;
            for &sb_id in &block.stmts {
                let sb = &self.stmts[sb_id as usize];
                if sb.type_tag == "loopStatement" {
                    loop_sb = Some(sb_id);
                }
                if sb.is_switch() {
                    switch_sb = Some(sb_id);
                    let switch_node = sb.ast_node;
                    if let Some(node) = switch_node {
                        let vals = it.switch_statement_to_value_and_stmts(arena, reg, ast, node, text);
                        switch_values.insert(sb_id, vals);
                    }
                    continue;
                }
                let ast_node = if !sb.code.is_empty() { sb.ast_node } else { None };
                if ast_node.is_none() && sb.code.starts_with("return") {
                    bb.add_stmt(self.generate_return_stmt(arena, reg, &it));
                }
                if let Some(node) = ast_node {
                    for stmt in it.ts_node_to_stmts(arena, reg, ast, node, text) {
                        bb.add_stmt(stmt);
                    }
                }
            }
            if let Some(loop_sb) = loop_sb {
                loop_condition_cfg_blocks.push((cfg_idx as u32, loop_sb));
            }
            if let Some(ssb) = switch_sb {
                switch_cfg_blocks.push((cfg_idx as u32, ssb));
            }
            if let Some(&last_sb) = block.stmts.last() {
                if self.stmts[last_sb as usize].is_try() {
                    try_cfg_blocks.push((cfg_idx as u32, last_sb));
                }
            }
            cfg.add_block(bb);
        }
        crate::common::build_counters::add("cfg.ir_loop", ir_loop_started.elapsed().as_nanos() as u64);
        let links_started = std::time::Instant::now();
        for &stable in &active {
            let cfg_idx = stable_to_cfg[&stable];
            let block = &self.blocks[stable as usize];
            for &succ in &block.nexts {
                if let Some(&succ_cfg) = stable_to_cfg.get(&succ) {
                    cfg.block_mut(cfg_idx).add_successor_block(succ_cfg);
                }
            }
            for &pred in &block.lasts {
                if let Some(&pred_cfg) = stable_to_cfg.get(&pred) {
                    cfg.block_mut(cfg_idx).add_predecessor_block(pred_cfg);
                }
            }
        }
        crate::common::build_counters::add("cfg.links", links_started.elapsed().as_nanos() as u64);
        let loop_condition_blocks: std::collections::HashSet<u32> = loop_condition_cfg_blocks.iter().map(|&(cfg_idx, _)| cfg_idx).collect();
        let rebuild_started = std::time::Instant::now();
        for &(cfg_idx, loop_sb) in &loop_condition_cfg_blocks {
            self.rebuild_loop_block(&mut cfg, arena, reg, cfg_idx, loop_sb, &loop_condition_blocks);
        }
        crate::common::build_counters::add("cfg.rebuild_loop", rebuild_started.elapsed().as_nanos() as u64);
        let switch_started = std::time::Instant::now();
        self.rebuild_switch_blocks(&mut cfg, arena, reg, &switch_cfg_blocks, &mut it, &stable_to_cfg, &switch_values);
        crate::common::build_counters::add("cfg.rebuild_switch", switch_started.elapsed().as_nanos() as u64);
        let cond_started = std::time::Instant::now();
        self.rebuild_conditional_blocks(&mut cfg, arena);
        crate::common::build_counters::add("cfg.rebuild_cond", cond_started.elapsed().as_nanos() as u64);
        if !cfg.block_remap.is_empty() {
            for v in stable_to_cfg.values_mut() {
                let mut cur = *v;
                while let Some(next) = cfg.block_remap.get(&crate::base::ids::BlockId::new(cur)) {
                    cur = next.get();
                }
                *v = cur;
            }
        }
        self.rebuild_if_blocks(&mut cfg, arena);
        self.rebuild_try_blocks(&mut cfg, arena, reg, &mut it, &try_cfg_blocks, &stable_to_cfg, ast);
        self.merge_loop_initial_blocks(&mut cfg, arena);
        if let Some(head) = cfg.block(cfg.entry_block.get()).get_head() {
            cfg.set_starting_stmt(head);
        }
        let empty_blocks: Vec<u32> = (1..cfg.blocks.len() as u32).filter(|&i| !cfg.removed_blocks.contains(&i) && cfg.block(i).stmts.is_empty()).collect();
        for e in empty_blocks {
            let preds = cfg.block(e).predecessor_blocks.clone();
            let succs = cfg.block(e).successor_blocks.clone();
            for &p in &preds {
                cfg.block_mut(p).remove_successor_block(e);
                for &s in &succs {
                    if !cfg.block(p).successor_blocks.contains(&s) {
                        cfg.block_mut(p).add_successor_block(s);
                    }
                }
            }
            for &s in &succs {
                cfg.block_mut(s).remove_predecessor_block(e);
                for &p in &preds {
                    if !cfg.block(s).predecessor_blocks.contains(&p) {
                        cfg.block_mut(s).add_predecessor_block(p);
                    }
                }
            }
            cfg.prune_basic_block(e);
        }
        cfg.topological_sort_block_order();
        let mut next_id = 0i32;
        for bid in 0..cfg.blocks.len() {
            if cfg.removed_blocks.contains(&(bid as u32)) {
                continue;
            }
            cfg.blocks[bid].id = next_id;
            next_id += 1;
        }
        self.nested_methods = it.vt.drain_pending_nested();
        self.nested_classes = it.vt.drain_pending_nested_classes();
        let globals = it.vt.globals.clone().unwrap_or_default();
        (cfg, it.vt.locals.clone(), globals)
    }

    fn rebuild_loop_block(&self, cfg: &mut Cfg, arena: &IrArena, reg: &Registry, cond_idx: u32, loop_sb: SBId, loop_condition_blocks: &std::collections::HashSet<u32>) {
        let empty_loop_body = self.stmts[loop_sb as usize].block.map(|block| self.blocks[block as usize].nexts.len() == 1).unwrap_or(false);
        let stmts = cfg.block(cond_idx).stmts.clone();
        let dummy_idx = stmts
            .iter()
            .position(|&s| matches!(&arena.stmt(s).kind, StmtKind::Dummy { marker } if marker == crate::common::ir_transformer::DUMMY_LOOP_INITIALIZER_STMT));
        let next_idx = self.find_iterator_next_idx(cfg, arena, reg, cond_idx);
        if dummy_idx.is_none() {
            if let Some(ni) = next_idx {
                self.rebuild_range_for_loop_block(cfg, arena, cond_idx, ni);
            }
            return;
        }
        let dummy_idx = dummy_idx.unwrap();
        let if_idx = stmts
            .iter()
            .rposition(|&s| {
                matches!(arena.stmt(s).kind, StmtKind::If { .. })
                    || matches!(&arena.stmt(s).kind, StmtKind::Dummy { marker } if marker.starts_with(crate::common::ir_transformer::DUMMY_IF_OPERATOR_END))
            })
            .unwrap_or(dummy_idx);
        let (before_end, condition_start) = match next_idx {
            Some(ni) if ni < dummy_idx => (ni, ni),
            _ => (dummy_idx, dummy_idx + 1),
        };
        let stmts_before = stmts[..before_end].to_vec();
        let stmts_after = if if_idx + 1 < stmts.len() { stmts[if_idx + 1..].to_vec() } else { Vec::new() };
        let condition_stmts = stmts[condition_start..=if_idx].to_vec();
        let orig_preds = cfg.block(cond_idx).predecessor_blocks.clone();
        let before_preds: Vec<u32> = orig_preds.iter().copied().filter(|&p| p < cond_idx).collect();
        let reenter_preds: Vec<u32> = orig_preds.iter().copied().filter(|&p| p > cond_idx).collect();

        cfg.block_mut(cond_idx).stmts = condition_stmts.clone();
        cfg.update_stmt_to_block(cond_idx, &condition_stmts);

        if !stmts_before.is_empty() {
            let pre_idx = cfg.blocks.len() as u32;
            let mut pre_block = BasicBlock::new();
            pre_block.id = pre_idx as i32;
            pre_block.stmts = stmts_before.clone();
            pre_block.predecessor_blocks = before_preds.clone();
            pre_block.successor_blocks = vec![cond_idx];
            for &p in &before_preds {
                let succs = &mut cfg.block_mut(p).successor_blocks;
                for s in succs.iter_mut() {
                    if *s == cond_idx {
                        *s = pre_idx;
                    }
                }
            }
            cfg.add_block(pre_block);
            let cond_preds = &mut cfg.block_mut(cond_idx).predecessor_blocks;
            cond_preds.retain(|p| !before_preds.contains(p));
            cond_preds.insert(0, pre_idx);
        }

        if empty_loop_body {
            cfg.block_mut(cond_idx).successor_blocks.insert(0, cond_idx);
            cfg.block_mut(cond_idx).predecessor_blocks.push(cond_idx);
        }
        if !stmts_after.is_empty() {
            if empty_loop_body {
                let inc_idx = cfg.blocks.len() as u32;
                let mut inc_block = BasicBlock::new();
                inc_block.id = inc_idx as i32;
                inc_block.stmts = stmts_after.clone();
                inc_block.predecessor_blocks = vec![cond_idx];
                inc_block.successor_blocks = vec![cond_idx];
                cfg.add_block(inc_block);
                cfg.block_mut(cond_idx).successor_blocks[0] = inc_idx;
                if let Some(pos) = cfg.block(cond_idx).predecessor_blocks.iter().rposition(|&p| p == cond_idx) {
                    cfg.block_mut(cond_idx).predecessor_blocks[pos] = inc_idx;
                }
                return;
            }
            if reenter_preds.is_empty() {
                return;
            }
            if reenter_preds.len() == 1 && cfg.block(reenter_preds[0]).successor_blocks.len() == 1 && !loop_condition_blocks.contains(&reenter_preds[0]) {
                let reenter = reenter_preds[0];
                cfg.block_mut(reenter).stmts.extend(stmts_after.iter().copied());
                cfg.update_stmt_to_block(reenter, &stmts_after);
            } else {
                let inc_idx = cfg.blocks.len() as u32;
                let mut inc_block = BasicBlock::new();
                inc_block.id = inc_idx as i32;
                inc_block.stmts = stmts_after.clone();
                inc_block.predecessor_blocks = reenter_preds.clone();
                inc_block.successor_blocks = vec![cond_idx];
                for &p in &reenter_preds {
                    let succs = &mut cfg.block_mut(p).successor_blocks;
                    for s in succs.iter_mut() {
                        if *s == cond_idx {
                            *s = inc_idx;
                        }
                    }
                }
                cfg.add_block(inc_block);
                let cond_preds = &mut cfg.block_mut(cond_idx).predecessor_blocks;
                cond_preds.retain(|p| !reenter_preds.contains(p));
                cond_preds.push(inc_idx);
            }
        }
    }

    fn find_iterator_next_idx(&self, cfg: &Cfg, arena: &IrArena, reg: &Registry, cond_idx: u32) -> Option<usize> {
        let stmts = &cfg.block(cond_idx).stmts;
        for (i, &s) in stmts.iter().enumerate() {
            if let StmtKind::Assign { right, .. } = &arena.stmt(s).kind {
                if let ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(*right) {
                    if invoke_method_name(reg, invoke) == "next" {
                        return Some(i);
                    }
                }
            }
        }
        None
    }

    fn merge_loop_initial_blocks(&self, cfg: &mut Cfg, arena: &IrArena) {
        for bb in 0..cfg.blocks.len() as u32 {
            if cfg.removed_blocks.contains(&bb) {
                continue;
            }
            let preds = cfg.block(bb).predecessor_blocks.clone();
            let succs = cfg.block(bb).successor_blocks.clone();
            let stmts = cfg.block(bb).stmts.clone();
            if preds.len() != 1 || succs.len() != 1 || stmts.len() != 1 {
                continue;
            }
            let pred = preds[0];
            if cfg.block(pred).successor_blocks.len() != 1 {
                continue;
            }
            let exc_pred = cfg.block(bb).exceptional_predecessor_blocks.as_ref().map(|v| v.len()).unwrap_or(0);
            let exc_succ = cfg.block(bb).exceptional_successor_blocks.as_ref().map(|v| v.len()).unwrap_or(0);
            let pred_exc_succ = cfg.block(pred).exceptional_successor_blocks.as_ref().map(|v| v.len()).unwrap_or(0);
            if exc_pred != 0 || exc_succ != 0 || pred_exc_succ != 0 {
                continue;
            }
            if !matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }) {
                continue;
            }
            let succ = succs[0];
            let succ_stmts = cfg.block(succ).stmts.clone();
            if succ_stmts.len() == 1 && !matches!(arena.stmt(succ_stmts[0]).kind, StmtKind::If { .. }) {
                continue;
            }
            cfg.block_mut(pred).remove_successor_block(bb);
            cfg.block_mut(pred).add_stmt(stmts[0]);
            cfg.update_stmt_to_block(pred, &[stmts[0]]);
            for &s in &succs {
                if !cfg.block(pred).successor_blocks.contains(&s) {
                    cfg.block_mut(pred).add_successor_block(s);
                }
            }
            for &s in &succs {
                cfg.block_mut(s).remove_predecessor_block(bb);
                if !cfg.block(s).predecessor_blocks.contains(&pred) {
                    cfg.block_mut(s).add_predecessor_block(pred);
                }
            }
            cfg.block_mut(bb).stmts.clear();
            cfg.block_mut(bb).predecessor_blocks.clear();
            cfg.block_mut(bb).successor_blocks.clear();
            cfg.removed_blocks.insert(bb);
        }
    }

    fn rebuild_range_for_loop_block(&self, cfg: &mut Cfg, arena: &IrArena, cond_idx: u32, next_idx: usize) {
        let stmts = cfg.block(cond_idx).stmts.clone();
        let if_idx = stmts.iter().rposition(|&s| matches!(arena.stmt(s).kind, StmtKind::If { .. })).unwrap_or(next_idx);
        let stmts_before = stmts[..next_idx].to_vec();
        let condition_stmts = stmts[next_idx..=if_idx].to_vec();
        let stmts_after = if if_idx + 1 < stmts.len() { stmts[if_idx + 1..].to_vec() } else { Vec::new() };
        let orig_preds = cfg.block(cond_idx).predecessor_blocks.clone();
        let before_preds: Vec<u32> = orig_preds.iter().copied().filter(|&p| p < cond_idx).collect();

        cfg.block_mut(cond_idx).stmts = condition_stmts.clone();
        cfg.update_stmt_to_block(cond_idx, &condition_stmts);

        if !stmts_before.is_empty() {
            let pre_idx = cfg.blocks.len() as u32;
            let mut pre_block = BasicBlock::new();
            pre_block.id = pre_idx as i32;
            pre_block.stmts = stmts_before.clone();
            pre_block.predecessor_blocks = before_preds.clone();
            pre_block.successor_blocks = vec![cond_idx];
            for &p in &before_preds {
                let succs = &mut cfg.block_mut(p).successor_blocks;
                for s in succs.iter_mut() {
                    if *s == cond_idx {
                        *s = pre_idx;
                    }
                }
            }
            cfg.add_block(pre_block);
            let cond_preds = &mut cfg.block_mut(cond_idx).predecessor_blocks;
            cond_preds.retain(|p| !before_preds.contains(p));
            cond_preds.insert(0, pre_idx);
        }

        if !stmts_after.is_empty() {
            let succs = cfg.block(cond_idx).successor_blocks.clone();
            if let Some(&after_block) = succs.first() {
                let mut new_stmts = stmts_after.clone();
                new_stmts.extend(cfg.block(after_block).stmts.iter().copied());
                cfg.block_mut(after_block).stmts = new_stmts;
                cfg.update_stmt_to_block(after_block, &stmts_after);
                *cfg.for_of_spliced.entry(crate::base::ids::BlockId::new(after_block)).or_insert(0) += stmts_after.len();
            }
        }
    }

    fn rebuild_switch_blocks(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reg: &mut Registry,
        switch_cfg_blocks: &[(u32, SBId)],
        it: &mut IrTransformer,
        stable_to_cfg: &std::collections::HashMap<BBId, u32>,
        switch_values: &std::collections::HashMap<SBId, Vec<crate::common::value_transformer::ValueAndStmts>>,
    ) {
        for &(cfg_idx, switch_sb) in switch_cfg_blocks {
            let value_and_stmts = match switch_values.get(&switch_sb) {
                Some(v) => v,
                None => continue,
            };
            if value_and_stmts.is_empty() {
                continue;
            }
            let switch_stmts = value_and_stmts[0].stmts.clone();
            for &stmt in &switch_stmts {
                cfg.block_mut(cfg_idx).add_stmt(stmt);
            }
            cfg.update_stmt_to_block(cfg_idx, &switch_stmts);
            let switch_value = value_and_stmts[0].value;
            let cases = self.stmts[switch_sb as usize].switch_cases.clone();
            let non_empty = cases.iter().filter(|&&c| self.stmts[c as usize].block.is_some()).count();
            if non_empty == 0 {
                continue;
            }
            let case_cnt = cases.len();
            let mut case_if_blocks: Vec<u32> = Vec::new();
            for j in 0..case_cnt {
                let case_if_block = if j == 0 {
                    cfg_idx
                } else {
                    let idx = cfg.blocks.len() as u32;
                    let mut b = BasicBlock::new();
                    b.id = idx as i32;
                    cfg.add_block(b);
                    idx
                };
                case_if_blocks.push(case_if_block);
                if j + 1 < value_and_stmts.len() {
                    let case_stmts = value_and_stmts[j + 1].stmts.clone();
                    for &stmt in &case_stmts {
                        cfg.block_mut(case_if_block).add_stmt(stmt);
                    }
                    cfg.update_stmt_to_block(case_if_block, &case_stmts);
                    let case_value = value_and_stmts[j + 1].value;
                    let if_stmts = it.generate_if_stmt_for_values(arena, reg, switch_value, case_value);
                    let case_position = self.stmts[switch_sb as usize]
                        .switch_case_positions
                        .get(j)
                        .copied()
                        .or_else(|| switch_stmts.last().and_then(|stmt| arena.stmt(*stmt).common.origin_full_position));
                    for &stmt in &if_stmts {
                        if arena.stmt(stmt).common.origin_full_position.is_none() {
                            if let Some(position) = case_position {
                                arena.stmt_mut(stmt).common.origin_full_position = Some(position);
                            }
                        }
                        cfg.block_mut(case_if_block).add_stmt(stmt);
                    }
                    cfg.update_stmt_to_block(case_if_block, &if_stmts);
                }
            }
            self.link_if_block_and_case_block(cfg, cfg_idx, &case_if_blocks, switch_sb, stable_to_cfg);
            let labels = self.stmts[switch_sb as usize].switch_case_labels.clone();
            let case_blocks: Vec<(String, u32)> = cases
                .iter()
                .enumerate()
                .filter_map(|(index, &case_sb)| {
                    let block = self.stmts[case_sb as usize].block.and_then(|b| stable_to_cfg.get(&b).copied())?;
                    let label = labels.get(index).cloned().unwrap_or_default();
                    Some((label.trim_end_matches(':').to_string(), block))
                })
                .collect();
            if !case_blocks.is_empty() {
                let default_block = self.stmts[switch_sb as usize]
                    .switch_default
                    .and_then(|d| self.stmts[d as usize].block)
                    .and_then(|b| stable_to_cfg.get(&b).copied());
                let exit = self.stmts[switch_sb as usize]
                    .after_switch
                    .and_then(|a| self.stmts[a as usize].block)
                    .and_then(|b| stable_to_cfg.get(&b).copied());
                cfg.switches.push(crate::graph::cfg::SwitchRegion {
                    head: crate::base::ids::BlockId::new(cfg_idx),
                    expression: crate::base::ids::ValueId::new(switch_value),
                    cases: case_blocks.into_iter().map(|(label, block)| (label, crate::base::ids::BlockId::new(block))).collect(),
                    default: default_block.map(crate::base::ids::BlockId::new),
                    exit: exit.map(crate::base::ids::BlockId::new),
                });
            }
        }
    }

    fn link_if_block_and_case_block(&self, cfg: &mut Cfg, block_contain_switch: u32, case_if_blocks: &[u32], switch_sb: SBId, stable_to_cfg: &std::collections::HashMap<BBId, u32>) {
        let mut successors = cfg.block(block_contain_switch).successor_blocks.clone();
        let mut expected: Vec<u32> = Vec::new();
        let default_block = self.stmts[switch_sb as usize]
            .switch_default
            .and_then(|d| self.stmts[d as usize].block)
            .and_then(|b| stable_to_cfg.get(&b).copied());
        if let Some(db) = default_block {
            if let Some(pos) = successors.iter().position(|&s| s == db) {
                successors.remove(pos);
            }
            expected.push(db);
        } else {
            let after_switch_block = self.stmts[switch_sb as usize]
                .after_switch
                .and_then(|a| self.stmts[a as usize].block)
                .and_then(|b| stable_to_cfg.get(&b).copied());
            match after_switch_block {
                Some(ab) => {
                    expected.push(ab);
                    if let Some(pos) = successors.iter().position(|&s| s == ab) {
                        successors.remove(pos);
                    }
                }
                None => return,
            }
        }
        let cases = self.stmts[switch_sb as usize].switch_cases.clone();
        let case_cnt = cases.len();
        for i in (0..case_cnt).rev() {
            let case_entry = cases[i];
            if self.stmts[case_entry as usize].block.is_some() {
                if let Some(last) = successors.pop() {
                    expected.push(last);
                }
            } else if let Some(&last) = expected.last() {
                expected.push(last);
            }
        }
        expected.reverse();
        let succs = cfg.block(block_contain_switch).successor_blocks.clone();
        for s in succs {
            cfg.block_mut(block_contain_switch).remove_successor_block(s);
            cfg.block_mut(s).remove_predecessor_block(block_contain_switch);
        }
        for j in 0..case_cnt {
            if j >= expected.len() {
                continue;
            }
            let true_branch = expected[j];
            let false_branch = if j == case_cnt - 1 {
                if j + 1 < expected.len() {
                    expected[j + 1]
                } else {
                    continue;
                }
            } else {
                case_if_blocks[j + 1]
            };
            let case_if_block = case_if_blocks[j];
            Self::link_blocks(cfg, case_if_block, true_branch);
            Self::link_blocks(cfg, case_if_block, false_branch);
        }
    }

    fn rebuild_try_blocks(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reg: &mut Registry,
        it: &mut IrTransformer,
        try_cfg_blocks: &[(u32, SBId)],
        stable_to_cfg: &std::collections::HashMap<BBId, u32>,
        ast: &Arena,
    ) {
        let mut pruned: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut retarget: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut pending_finally_prunes: Vec<Vec<u32>> = Vec::new();
        let original_blocks: std::collections::HashSet<u32> = (0..cfg.blocks.len() as u32).collect();
        let mut try_order: Vec<(usize, usize, SBId)> = try_cfg_blocks
            .iter()
            .enumerate()
            .map(|(index, &(_, try_sb))| (self.try_nesting_depth(ast, try_sb), index, try_sb))
            .collect();
        try_order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for &(_, _, try_sb) in &try_order {
            let try_head = match self.stmts[try_sb as usize]
                .try_first
                .and_then(|tf| self.stmts[tf as usize].block)
                .and_then(|b| stable_to_cfg.get(&b).copied())
            {
                Some(t) => Self::resolve_retarget(&retarget, t),
                None => continue,
            };
            if let Some(try_block_cfg) = self.stmts[try_sb as usize].block.and_then(|b| stable_to_cfg.get(&b).copied()) {
                if try_block_cfg != cfg.entry_block.get()
                    && !cfg.removed_blocks.contains(&try_block_cfg)
                    && cfg.block(try_block_cfg).stmts.len() == cfg.for_of_spliced.get(&crate::base::ids::BlockId::new(try_block_cfg)).copied().unwrap_or(0)
                    && cfg.block(try_block_cfg).successor_blocks.len() == 1
                    && cfg.block(try_block_cfg).successor_blocks[0] == try_head
                {
                    cfg.prune_basic_block(try_block_cfg);
                    retarget.insert(try_block_cfg, try_head);
                }
            }
            let catch_stable = self.stmts[try_sb as usize].catch_statement.and_then(|cs| self.stmts[cs as usize].block);
            let catch_head = catch_stable.and_then(|b| stable_to_cfg.get(&b).copied()).map(|b| Self::resolve_retarget(&retarget, b));
            let finally_sb = self.stmts[try_sb as usize].finally_statement;
            let finally_stable = finally_sb.and_then(|fs| self.stmts[fs as usize].block);
            let finally_block = finally_stable.and_then(|b| stable_to_cfg.get(&b).copied()).map(|b| Self::resolve_retarget(&retarget, b));
            let after_stable = self.stmts[try_sb as usize].after_final.and_then(|a| self.stmts[a as usize].block);
            let after_finally_block = after_stable.and_then(|b| stable_to_cfg.get(&b).copied()).map(|b| Self::resolve_retarget(&retarget, b));
            let source_blocks = self.source_blocks(cfg, &original_blocks, &retarget);
            let try_region = self.map_region(
                cfg,
                self.collect_region_blocks(self.stmts[try_sb as usize].try_first.and_then(|tf| self.stmts[tf as usize].block), finally_stable)
                    .as_ref(),
                stable_to_cfg,
                &retarget,
            );
            let catch_region = self.map_region(cfg, self.collect_region_blocks(catch_stable, finally_stable).as_ref(), stable_to_cfg, &retarget);
            let finally_region = self.map_region(cfg, self.collect_region_blocks(finally_stable, after_stable).as_ref(), stable_to_cfg, &retarget);
            let (try_bfs, try_tails) = self.bfs_trap_region(cfg, try_head, finally_block, try_region.as_ref(), &source_blocks);
            let (catch_bfs, catch_tails) = match catch_head {
                Some(ch) => self.bfs_trap_region(cfg, ch, finally_block, catch_region.as_ref(), &source_blocks),
                None => (Vec::new(), Vec::new()),
            };
            if !try_bfs.is_empty() && !catch_bfs.is_empty() {
                cfg.add_trap(crate::base::trap::Trap::new(try_bfs.clone(), catch_bfs.clone()));
            }
            let is_dummy_finally = finally_sb.map(|fs| self.stmts[fs as usize].code == "dummyFinally").unwrap_or(false);
            if is_dummy_finally {
                if catch_bfs.is_empty() {
                    continue;
                }
                if let Some(dummy_cfg) = finally_block {
                    self.build_traps_if_no_finally(cfg, arena, try_sb, &try_tails, &catch_bfs, &catch_tails, dummy_cfg, stable_to_cfg, &mut pruned);
                }
            } else if let Some(finally_cfg) = finally_block {
                let finally_bfs = self.build_traps_if_finally_exist(
                    cfg,
                    arena,
                    reg,
                    it,
                    &try_bfs,
                    &try_tails,
                    &catch_bfs,
                    &catch_tails,
                    finally_cfg,
                    after_finally_block,
                    finally_region.as_ref(),
                    &source_blocks,
                    &mut pruned,
                    &mut pending_finally_prunes,
                    &mut retarget,
                );
                if !finally_bfs.is_empty() {
                    cfg.try_regions.push(crate::graph::cfg::TryRegion {
                        try_blocks: try_bfs.iter().copied().map(crate::base::ids::BlockId::new).collect(),
                        catch_blocks: catch_bfs.iter().copied().map(crate::base::ids::BlockId::new).collect(),
                        finally_blocks: finally_bfs.into_iter().map(crate::base::ids::BlockId::new).collect(),
                        exit: after_finally_block.map(crate::base::ids::BlockId::new),
                    });
                }
            }
        }
        for finally_bfs in pending_finally_prunes {
            self.prune_original_finally_if_unreachable(cfg, &finally_bfs, &mut pruned);
        }
    }

    fn try_nesting_depth(&self, ast: &Arena, try_sb: SBId) -> usize {
        let mut depth = 0;
        let mut parent = self.stmts[try_sb as usize].ast_node.and_then(|node| ast.get(node).parent);
        while let Some(node) = parent {
            if ast.get(node).kind == 259 {
                depth += 1;
            }
            parent = ast.get(node).parent;
        }
        depth
    }

    fn resolve_retarget(retarget: &std::collections::HashMap<u32, u32>, mut block: u32) -> u32 {
        let mut steps = 0;
        while let Some(&next) = retarget.get(&block) {
            if next == block || steps > retarget.len() {
                break;
            }
            block = next;
            steps += 1;
        }
        block
    }

    fn collect_region_blocks(&self, start: Option<BBId>, end: Option<BBId>) -> Option<std::collections::HashSet<BBId>> {
        let end = end?;
        let start = match start {
            Some(start) => start,
            None => return Some(std::collections::HashSet::new()),
        };
        let mut tentative: std::collections::HashSet<BBId> = std::collections::HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(start);
        while let Some(curr) = queue.pop_front() {
            if tentative.contains(&curr) || curr == end {
                continue;
            }
            tentative.insert(curr);
            for &child in &self.blocks[curr as usize].nexts {
                if child != end {
                    queue.push_back(child);
                }
            }
        }
        let mut region = std::collections::HashSet::new();
        for &block in &tentative {
            let outside = block != start && self.blocks[block as usize].lasts.iter().any(|pred| !tentative.contains(pred));
            if !outside {
                region.insert(block);
            }
        }
        Some(region)
    }

    fn map_region(
        &self,
        cfg: &Cfg,
        region: Option<&std::collections::HashSet<BBId>>,
        stable_to_cfg: &std::collections::HashMap<BBId, u32>,
        retarget: &std::collections::HashMap<u32, u32>,
    ) -> Option<std::collections::HashSet<u32>> {
        let region = region?;
        let mut mapped = std::collections::HashSet::new();
        for &block in region {
            if let Some(&cfg_block) = stable_to_cfg.get(&block) {
                let cfg_block = Self::resolve_retarget(retarget, cfg_block);
                if !cfg.removed_blocks.contains(&cfg_block) {
                    mapped.insert(cfg_block);
                }
            }
        }
        Some(mapped)
    }

    fn source_blocks(&self, cfg: &Cfg, original_blocks: &std::collections::HashSet<u32>, retarget: &std::collections::HashMap<u32, u32>) -> std::collections::HashSet<u32> {
        original_blocks
            .iter()
            .map(|&block| Self::resolve_retarget(retarget, block))
            .filter(|block| !cfg.removed_blocks.contains(block))
            .collect()
    }

    fn build_traps_if_finally_exist(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reg: &mut Registry,
        it: &mut IrTransformer,
        try_bfs: &[u32],
        try_tails: &[u32],
        catch_bfs: &[u32],
        catch_tails: &[u32],
        finally_cfg: u32,
        after_finally_block: Option<u32>,
        finally_region: Option<&std::collections::HashSet<u32>>,
        source_blocks: &std::collections::HashSet<u32>,
        pruned: &mut std::collections::HashSet<u32>,
        pending_finally_prunes: &mut Vec<Vec<u32>>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) -> Vec<u32> {
        let (finally_bfs, finally_tails) = self.bfs_trap_region(cfg, finally_cfg, after_finally_block, finally_region, source_blocks);
        if finally_bfs.is_empty() {
            if !catch_bfs.is_empty() {
                self.link_unprotected_tails(cfg, try_tails, catch_bfs[0]);
            }
            return Vec::new();
        }
        let exceptional_finally = self.copy_finally_blocks(cfg, arena, reg, it, &finally_bfs, &finally_tails, after_finally_block);
        self.connect_exits(
            cfg,
            arena,
            reg,
            it,
            try_bfs,
            try_tails,
            catch_bfs,
            catch_tails,
            &finally_bfs,
            &finally_tails,
            after_finally_block,
            &exceptional_finally,
            pruned,
            retarget,
        );
        pending_finally_prunes.push(finally_bfs.clone());
        finally_bfs
    }

    fn copy_finally_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena, reg: &mut Registry, it: &mut IrTransformer, finally_bfs: &[u32], finally_tails: &[u32], finally_end: Option<u32>) -> Vec<u32> {
        let copied_blocks = self.copy_blocks(cfg, arena, finally_bfs, finally_end);
        let copied_tails = self.get_copied_tails(finally_bfs, finally_tails, &copied_blocks);
        let caught_ref = arena.add_value(ValueData::CaughtExceptionRef { type_id: reg.unknown_type_id() });
        let mut exception_stmts = Vec::new();
        let (exception_value, _) = it
            .vt
            .generate_assign_stmt_for_value_into(arena, caught_ref, &[crate::base::position::FullPosition::DEFAULT], &mut exception_stmts);
        cfg.block_mut(copied_blocks[0]).add_head(&exception_stmts);
        cfg.update_stmt_to_block(copied_blocks[0], &exception_stmts);
        cfg.unlink_predecessors_of_basic_block(copied_blocks[0]);
        let fall_through_tails = self.fall_through_copies(cfg, arena, &copied_tails, &copied_blocks);
        let mut result = copied_blocks.clone();
        if fall_through_tails.len() == 1 && cfg.block(fall_through_tails[0]).successor_blocks.is_empty() {
            let throw_stmt = arena.add_stmt(StmtKind::Throw { op: exception_value });
            cfg.block_mut(fall_through_tails[0]).add_stmt(throw_stmt);
            cfg.update_stmt_to_block(fall_through_tails[0], &[throw_stmt]);
        } else if !fall_through_tails.is_empty() {
            let join_idx = cfg.blocks.len() as u32;
            let mut join = BasicBlock::new();
            join.id = join_idx as i32;
            let throw_stmt = arena.add_stmt(StmtKind::Throw { op: exception_value });
            join.add_stmt(throw_stmt);
            cfg.add_block(join);
            cfg.update_stmt_to_block(join_idx, &[throw_stmt]);
            cfg.link_predecessors_of_basic_block(join_idx, &fall_through_tails);
            result.push(join_idx);
        }
        result
    }

    fn copy_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena, source_blocks: &[u32], fall_through_target: Option<u32>) -> Vec<u32> {
        let mut source_to_target: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut target_blocks = Vec::new();
        for &source in source_blocks {
            let target_idx = cfg.blocks.len() as u32;
            let mut target = BasicBlock::new();
            target.id = target_idx as i32;
            let source_stmts = cfg.block(source).stmts.clone();
            for &s in &source_stmts {
                let new_stmt = arena.clone_stmt(s);
                target.add_stmt(new_stmt);
            }
            let new_stmts = target.stmts.clone();
            cfg.add_block(target);
            cfg.update_stmt_to_block(target_idx, &new_stmts);
            source_to_target.insert(source, target_idx);
            target_blocks.push(target_idx);
        }
        for &source in source_blocks {
            let target = source_to_target[&source];
            let preds = cfg.block(source).predecessor_blocks.clone();
            for pred in preds {
                if let Some(&target_pred) = source_to_target.get(&pred) {
                    cfg.block_mut(target).add_predecessor_block(target_pred);
                }
            }
            let succs = cfg.block(source).successor_blocks.clone();
            for succ in succs {
                if let Some(&target_succ) = source_to_target.get(&succ) {
                    cfg.block_mut(target).add_successor_block(target_succ);
                } else if Some(succ) != fall_through_target {
                    cfg.link_basic_block(target, succ);
                }
            }
            let excs = cfg.block(source).exceptional_successor_blocks.clone().unwrap_or_default();
            for exc in *excs {
                if let Some(&target_exc) = source_to_target.get(&exc) {
                    cfg.link_exceptional_basic_block(target, target_exc);
                }
            }
        }
        target_blocks
    }

    fn get_copied_tails(&self, source_blocks: &[u32], source_tails: &[u32], copied_blocks: &[u32]) -> Vec<u32> {
        let mut copied_tails = Vec::new();
        for &tail in source_tails {
            if let Some(pos) = source_blocks.iter().position(|&b| b == tail) {
                copied_tails.push(copied_blocks[pos]);
            }
        }
        copied_tails
    }

    fn fall_through_copies(&self, cfg: &Cfg, arena: &IrArena, tails: &[u32], copied_blocks: &[u32]) -> Vec<u32> {
        let mut fall_through = Vec::new();
        for &tail in tails {
            if self.is_return_terminator(cfg, arena, tail) || self.ends_with_throw(cfg, arena, tail) {
                continue;
            }
            let successors = &cfg.block(tail).successor_blocks;
            let stays_in_copy = successors.iter().all(|s| copied_blocks.contains(s));
            if stays_in_copy {
                fall_through.push(tail);
            }
        }
        fall_through
    }

    fn connect_exits(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reg: &mut Registry,
        it: &mut IrTransformer,
        try_bfs: &[u32],
        try_tails: &[u32],
        catch_bfs: &[u32],
        catch_tails: &[u32],
        finally_bfs: &[u32],
        finally_tails: &[u32],
        finally_end: Option<u32>,
        exceptional_finally: &[u32],
        pruned: &mut std::collections::HashSet<u32>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) {
        for &block in try_bfs {
            if pruned.contains(&block) || !self.ends_with_throw(cfg, arena, block) || cfg.block(block).successor_blocks.is_empty() {
                continue;
            }
            cfg.unlink_successors_of_basic_block(block);
        }
        let try_catch_region: std::collections::HashSet<u32> = try_bfs.iter().chain(catch_bfs.iter()).copied().collect();
        let abort_tails = self.splice_finally_after_abort(
            cfg,
            arena,
            reg,
            it,
            try_tails,
            catch_tails,
            finally_bfs,
            finally_tails,
            &try_catch_region,
            finally_end,
            pruned,
            retarget,
        );
        let shared_finally = finally_bfs[0];
        let exceptional_handler = exceptional_finally[0];
        if !catch_bfs.is_empty() {
            let fall_through_catch_tails: Vec<u32> = catch_tails
                .iter()
                .copied()
                .filter(|&t| !pruned.contains(&t) && !abort_tails.contains(&t) && !self.ends_with_throw(cfg, arena, t) && cfg.block(t).successor_blocks.is_empty())
                .collect();
            cfg.link_predecessors_of_basic_block(shared_finally, &fall_through_catch_tails);
        }
        let try_handler = if !catch_bfs.is_empty() { catch_bfs[0] } else { exceptional_handler };
        let live_try_tails: Vec<u32> = try_tails.iter().copied().filter(|t| !pruned.contains(t)).collect();
        self.link_unprotected_tails(cfg, &live_try_tails, try_handler);
        if !catch_bfs.is_empty() {
            let live_catch_tails: Vec<u32> = catch_tails.iter().copied().filter(|t| !pruned.contains(t)).collect();
            self.link_unprotected_tails(cfg, &live_catch_tails, exceptional_handler);
        }
    }

    fn splice_finally_after_abort(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reg: &mut Registry,
        it: &mut IrTransformer,
        try_tails: &[u32],
        catch_tails: &[u32],
        finally_bfs: &[u32],
        finally_tails: &[u32],
        try_catch_region: &std::collections::HashSet<u32>,
        finally_end: Option<u32>,
        pruned: &mut std::collections::HashSet<u32>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) -> std::collections::HashSet<u32> {
        let mut abort_tails = std::collections::HashSet::new();
        let finally_head = finally_bfs[0];
        for &tail in try_tails.iter().chain(catch_tails.iter()) {
            if !self.is_abort_tail(cfg, arena, tail, finally_head, try_catch_region) {
                continue;
            }
            abort_tails.insert(tail);
            self.link_finally_copy_after(cfg, arena, reg, it, tail, finally_bfs, finally_tails, finally_end, pruned, retarget);
        }
        abort_tails
    }

    fn link_finally_copy_after(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reg: &mut Registry,
        it: &mut IrTransformer,
        abort_tail: u32,
        finally_bfs: &[u32],
        finally_tails: &[u32],
        finally_end: Option<u32>,
        pruned: &mut std::collections::HashSet<u32>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) {
        let original_successors = cfg.block(abort_tail).successor_blocks.clone();
        cfg.unlink_successors_of_basic_block(abort_tail);
        let (copied_blocks, copied_tails) = self.duplicate_finally(cfg, arena, finally_bfs, finally_tails, finally_end);
        let source_return = self.take_return_stmt(cfg, arena, abort_tail);
        let slot = source_return.map(|ret| self.return_value_slot(cfg, arena, reg, it, abort_tail, ret));
        self.attach_finally_copy(cfg, abort_tail, copied_blocks[0], pruned, retarget);
        if let (Some(ret), Some(slot)) = (source_return, slot) {
            self.place_return_after_finally(cfg, arena, &copied_tails, &copied_blocks, slot, ret);
            return;
        }
        let fall_through = self.fall_through_copies(cfg, arena, &copied_tails, &copied_blocks);
        self.link_fall_through(cfg, &fall_through, &original_successors);
    }

    fn duplicate_finally(&self, cfg: &mut Cfg, arena: &mut IrArena, finally_bfs: &[u32], finally_tails: &[u32], finally_end: Option<u32>) -> (Vec<u32>, Vec<u32>) {
        let copied_blocks = self.copy_blocks(cfg, arena, finally_bfs, finally_end);
        let copied_tails = self.get_copied_tails(finally_bfs, finally_tails, &copied_blocks);
        (copied_blocks, copied_tails)
    }

    fn take_return_stmt(&self, cfg: &mut Cfg, arena: &IrArena, block: u32) -> Option<StmtId> {
        if !self.is_return_terminator(cfg, arena, block) {
            return None;
        }
        let last = *cfg.block(block).stmts.last().unwrap();
        cfg.block_mut(block).remove_tail();
        Some(last)
    }

    fn return_value_slot(&self, cfg: &mut Cfg, arena: &mut IrArena, reg: &mut Registry, it: &mut IrTransformer, block: u32, source_return: StmtId) -> u32 {
        match arena.stmt(source_return).kind.clone() {
            StmtKind::Return { op } => {
                if let ValueData::Local(l) = arena.value(op) {
                    if l.name.starts_with(crate::common::consts::TEMP_LOCAL_PREFIX) {
                        return op;
                    }
                }
                self.assign_return_slot(cfg, arena, it, block, op, source_return)
            }
            _ => {
                let undef = it.vt.undefined_const(arena, reg);
                self.assign_return_slot(cfg, arena, it, block, undef, source_return)
            }
        }
    }

    fn assign_return_slot(&self, cfg: &mut Cfg, arena: &mut IrArena, it: &mut IrTransformer, block: u32, value: u32, source_return: StmtId) -> u32 {
        let positions = self.return_positions(arena, source_return);
        let mut stmts = Vec::new();
        let (slot, _) = it.vt.generate_assign_stmt_for_value_into(arena, value, &positions, &mut stmts);
        for &s in &stmts {
            cfg.block_mut(block).add_stmt(s);
        }
        cfg.update_stmt_to_block(block, &stmts);
        slot
    }

    fn return_positions(&self, arena: &IrArena, stmt: StmtId) -> Vec<crate::base::position::FullPosition> {
        match &arena.stmt(stmt).common.origin_full_position {
            Some(origin) => vec![*origin],
            None => vec![crate::base::position::FullPosition::DEFAULT],
        }
    }

    fn attach_finally_copy(&self, cfg: &mut Cfg, abort_tail: u32, copy_head: u32, pruned: &mut std::collections::HashSet<u32>, retarget: &mut std::collections::HashMap<u32, u32>) {
        if !cfg.block(abort_tail).stmts.is_empty() {
            cfg.link_basic_block(abort_tail, copy_head);
            return;
        }
        cfg.replace_basic_block_in_predecessors(abort_tail, copy_head);
        pruned.insert(abort_tail);
        retarget.insert(abort_tail, copy_head);
    }

    fn place_return_after_finally(&self, cfg: &mut Cfg, arena: &mut IrArena, copied_tails: &[u32], copied_blocks: &[u32], slot: u32, source_return: StmtId) {
        let alive_tails = self.fall_through_copies(cfg, arena, copied_tails, copied_blocks);
        if alive_tails.is_empty() {
            return;
        }
        let return_idx = cfg.blocks.len() as u32;
        let mut return_block = BasicBlock::new();
        return_block.id = return_idx as i32;
        let return_stmt = arena.add_stmt(StmtKind::Return { op: slot });
        arena.stmt_mut(return_stmt).common.origin_full_position = arena.stmt(source_return).common.origin_full_position;
        return_block.add_stmt(return_stmt);
        cfg.add_block(return_block);
        cfg.update_stmt_to_block(return_idx, &[return_stmt]);
        self.link_fall_through(cfg, &alive_tails, &[return_idx]);
    }

    fn link_fall_through(&self, cfg: &mut Cfg, tails: &[u32], targets: &[u32]) {
        for &target in targets {
            cfg.link_predecessors_of_basic_block(target, tails);
        }
    }

    fn is_abort_tail(&self, cfg: &Cfg, arena: &IrArena, block: u32, finally_head: u32, try_catch_region: &std::collections::HashSet<u32>) -> bool {
        let successors = &cfg.block(block).successor_blocks;
        if successors.contains(&finally_head) {
            return false;
        }
        if successors.is_empty() {
            return self.is_return_terminator(cfg, arena, block);
        }
        for &succ in successors {
            if try_catch_region.contains(&succ) {
                return false;
            }
        }
        true
    }

    fn prune_original_finally_if_unreachable(&self, cfg: &mut Cfg, finally_bfs: &[u32], pruned: &mut std::collections::HashSet<u32>) {
        if finally_bfs.is_empty() {
            return;
        }
        let head = finally_bfs[0];
        if !cfg.block(head).predecessor_blocks.is_empty() {
            return;
        }
        let finally_set: std::collections::HashSet<u32> = finally_bfs.iter().copied().collect();
        let mut outgoing: Vec<u32> = Vec::new();
        for &block in finally_bfs {
            for &succ in &cfg.block(block).successor_blocks {
                if !finally_set.contains(&succ) {
                    outgoing.push(succ);
                }
            }
            cfg.unlink_predecessors_and_successors_of_basic_block(block);
            cfg.removed_blocks.insert(block);
            pruned.insert(block);
        }
        for succ in outgoing {
            let exc_pred_empty = cfg.block(succ).exceptional_predecessor_blocks.as_ref().map(|v| v.is_empty()).unwrap_or(true);
            if cfg.block(succ).predecessor_blocks.is_empty() && exc_pred_empty {
                cfg.unlink_predecessors_and_successors_of_basic_block(succ);
                cfg.removed_blocks.insert(succ);
                pruned.insert(succ);
            }
        }
    }

    fn build_traps_if_no_finally(
        &self,
        cfg: &mut Cfg,
        arena: &IrArena,
        _try_sb: SBId,
        try_tails: &[u32],
        catch_bfs: &[u32],
        catch_tails: &[u32],
        dummy_cfg: u32,
        _stable_to_cfg: &std::collections::HashMap<BBId, u32>,
        pruned: &mut std::collections::HashSet<u32>,
    ) {
        let fall_through_sources = cfg.block(dummy_cfg).predecessor_blocks.clone();
        let mapped_after = cfg.block(dummy_cfg).successor_blocks.first().copied();
        cfg.prune_basic_block(dummy_cfg);
        pruned.insert(dummy_cfg);
        let block_after_finally = mapped_after.or_else(|| self.find_unique_catch_tail_target(cfg, arena, catch_tails));
        if let Some(after) = block_after_finally {
            for source in fall_through_sources {
                if pruned.contains(&source) || !cfg.block(source).successor_blocks.is_empty() || self.is_return_terminator(cfg, arena, source) || self.ends_with_throw(cfg, arena, source) {
                    continue;
                }
                cfg.link_basic_block(source, after);
            }
            for &catch_tail in catch_tails {
                if !self.ends_with_throw(cfg, arena, catch_tail) && cfg.block(catch_tail).successor_blocks.is_empty() {
                    cfg.link_basic_block(catch_tail, after);
                }
            }
            for &catch_block in catch_bfs {
                if pruned.contains(&catch_block)
                    || !cfg.block(catch_block).successor_blocks.is_empty()
                    || self.is_return_terminator(cfg, arena, catch_block)
                    || self.ends_with_throw(cfg, arena, catch_block)
                {
                    continue;
                }
                cfg.link_basic_block(catch_block, after);
            }
        }
        self.link_unprotected_tails(cfg, try_tails, catch_bfs[0]);
    }

    fn find_unique_catch_tail_target(&self, cfg: &Cfg, arena: &IrArena, catch_tails: &[u32]) -> Option<u32> {
        let mut targets: Vec<u32> = Vec::new();
        for &tail in catch_tails {
            if self.is_return_terminator(cfg, arena, tail) || self.ends_with_throw(cfg, arena, tail) {
                continue;
            }
            for &succ in &cfg.block(tail).successor_blocks {
                if !targets.contains(&succ) {
                    targets.push(succ);
                }
            }
        }
        if targets.len() == 1 { Some(targets[0]) } else { None }
    }

    fn link_unprotected_tails(&self, cfg: &mut Cfg, tails: &[u32], handler: u32) {
        for &tail in tails {
            let has_exceptional = cfg.block(tail).exceptional_successor_blocks.as_ref().map(|v| !v.is_empty()).unwrap_or(false);
            if has_exceptional {
                continue;
            }
            cfg.link_exceptional_basic_block(tail, handler);
        }
    }

    fn is_return_terminator(&self, cfg: &Cfg, arena: &IrArena, block: u32) -> bool {
        match cfg.block(block).stmts.last() {
            Some(&s) => matches!(arena.stmt(s).kind, StmtKind::Return { .. } | StmtKind::ReturnVoid),
            None => false,
        }
    }

    fn ends_with_throw(&self, cfg: &Cfg, arena: &IrArena, block: u32) -> bool {
        match cfg.block(block).stmts.last() {
            Some(&s) => matches!(arena.stmt(s).kind, StmtKind::Throw { .. }),
            None => false,
        }
    }

    fn bfs_trap_region(&self, cfg: &Cfg, start: u32, end: Option<u32>, region: Option<&std::collections::HashSet<u32>>, source_blocks: &std::collections::HashSet<u32>) -> (Vec<u32>, Vec<u32>) {
        let mut bfs = Vec::new();
        let mut tails = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(start);
        while let Some(curr) = queue.pop_front() {
            if visited.contains(&curr) {
                continue;
            }
            visited.insert(curr);
            bfs.push(curr);
            let successors = cfg.block(curr).successor_blocks.clone();
            let exceptional = cfg.block(curr).exceptional_successor_blocks.clone().unwrap_or_default();
            if successors.is_empty() && exceptional.is_empty() {
                tails.push(curr);
            }
            for succ in successors {
                let leaves = match end {
                    Some(e) if succ == e => true,
                    _ => match region {
                        Some(region) => !region.contains(&succ) && source_blocks.contains(&succ),
                        None => false,
                    },
                };
                if leaves {
                    if !tails.contains(&curr) {
                        tails.push(curr);
                    }
                } else {
                    queue.push_back(succ);
                }
            }
            for succ in *exceptional {
                if Some(succ) != end {
                    queue.push_back(succ);
                } else if !tails.contains(&curr) {
                    tails.push(curr);
                }
            }
        }
        (bfs, tails)
    }

    fn find_first_conditional_operator(&self, cfg: &Cfg, arena: &IrArena, block_idx: u32) -> Option<(usize, usize, usize)> {
        self.find_first_conditional_in_stmts(arena, &cfg.block(block_idx).stmts)
    }

    fn find_first_conditional_in_stmts(&self, arena: &IrArena, stmts: &[StmtId]) -> Option<(usize, usize, usize)> {
        let true_prefix = crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT;
        let false_prefix = crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT;
        let end_prefix = crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_END_STMT;
        let mut if_true_pos: i32 = -1;
        let mut if_false_pos: i32 = -1;
        let mut end_pos: i32 = -1;
        let mut index_no = String::new();
        for (i, &s) in stmts.iter().enumerate() {
            if let StmtKind::Dummy { marker } = &arena.stmt(s).kind {
                if marker.starts_with(true_prefix) && if_true_pos == -1 {
                    if_true_pos = i as i32;
                    index_no = marker[true_prefix.len()..].to_string();
                } else if *marker == format!("{}{}", false_prefix, index_no) && if_true_pos != -1 {
                    if_false_pos = i as i32;
                } else if *marker == format!("{}{}", end_prefix, index_no) && if_true_pos != -1 {
                    end_pos = i as i32;
                }
            }
        }
        if if_true_pos == -1 || if_false_pos == -1 || end_pos == -1 {
            return None;
        }
        Some((if_true_pos as usize, if_false_pos as usize, end_pos as usize))
    }

    pub fn rebuild_conditional_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena) {
        if self.in_builder_method {
            let dummy_prefix = crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR;
            let mut to_remove: Vec<StmtId> = Vec::new();
            for i in 0..cfg.blocks.len() as u32 {
                for &s in &cfg.block(i).stmts {
                    if matches!(&arena.stmt(s).kind, StmtKind::Dummy { marker } if marker.starts_with(dummy_prefix)) {
                        to_remove.push(s);
                    }
                }
            }
            for s in to_remove {
                cfg.remove(s);
            }
            return;
        }
        let end_prefix = crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_END_STMT;
        let mut worklist: Vec<u32> = Vec::new();
        for i in 0..cfg.blocks.len() as u32 {
            if cfg
                .block(i)
                .stmts
                .iter()
                .any(|&s| matches!(&arena.stmt(s).kind, StmtKind::Dummy { marker } if marker.starts_with(end_prefix)))
            {
                worklist.push(i);
            }
        }
        for block_idx in worklist {
            if self.find_first_conditional_operator(cfg, arena, block_idx).is_some() {
                self.rebuild_single_conditional_block(cfg, arena, block_idx);
            }
        }
    }

    fn rebuild_single_conditional_block(&self, cfg: &mut Cfg, arena: &mut IrArena, block_idx: u32) {
        let (if_true_pos, if_false_pos, end_pos) = match self.find_first_conditional_operator(cfg, arena, block_idx) {
            Some(p) => p,
            None => return,
        };
        let stmts = cfg.block(block_idx).stmts.clone();
        let top_stmts = stmts[..if_true_pos].to_vec();
        let true_stmts = stmts[if_true_pos + 1..if_false_pos].to_vec();
        let false_stmts = stmts[if_false_pos + 1..end_pos].to_vec();
        let rest_stmts = if end_pos + 1 < stmts.len() { stmts[end_pos + 1..].to_vec() } else { Vec::new() };
        let orig_succs = cfg.block(block_idx).successor_blocks.clone();
        let orig_preds = cfg.block(block_idx).predecessor_blocks.clone();
        let top_idx = cfg.blocks.len() as u32;
        let mut top_block = BasicBlock::new();
        top_block.id = top_idx as i32;
        top_block.stmts = top_stmts.clone();
        cfg.add_block(top_block);
        if cfg.entry_block.get() == block_idx {
            cfg.entry_block = crate::base::ids::BlockId::new(top_idx);
        }
        for &p in &orig_preds {
            let mut succs = cfg.block(p).successor_blocks.clone();
            for s in succs.iter_mut() {
                if *s == block_idx {
                    *s = top_idx;
                }
            }
            cfg.block_mut(p).successor_blocks = succs;
            cfg.block_mut(top_idx).add_predecessor_block(p);
        }
        for &s in &stmts {
            if matches!(&arena.stmt(s).kind, StmtKind::Dummy { marker } if marker.starts_with(crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR)) {
                cfg.remove(s);
            }
        }
        cfg.block_mut(block_idx).stmts.clear();
        cfg.removed_blocks.insert(block_idx);
        cfg.block_remap.insert(crate::base::ids::BlockId::new(block_idx), crate::base::ids::BlockId::new(top_idx));
        for &s in &orig_succs {
            cfg.block_mut(block_idx).remove_successor_block(s);
            cfg.block_mut(s).remove_predecessor_block(block_idx);
        }
        let (true_top, true_bottoms) = self.generate_conditional_branch(cfg, arena, &true_stmts);
        let (false_top, false_bottoms) = self.generate_conditional_branch(cfg, arena, &false_stmts);
        cfg.block_mut(top_idx).add_successor_block(true_top);
        cfg.block_mut(top_idx).add_successor_block(false_top);
        cfg.block_mut(true_top).add_predecessor_block(top_idx);
        cfg.block_mut(false_top).add_predecessor_block(top_idx);
        let mut bottoms = true_bottoms;
        bottoms.extend(false_bottoms);
        if rest_stmts.is_empty() {
            for &b in &bottoms {
                cfg.block_mut(b).successor_blocks = orig_succs.clone();
                for &s in &orig_succs {
                    cfg.block_mut(s).add_predecessor_block(b);
                }
            }
        } else {
            let bottom_idx = cfg.blocks.len() as u32;
            let mut bottom_block = BasicBlock::new();
            bottom_block.id = bottom_idx as i32;
            bottom_block.stmts = rest_stmts.clone();
            bottom_block.successor_blocks = orig_succs.clone();
            cfg.add_block(bottom_block);
            cfg.update_stmt_to_block(bottom_idx, &rest_stmts);
            cfg.link_predecessors_of_basic_block(bottom_idx, &bottoms);
            for &s in &orig_succs {
                cfg.block_mut(s).add_predecessor_block(bottom_idx);
            }
            self.remove_unnecessary_conditional_block(cfg, arena, bottom_idx);
            if !cfg.removed_blocks.contains(&bottom_idx) && self.find_first_conditional_operator(cfg, arena, bottom_idx).is_some() {
                self.rebuild_single_conditional_block(cfg, arena, bottom_idx);
            }
        }
    }

    fn generate_conditional_branch(&self, cfg: &mut Cfg, arena: &mut IrArena, stmts: &[StmtId]) -> (u32, Vec<u32>) {
        let (it_pos, if_pos, end_pos) = match self.find_first_conditional_in_stmts(arena, stmts) {
            Some(p) => p,
            None => {
                let idx = cfg.blocks.len() as u32;
                let mut block = BasicBlock::new();
                block.id = idx as i32;
                block.stmts = stmts.to_vec();
                cfg.add_block(block);
                cfg.update_stmt_to_block(idx, stmts);
                return (idx, vec![idx]);
            }
        };
        let top_idx = cfg.blocks.len() as u32;
        let mut top = BasicBlock::new();
        top.id = top_idx as i32;
        top.stmts = stmts[..it_pos].to_vec();
        let top_stmts = top.stmts.clone();
        cfg.add_block(top);
        cfg.update_stmt_to_block(top_idx, &top_stmts);
        let (true_top, true_bottoms) = self.generate_conditional_branch(cfg, arena, &stmts[it_pos + 1..if_pos]);
        let (false_top, false_bottoms) = self.generate_conditional_branch(cfg, arena, &stmts[if_pos + 1..end_pos]);
        cfg.block_mut(top_idx).add_successor_block(true_top);
        cfg.block_mut(top_idx).add_successor_block(false_top);
        cfg.block_mut(true_top).add_predecessor_block(top_idx);
        cfg.block_mut(false_top).add_predecessor_block(top_idx);
        let mut bottoms = true_bottoms;
        bottoms.extend(false_bottoms);
        if end_pos + 1 < stmts.len() {
            let rest = stmts[end_pos + 1..].to_vec();
            let extra_idx = cfg.blocks.len() as u32;
            let mut extra = BasicBlock::new();
            extra.id = extra_idx as i32;
            extra.stmts = rest.clone();
            cfg.add_block(extra);
            cfg.update_stmt_to_block(extra_idx, &rest);
            cfg.link_predecessors_of_basic_block(extra_idx, &bottoms);
            bottoms = vec![extra_idx];
        }
        (top_idx, bottoms)
    }

    fn remove_unnecessary_conditional_block(&self, cfg: &mut Cfg, arena: &mut IrArena, bottom_idx: u32) -> Vec<u32> {
        let first_stmt = match cfg.block(bottom_idx).stmts.first() {
            Some(&s) => s,
            None => return vec![bottom_idx],
        };
        let (target_value, temp_result_value) = match &arena.stmt(first_stmt).kind {
            StmtKind::Assign { left, right } => (*left, *right),
            _ => return vec![bottom_idx],
        };
        if !matches!(arena.value(target_value), ValueData::Local(_)) {
            return vec![bottom_idx];
        }
        if !matches!(arena.value(temp_result_value), ValueData::Local(l) if l.name.starts_with('%')) {
            return vec![bottom_idx];
        }
        let preds = cfg.block(bottom_idx).predecessor_blocks.clone();
        let mut new_preds: Vec<u32> = Vec::new();
        for pred in preds {
            let mut replace_success = false;
            new_preds.extend(self.replace_temp_recursively(cfg, arena, pred, target_value, temp_result_value, &mut replace_success));
        }
        cfg.unlink_predecessors_of_basic_block(bottom_idx);
        cfg.block_mut(bottom_idx).remove_head();
        if cfg.block(bottom_idx).stmts.is_empty() {
            let succs = cfg.block(bottom_idx).successor_blocks.clone();
            cfg.unlink_successors_of_basic_block(bottom_idx);
            cfg.removed_blocks.insert(bottom_idx);
            for &np in &new_preds {
                for &s in &succs {
                    cfg.link_basic_block(np, s);
                }
            }
            new_preds
        } else {
            cfg.link_predecessors_of_basic_block(bottom_idx, &new_preds);
            vec![bottom_idx]
        }
    }

    fn replace_temp_recursively(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        block_idx: u32,
        target_value: crate::base::ir::ValueId,
        temp_result_value: crate::base::ir::ValueId,
        replace_success: &mut bool,
    ) -> Vec<u32> {
        let stmts = cfg.block(block_idx).stmts.clone();
        let mut temp_reassign_stmt: Option<StmtId> = None;
        for &s in stmts.iter().rev() {
            let (left, right) = match &arena.stmt(s).kind {
                StmtKind::Assign { left, right } => (*left, *right),
                _ => continue,
            };
            if left != temp_result_value {
                continue;
            }
            if matches!(arena.value(right), ValueData::Local(l) if l.name.starts_with('%')) {
                temp_reassign_stmt = Some(s);
                continue;
            }
            *replace_success = true;
            arena.stmt_mut(s).kind = StmtKind::Assign { left: target_value, right };
        }
        self.resolve_bottom_blocks_for_temp_reassign(cfg, arena, temp_reassign_stmt, block_idx, target_value, replace_success)
    }

    fn resolve_bottom_blocks_for_temp_reassign(
        &self,
        cfg: &mut Cfg,
        arena: &mut IrArena,
        reassign: Option<StmtId>,
        block_idx: u32,
        target_value: crate::base::ir::ValueId,
        replace_success: &mut bool,
    ) -> Vec<u32> {
        let reassign = match reassign {
            Some(s) => s,
            None => return vec![block_idx],
        };
        let prev_temp = match &arena.stmt(reassign).kind {
            StmtKind::Assign { right, .. } => *right,
            _ => return vec![block_idx],
        };
        let preds = cfg.block(block_idx).predecessor_blocks.clone();
        let mut new_preds: Vec<u32> = Vec::new();
        for pred in preds {
            new_preds.extend(self.replace_temp_recursively(cfg, arena, pred, target_value, prev_temp, replace_success));
        }
        if *replace_success {
            cfg.unlink_predecessors_of_basic_block(block_idx);
            cfg.block_mut(block_idx).stmts.retain(|&s| s != reassign);
        } else {
            let right = match &arena.stmt(reassign).kind {
                StmtKind::Assign { right, .. } => *right,
                _ => prev_temp,
            };
            arena.stmt_mut(reassign).kind = StmtKind::Assign { left: target_value, right };
        }
        if cfg.block(block_idx).stmts.is_empty() {
            cfg.unlink_successors_of_basic_block(block_idx);
            cfg.removed_blocks.insert(block_idx);
            new_preds
        } else if *replace_success {
            cfg.link_predecessors_of_basic_block(block_idx, &new_preds);
            vec![block_idx]
        } else {
            vec![]
        }
    }

    pub fn rebuild_if_blocks(&self, cfg: &mut Cfg, arena: &IrArena) {
        let end_prefix = crate::common::ir_transformer::DUMMY_IF_OPERATOR_END;
        let mut initial: Vec<u32> = Vec::new();
        for i in 0..cfg.blocks.len() as u32 {
            if let Some(&last) = cfg.block(i).stmts.last() {
                if matches!(&arena.stmt(last).kind, StmtKind::Dummy { marker } if marker.starts_with(end_prefix)) {
                    initial.push(i);
                }
            }
        }
        for block_idx in initial {
            self.split_logical_recursive(cfg, arena, block_idx);
        }
    }

    fn split_logical_recursive(&self, cfg: &mut Cfg, arena: &IrArena, block_idx: u32) {
        if let Some((signal_pos, end_pos, is_or)) = self.find_logical_operator(cfg, arena, block_idx) {
            if let Some(second_idx) = self.split_logical_block(cfg, block_idx, signal_pos, end_pos, is_or) {
                self.split_logical_recursive(cfg, arena, block_idx);
                self.split_logical_recursive(cfg, arena, second_idx);
            }
        }
    }

    fn find_logical_operator(&self, cfg: &Cfg, arena: &IrArena, block_idx: u32) -> Option<(usize, usize, bool)> {
        let stmts = &cfg.block(block_idx).stmts;
        let end_prefix = crate::common::ir_transformer::DUMMY_IF_OPERATOR_END;
        let or_signal = crate::common::ir_transformer::DUMMY_IF_OPERATOR_OR_SIGNAL;
        let and_signal = crate::common::ir_transformer::DUMMY_IF_OPERATOR_AND_SIGNAL;
        for signal in [or_signal, and_signal] {
            let mut signal_pos: i32 = -1;
            let mut end_pos: i32 = -1;
            let mut depth_no = String::new();
            for i in (0..stmts.len()).rev() {
                if let StmtKind::Dummy { marker } = &arena.stmt(stmts[i]).kind {
                    if marker.starts_with(end_prefix) && end_pos == -1 {
                        end_pos = i as i32;
                        depth_no = marker[end_prefix.len()..].to_string();
                    } else if *marker == format!("{}{}", signal, depth_no) {
                        signal_pos = i as i32;
                    }
                }
            }
            if signal_pos != -1 {
                return Some((signal_pos as usize, end_pos as usize, signal == or_signal));
            }
        }
        None
    }

    fn split_logical_block(&self, cfg: &mut Cfg, block_idx: u32, signal_pos: usize, end_pos: usize, is_or: bool) -> Option<u32> {
        let successors = cfg.block(block_idx).successor_blocks.clone();
        if successors.len() != 1 && successors.len() != 2 {
            return None;
        }
        let stmts = cfg.block(block_idx).stmts.clone();
        let second_stmts = stmts[signal_pos + 1..end_pos].to_vec();
        let kept_stmts = stmts[..signal_pos].to_vec();
        let signal_stmt = stmts[signal_pos];
        let end_stmt = stmts[end_pos];
        let true_block = successors[0];
        let false_block = if successors.len() == 2 { successors[1] } else { successors[0] };

        let second_idx = cfg.blocks.len() as u32;
        let mut second = BasicBlock::new();
        second.id = second_idx as i32;
        second.stmts = second_stmts;
        cfg.add_block(second);

        cfg.block_mut(block_idx).stmts = kept_stmts;
        cfg.block_mut(block_idx).successor_blocks.clear();
        cfg.remove(signal_stmt);
        cfg.remove(end_stmt);
        cfg.block_mut(false_block).remove_predecessor_block(block_idx);
        if true_block != false_block {
            cfg.block_mut(true_block).remove_predecessor_block(block_idx);
        }
        if is_or {
            Self::link_blocks(cfg, block_idx, true_block);
            Self::link_blocks(cfg, block_idx, second_idx);
            Self::link_blocks(cfg, second_idx, true_block);
            Self::link_blocks(cfg, second_idx, false_block);
        } else {
            Self::link_blocks(cfg, block_idx, second_idx);
            Self::link_blocks(cfg, block_idx, false_block);
            Self::link_blocks(cfg, second_idx, true_block);
            Self::link_blocks(cfg, second_idx, false_block);
        }
        Some(second_idx)
    }

    fn link_blocks(cfg: &mut Cfg, from: u32, to: u32) {
        cfg.block_mut(from).add_successor_block(to);
        cfg.block_mut(to).add_predecessor_block(from);
    }
}

fn invoke_method_name(reg: &Registry, invoke: &InvokeExprData) -> String {
    if invoke.method_sig_id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            return sig.method_sub_signature.method_name.clone();
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return sig.method_sub_signature.method_name.clone();
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                return sig.method_sub_signature.method_name.clone();
            }
        }
    }
    String::new()
}

impl Default for CfgBuilder {
    fn default() -> Self {
        Self::new()
    }
}
