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

use crate::ast::{Arena, FieldValue, NodeId};
use crate::scanner::Scanner;
use crate::syntax_kind::SyntaxKind as K;
use crate::text::{skip_trivia, substring};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub start: u32,
    pub end: u32,
    pub code: &'static str,
    pub message: &'static str,
}

pub struct ParseResult {
    pub arena: Arena,
    pub root: NodeId,
    pub diagnostics: Vec<ParseDiagnostic>,
}

impl ParseResult {
    pub fn into_parts(self) -> (Arena, NodeId) {
        (self.arena, self.root)
    }
}

pub struct Parser {
    pub arena: Arena,
    pub scanner: Scanner,
    pub context_flags: u32,
    pub source_flags: u32,
    pub file_name: String,
    pub is_declaration_file: bool,
    pub language_variant: u32,
    pub parse_diagnostics: Vec<(u32, u32)>,
    pub node_count: u32,
    pub identifier_count: u32,
    pub ets_flags: u32,
    pub components: Vec<String>,
    pub custom_component: String,
    pub styles_type: String,
    pub extend_components: Vec<(String, String)>,
    pub state_styles_root: Option<String>,
    pub extend_instance: Option<String>,
    pub struct_props_type_literal: Option<NodeId>,
}

const ETS_CONTEXT: u32 = 1073741824;
const AMBIENT: u32 = 16777216;
const DISALLOW_IN: u32 = 4096;
const DECORATOR: u32 = 16384;
const YIELD: u32 = 8192;
const AWAIT: u32 = 32768;

const ETS_STRUCT: u32 = 2;
const ETS_EXTEND: u32 = 4;
const ETS_STYLES: u32 = 8;
const ETS_BUILD: u32 = 16;
const ETS_BUILDER: u32 = 32;
const ETS_COMPONENTS: u32 = 128;
const ETS_NEW_EXPR: u32 = 256;
const UI_CALLBACK: u32 = 512;
const NO_ETS_COMPONENT: u32 = 4096;

impl Parser {
    pub fn new(file_name: &str, text: Vec<u16>, language_version: u32, script_kind: u32) -> Parser {
        let is_ets = file_name.ends_with(".ets") || script_kind == 8;
        let mut context_flags = if is_ets { ETS_CONTEXT } else { 0 };
        let is_declaration_file = file_name.ends_with(".d.ts") || file_name.ends_with(".d.ets");
        if is_declaration_file {
            context_flags |= AMBIENT;
        }
        let mut scanner = Scanner::new(language_version, true, 0, text, 0, None);
        scanner.set_ets_context(is_ets);
        Parser {
            arena: Arena::new(),
            scanner,
            context_flags,
            source_flags: context_flags,
            file_name: file_name.to_string(),
            is_declaration_file,
            language_variant: 0,
            parse_diagnostics: Vec::new(),
            node_count: 0,
            identifier_count: 0,
            ets_flags: 0,
            components: Vec::new(),
            custom_component: String::new(),
            styles_type: String::new(),
            extend_components: Vec::new(),
            state_styles_root: None,
            extend_instance: None,
            struct_props_type_literal: None,
        }
    }

    pub fn set_ets_options(&mut self, components: Vec<String>, custom_component: String) {
        self.components = components;
        self.custom_component = custom_component;
    }

    pub fn set_ets_styles_extend(&mut self, styles_type: String, extend_components: Vec<(String, String)>) {
        self.styles_type = styles_type;
        self.extend_components = extend_components;
    }

    fn in_ets_context(&self) -> bool {
        self.context_flags & ETS_CONTEXT != 0
    }

    fn in_ets_flag(&self, flag: u32) -> bool {
        self.ets_flags & flag != 0
    }

    fn set_ets_flag(&mut self, flag: u32, on: bool) {
        if on {
            self.ets_flags |= flag;
        } else {
            self.ets_flags &= !flag;
        }
    }

    fn in_struct_context(&self) -> bool {
        self.in_ets_context() && self.in_ets_flag(ETS_STRUCT)
    }

    fn in_build_context(&self) -> bool {
        self.in_ets_context() && self.in_struct_context() && self.in_ets_flag(ETS_BUILD)
    }

    fn in_builder_context(&self) -> bool {
        self.in_ets_context() && self.in_ets_flag(ETS_BUILDER)
    }

    fn in_ets_components_context(&self) -> bool {
        self.in_ets_context() && self.in_ets_flag(ETS_COMPONENTS)
    }

    fn token(&self) -> u16 {
        self.scanner.token
    }

    fn next_token(&mut self) -> u16 {
        self.scanner.scan()
    }

    fn get_node_pos(&self) -> u32 {
        self.scanner.start_pos as u32
    }

    fn in_context(&self, flag: u32) -> bool {
        self.context_flags & flag != 0
    }

    fn set_context(&mut self, flag: u32, on: bool) {
        if on {
            self.context_flags |= flag;
        } else {
            self.context_flags &= !flag;
        }
    }

    fn finish(&mut self, id: NodeId, pos: u32) -> NodeId {
        let end = self.scanner.start_pos as u32;
        let n = self.arena.get_mut(id);
        n.pos = pos;
        n.end = end;
        n.flags |= self.context_flags;
        self.node_count += 1;
        id
    }

    fn alloc(&mut self, kind: u16) -> NodeId {
        let pos = self.get_node_pos();
        self.arena.alloc(kind, pos, pos)
    }

    fn set_node(&mut self, id: NodeId, name: &'static str, child: Option<NodeId>) {
        self.arena.get_mut(id).set_field(name, FieldValue::Node(child));
    }

    fn set_nodes(&mut self, id: NodeId, name: &'static str, children: Vec<NodeId>) {
        self.arena.get_mut(id).set_field(name, FieldValue::Nodes(children));
    }

    fn parse_token_node(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let kind = self.token();
        let id = self.arena.alloc(kind, pos, pos);
        self.next_token();
        self.finish(id, pos)
    }

    fn parse_optional(&mut self, kind: u16) -> bool {
        if self.token() == kind {
            self.next_token();
            true
        } else {
            false
        }
    }

    fn parse_optional_token(&mut self, kind: u16) -> Option<NodeId> {
        if self.token() == kind { Some(self.parse_token_node()) } else { None }
    }

    fn parse_expected(&mut self, kind: u16) -> bool {
        if self.token() == kind {
            self.next_token();
            true
        } else {
            let pos = self.scanner.token_pos as u32;
            self.parse_diagnostics.push((pos, pos));
            false
        }
    }

    fn parse_expected_token(&mut self, kind: u16) -> NodeId {
        if self.token() == kind {
            self.parse_token_node()
        } else {
            let pos = self.get_node_pos();
            let id = self.arena.alloc(kind, pos, pos);
            let p = self.scanner.token_pos as u32;
            self.parse_diagnostics.push((p, p));
            self.finish(id, pos)
        }
    }

    fn can_parse_semicolon(&self) -> bool {
        if self.token() == 26 {
            return true;
        }
        self.token() == 19 || self.token() == 1 || self.scanner.has_preceding_line_break()
    }

    fn parse_semicolon(&mut self) {
        if self.token() == 26 {
            self.next_token();
        } else if !self.can_parse_semicolon() {
            let p = self.scanner.token_pos as u32;
            self.parse_diagnostics.push((p, p));
        }
    }

    fn create_identifier(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let text = self.scanner.token_value.clone();
        let id = self.arena.alloc(79, pos, pos);
        self.arena.get_mut(id).set_field("escapedText", FieldValue::Str(text));
        self.identifier_count += 1;
        self.next_token();
        self.finish(id, pos)
    }

    fn parse_identifier(&mut self) -> NodeId {
        if self.token() == 79 || self.token() > 117 {
            self.create_identifier()
        } else {
            let pos = self.get_node_pos();
            let id = self.arena.alloc(79, pos, pos);
            self.arena.get_mut(id).set_field("escapedText", FieldValue::Str(String::new()));
            let p = self.scanner.token_pos as u32;
            self.parse_diagnostics.push((p, p));
            self.finish(id, pos)
        }
    }

    fn parse_identifier_name(&mut self) -> NodeId {
        if self.token() >= 79 { self.create_identifier() } else { self.parse_identifier() }
    }

    fn look_ahead<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let state = self.scanner.save_state();
        let result = f(self);
        self.scanner.restore_state(state);
        result
    }

    fn try_parse<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let state = self.scanner.save_state();
        let arena_len = self.arena.nodes.len();
        let diag_len = self.parse_diagnostics.len();
        let result = f(self);
        if result.is_none() {
            self.scanner.restore_state(state);
            self.arena.nodes.truncate(arena_len);
            self.parse_diagnostics.truncate(diag_len);
        }
        result
    }

    pub fn diagnostics(&self) -> Vec<ParseDiagnostic> {
        self.parse_diagnostics
            .iter()
            .map(|&(start, end)| ParseDiagnostic {
                start,
                end,
                code: "E_SYNTAX",
                message: "syntax error",
            })
            .collect()
    }

    pub fn parse_source_file(&mut self) -> NodeId {
        self.next_token();
        let statements = self.parse_statement_list();
        let end_of_file_token = self.parse_token_node();
        let end = self.scanner.text.len() as u32;
        let sf = self.arena.alloc(314, 0, end);
        self.set_nodes(sf, "statements", statements);
        self.set_node(sf, "endOfFileToken", Some(end_of_file_token));
        let n = self.arena.get_mut(sf);
        n.flags = self.source_flags;
        n.set_field("fileName", FieldValue::Str(self.file_name.clone()));
        n.set_field("text", FieldValue::Str(substring(&self.scanner.text, 0, self.scanner.text.len())));
        sf
    }

    fn parse_statement_list(&mut self) -> Vec<NodeId> {
        let mut statements = Vec::new();
        while self.token() != 1 && self.token() != 19 {
            let start = self.scanner.start_pos;
            let stmt = self.parse_statement();
            statements.push(stmt);
            if start == self.scanner.start_pos {
                self.next_token();
            }
        }
        statements
    }

    fn parse_delimited_list(&mut self, parse_element: fn(&mut Self) -> NodeId, close: u16) -> Vec<NodeId> {
        let mut elements = Vec::new();
        loop {
            if self.token() == close || self.token() == 1 {
                break;
            }
            let start = self.scanner.start_pos;
            let el = parse_element(self);
            elements.push(el);
            if self.token() == 27 {
                self.next_token();
                continue;
            }
            if start == self.scanner.start_pos {
                self.next_token();
            }
            break;
        }
        elements
    }

    fn parse_statement(&mut self) -> NodeId {
        match self.token() {
            26 => self.parse_empty_statement(),
            18 => self.parse_block(),
            114 => self.parse_variable_statement(),
            120 => self.parse_variable_statement(),
            99 => self.parse_function_declaration(),
            100 => self.parse_if_statement(),
            116 => self.parse_while_statement(),
            98 => self.parse_for_statement(),
            87 => self.parse_break_or_continue_statement(252),
            81 => self.parse_break_or_continue_statement(253),
            106 => self.parse_return_statement(),
            110 => self.parse_throw_statement(),
            88 => self.parse_debugger_statement(),
            91 => self.parse_do_statement(),
            117 => self.parse_with_statement(),
            108 => self.parse_switch_statement(),
            112 | 83 | 97 => self.parse_try_statement(),
            101 if !self.look_ahead(|p| {
                p.next_token();
                p.token() == 20
            }) =>
            {
                self.parse_import_declaration()
            }
            161 if self.look_ahead(|p| {
                p.next_token();
                p.token() == 18
            }) =>
            {
                self.parse_declaration()
            }
            155 if self.look_ahead(|p| {
                p.next_token();
                p.token() == 79
            }) =>
            {
                self.parse_declaration()
            }
            84 | 85 | 119 | 93 | 143 | 144 | 59 | 133 | 137 | 127 | 122 | 123 | 124 | 125 | 147 | 128 | 163 | 86 | 94 => self.parse_declaration(),
            _ => self.parse_expression_or_labeled_statement(),
        }
    }

    fn parse_declaration(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let decorators = self.parse_decorators();
        let modifiers = self.parse_modifiers();
        let saved_ets = self.ets_flags;
        if (self.token() == 99 || self.token() == 94) && self.has_builder_decorator(&decorators) {
            self.set_ets_flag(ETS_COMPONENTS, true);
        }
        let is_ambient = modifiers.iter().any(|&m| self.arena.get(m).kind == 137);
        let result = if is_ambient {
            for &m in &modifiers {
                self.arena.get_mut(m).flags |= AMBIENT;
            }
            let saved = self.context_flags;
            self.context_flags |= AMBIENT;
            let r = self.parse_declaration_worker(pos, decorators, modifiers);
            self.context_flags = saved;
            r
        } else {
            self.parse_declaration_worker(pos, decorators, modifiers)
        };
        self.ets_flags = saved_ets;
        result
    }

    fn parse_type_export_declaration(&mut self, pos: u32, combined: Vec<NodeId>, modifiers: Vec<NodeId>) -> NodeId {
        if !self.look_ahead(|p| {
            p.next_token();
            p.token() == 18 || p.token() == 41
        }) {
            return self.parse_type_alias_declaration(pos, modifiers);
        }
        self.next_token();
        let id = self.parse_export_declaration_after_export(pos);
        self.arena.get_mut(id).set_field("isTypeOnly", FieldValue::Bool(true));
        if !combined.is_empty() {
            self.set_nodes(id, "modifiers", combined);
        }
        id
    }

    fn parse_export_declaration_default(&mut self, pos: u32) -> NodeId {
        let type_only = self.token() == 155 || (self.token() == 79 && self.scanner.get_token_text() == "type");
        if type_only {
            let followed_by_clause = self.look_ahead(|p| {
                p.next_token();
                p.token() == 18 || p.token() == 41
            });
            if followed_by_clause {
                self.next_token();
                let id = self.parse_export_declaration_after_export(pos);
                self.arena.get_mut(id).set_field("isTypeOnly", FieldValue::Bool(true));
                return id;
            }
        }
        self.parse_export_declaration_after_export(pos)
    }

    fn parse_declaration_worker(&mut self, pos: u32, decorators: Vec<NodeId>, modifiers: Vec<NodeId>) -> NodeId {
        let combined = combine_decorators_modifiers(&decorators, &modifiers);
        match self.token() {
            114 | 120 | 86 => self.parse_variable_statement_full(pos, combined),
            99 => self.parse_function_declaration_full(pos, combined),
            84 => self.parse_class_declaration_or_expression(pos, combined, K::CLASS_DECLARATION.0),
            85 => {
                if self.in_context(ETS_CONTEXT) {
                    self.parse_struct_declaration(pos, combined)
                } else {
                    self.parse_expression_or_labeled_statement()
                }
            }
            119 => self.parse_interface_declaration(pos, decorators, modifiers),
            155 => self.parse_type_export_declaration(pos, combined, modifiers),
            93 => self.parse_enum_declaration(pos, modifiers),
            143 | 144 | 161 => self.parse_module_declaration(pos, modifiers),
            94 => {
                self.next_token();
                match self.token() {
                    89 | 63 => self.parse_export_assignment(pos),
                    _ => self.parse_export_declaration_default(pos),
                }
            }
            _ => {
                let id = self.arena.alloc(K::MISSING_DECLARATION.0, pos, pos);
                if !modifiers.is_empty() {
                    self.set_nodes(id, "modifiers", modifiers);
                }
                self.finish(id, pos)
            }
        }
    }

    fn parse_empty_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(243);
        self.next_token();
        self.finish(id, pos)
    }

    fn parse_block(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(242);
        self.parse_expected(18);
        let statements = self.parse_statement_list();
        self.set_nodes(id, "statements", statements);
        self.parse_expected(19);
        self.finish(id, pos)
    }

    fn parse_if_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(246);
        self.next_token();
        self.parse_expected(20);
        let expr = self.parse_expression();
        self.set_node(id, "expression", Some(expr));
        self.parse_expected(21);
        let then_stmt = self.parse_statement();
        self.set_node(id, "thenStatement", Some(then_stmt));
        if self.parse_optional(92) {
            let else_stmt = self.parse_statement();
            self.set_node(id, "elseStatement", Some(else_stmt));
        }
        self.finish(id, pos)
    }

    fn parse_while_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::WHILE_STATEMENT.0);
        self.next_token();
        self.parse_expected(20);
        let expr = self.parse_expression();
        self.set_node(id, "expression", Some(expr));
        self.parse_expected(21);
        let stmt = self.parse_statement();
        self.set_node(id, "statement", Some(stmt));
        self.finish(id, pos)
    }

    fn parse_for_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::FOR_STATEMENT.0);
        self.next_token();
        self.parse_expected(20);
        if self.token() != 26 {
            if self.token() == 114 || self.token() == 120 || self.token() == 86 {
                let init = self.parse_variable_declaration_list(true);
                self.set_node(id, "initializer", Some(init));
            } else {
                let saved = self.context_flags;
                self.context_flags |= DISALLOW_IN;
                let init = self.parse_expression();
                self.context_flags = saved;
                self.set_node(id, "initializer", Some(init));
            }
        }
        if self.token() == 102 || self.token() == 164 {
            let kw = self.parse_token_node();
            let right = self.parse_expression();
            self.parse_expected(21);
            let stmt = self.parse_statement();
            let for_in = self.arena.alloc(if self.arena.get(kw).kind == 102 { K::FOR_IN_STATEMENT.0 } else { K::FOR_OF_STATEMENT.0 }, pos, pos);
            self.set_node(for_in, "initializer", self.arena.get(id).node_field("initializer"));
            self.set_node(for_in, "expression", Some(right));
            self.set_node(for_in, "statement", Some(stmt));
            return self.finish(for_in, pos);
        }
        self.parse_expected(26);
        if self.token() != 26 {
            let cond = self.parse_expression();
            self.set_node(id, "condition", Some(cond));
        }
        self.parse_expected(26);
        if self.token() != 21 {
            let incr = self.parse_expression();
            self.set_node(id, "incrementor", Some(incr));
        }
        self.parse_expected(21);
        let stmt = self.parse_statement();
        self.set_node(id, "statement", Some(stmt));
        self.finish(id, pos)
    }

    fn parse_break_or_continue_statement(&mut self, kind: u16) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(kind);
        self.next_token();
        if self.can_parse_semicolon() {
            self.parse_semicolon();
        } else {
            let label = self.parse_identifier();
            self.set_node(id, "label", Some(label));
            self.parse_semicolon();
        }
        self.finish(id, pos)
    }

    fn parse_return_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(254);
        self.next_token();
        if self.can_parse_semicolon() {
            self.parse_semicolon();
        } else {
            let expr = self.parse_expression();
            self.set_node(id, "expression", Some(expr));
            self.parse_semicolon();
        }
        self.finish(id, pos)
    }

    fn parse_throw_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(258);
        self.next_token();
        let expr = self.parse_expression();
        self.set_node(id, "expression", Some(expr));
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_debugger_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::DEBUGGER_STATEMENT.0);
        self.next_token();
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_do_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::DO_STATEMENT.0);
        self.next_token();
        let statement = self.parse_statement();
        self.set_node(id, "statement", Some(statement));
        self.parse_expected(116);
        self.parse_expected(20);
        let expression = self.parse_expression();
        self.set_node(id, "expression", Some(expression));
        self.parse_expected(21);
        self.parse_optional(26);
        self.finish(id, pos)
    }

    fn parse_with_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::WITH_STATEMENT.0);
        self.next_token();
        self.parse_expected(20);
        let expression = self.parse_expression();
        self.set_node(id, "expression", Some(expression));
        self.parse_expected(21);
        let saved = self.context_flags;
        self.context_flags |= 33554432;
        let statement = self.parse_statement();
        self.context_flags = saved;
        self.set_node(id, "statement", Some(statement));
        self.finish(id, pos)
    }

    fn parse_switch_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::SWITCH_STATEMENT.0);
        self.next_token();
        self.parse_expected(20);
        let expression = self.parse_expression();
        self.set_node(id, "expression", Some(expression));
        self.parse_expected(21);
        let case_block = self.parse_case_block();
        self.set_node(id, "caseBlock", Some(case_block));
        self.finish(id, pos)
    }

    fn parse_case_block(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::CASE_BLOCK.0);
        self.parse_expected(18);
        let mut clauses = Vec::new();
        while self.token() == 82 || self.token() == 89 {
            let clause = self.parse_case_or_default_clause();
            clauses.push(clause);
        }
        self.set_nodes(id, "clauses", clauses);
        self.parse_expected(19);
        self.finish(id, pos)
    }

    fn parse_case_or_default_clause(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 82 {
            let id = self.alloc(K::CASE_CLAUSE.0);
            self.next_token();
            let expression = self.parse_expression();
            self.set_node(id, "expression", Some(expression));
            self.parse_expected(58);
            let statements = self.parse_switch_clause_statements();
            self.set_nodes(id, "statements", statements);
            self.finish(id, pos)
        } else {
            let id = self.alloc(K::DEFAULT_CLAUSE.0);
            self.next_token();
            self.parse_expected(58);
            let statements = self.parse_switch_clause_statements();
            self.set_nodes(id, "statements", statements);
            self.finish(id, pos)
        }
    }

    fn parse_switch_clause_statements(&mut self) -> Vec<NodeId> {
        let mut statements = Vec::new();
        while self.token() != 1 && self.token() != 19 && self.token() != 82 && self.token() != 89 {
            let start = self.scanner.start_pos;
            let stmt = self.parse_statement();
            statements.push(stmt);
            if start == self.scanner.start_pos {
                self.next_token();
            }
        }
        statements
    }

    fn parse_try_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::TRY_STATEMENT.0);
        self.next_token();
        let try_block = self.parse_block();
        self.set_node(id, "tryBlock", Some(try_block));
        let catch_clause = if self.token() == 83 { Some(self.parse_catch_clause()) } else { None };
        self.set_node(id, "catchClause", catch_clause);
        if catch_clause.is_none() || self.token() == 97 {
            self.parse_expected(97);
            let finally_block = self.parse_block();
            self.set_node(id, "finallyBlock", Some(finally_block));
        }
        self.finish(id, pos)
    }

    fn parse_catch_clause(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::CATCH_CLAUSE.0);
        self.next_token();
        if self.parse_optional(20) {
            let variable = self.parse_variable_declaration();
            self.set_node(id, "variableDeclaration", Some(variable));
            self.parse_expected(21);
        }
        let block = self.parse_block();
        self.set_node(id, "block", Some(block));
        self.finish(id, pos)
    }

    fn parse_identifier_or_pattern(&mut self) -> NodeId {
        if self.token() == 22 {
            return self.parse_array_binding_pattern();
        }
        if self.token() == 18 {
            return self.parse_object_binding_pattern();
        }
        self.parse_identifier()
    }

    fn parse_array_binding_pattern(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::ARRAY_BINDING_PATTERN.0);
        self.parse_expected(22);
        let elements = self.parse_delimited_list(Parser::parse_array_binding_element, 23);
        self.set_nodes(id, "elements", elements);
        self.parse_expected(23);
        self.finish(id, pos)
    }

    fn parse_array_binding_element(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 27 {
            let id = self.alloc(K::OMITTED_EXPRESSION.0);
            return self.finish(id, pos);
        }
        let dotdotdot = self.parse_optional_token(25);
        let name = self.parse_identifier_or_pattern();
        let init = self.parse_initializer();
        let id = self.alloc(K::BINDING_ELEMENT.0);
        self.set_node(id, "dotDotDotToken", dotdotdot);
        self.set_node(id, "name", Some(name));
        self.set_node(id, "initializer", init);
        self.finish(id, pos)
    }

    fn parse_object_binding_pattern(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::OBJECT_BINDING_PATTERN.0);
        self.parse_expected(18);
        let elements = self.parse_delimited_list(Parser::parse_object_binding_element, 19);
        self.set_nodes(id, "elements", elements);
        self.parse_expected(19);
        self.finish(id, pos)
    }

    fn parse_object_binding_element(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let dotdotdot = self.parse_optional_token(25);
        let token_is_identifier = self.token() == 79;
        let property_name = self.parse_property_name();
        let id = self.alloc(K::BINDING_ELEMENT.0);
        self.set_node(id, "dotDotDotToken", dotdotdot);
        if token_is_identifier && self.token() != 58 {
            self.set_node(id, "name", Some(property_name));
        } else {
            self.parse_expected(58);
            let name = self.parse_identifier_or_pattern();
            self.set_node(id, "propertyName", Some(property_name));
            self.set_node(id, "name", Some(name));
        }
        let init = self.parse_initializer();
        self.set_node(id, "initializer", init);
        self.finish(id, pos)
    }

    fn parse_expression_or_labeled_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let expr = self.parse_expression();
        if self.arena.get(expr).kind == 79 && self.parse_optional(58) {
            let id = self.alloc(257);
            self.set_node(id, "label", Some(expr));
            let stmt = self.parse_statement();
            self.set_node(id, "statement", Some(stmt));
            return self.finish(id, pos);
        }
        let id = self.alloc(245);
        self.set_node(id, "expression", Some(expr));
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_variable_statement(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_variable_statement_full(pos, Vec::new())
    }

    fn parse_variable_statement_full(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        let id = self.arena.alloc(K::VARIABLE_STATEMENT.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        let decl_list = self.parse_variable_declaration_list(false);
        self.set_node(id, "declarationList", Some(decl_list));
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_variable_declaration_list(&mut self, in_for: bool) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(262);
        let flags = match self.token() {
            120 => 1,
            86 => 2,
            _ => 0,
        };
        self.next_token();
        let saved_disallow_in = self.context_flags;
        if in_for {
            self.context_flags |= DISALLOW_IN;
        } else {
            self.context_flags &= !DISALLOW_IN;
        }
        let mut declarations = Vec::new();
        loop {
            let decl = self.parse_variable_declaration();
            declarations.push(decl);
            if self.token() == 27 {
                self.next_token();
            } else {
                break;
            }
        }
        self.context_flags = saved_disallow_in;
        self.set_nodes(id, "declarations", declarations);
        let n = self.arena.get_mut(id);
        n.flags |= flags;
        self.finish(id, pos)
    }

    fn parse_variable_declaration(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(261);
        let name = self.parse_identifier_or_pattern();
        self.set_node(id, "name", Some(name));
        if self.token() == 53 {
            let tok = self.parse_token_node();
            self.set_node(id, "exclamationToken", Some(tok));
        }
        if self.parse_optional(58) {
            let ty = self.parse_type();
            self.set_node(id, "type", Some(ty));
        }
        if self.parse_optional(63) {
            let init = self.parse_assignment_expression_or_higher();
            self.set_node(id, "initializer", Some(init));
        }
        self.finish(id, pos)
    }

    fn parse_function_declaration(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_function_declaration_full(pos, Vec::new())
    }

    fn parse_function_declaration_full(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        let id = self.arena.alloc(K::FUNCTION_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers.clone());
        }
        self.next_token();
        let asterisk = self.parse_optional_token(41);
        let is_async = modifiers.iter().any(|&m| self.arena.get(m).kind == 133);
        let flags = (if asterisk.is_some() { 1 } else { 0 }) | (if is_async { 2 } else { 0 });
        let name = if self.token() == 79 || self.token() > 117 { Some(self.parse_identifier()) } else { None };
        let is_builder = self.has_builder_decorator(&modifiers);
        let is_styles = self.has_styles_decorator(&modifiers);
        let extend_type = self.get_extend_type(&modifiers);
        let saved_extend_instance = self.extend_instance.clone();
        self.extend_instance = extend_type.as_ref().map(|t| format!("{}Instance", t.strip_suffix("Attribute").unwrap_or(t)));
        let saved_ets = self.ets_flags;
        self.set_ets_flag(ETS_BUILDER, is_builder);
        self.set_ets_flag(ETS_STYLES, is_styles);
        self.set_ets_flag(ETS_EXTEND, extend_type.is_some());
        let ui_cb = self.in_builder_context();
        self.set_ets_flag(UI_CALLBACK, ui_cb);
        let type_params = if is_styles && !self.styles_type.is_empty() {
            let tp_pos = self.scanner.start_pos as u32;
            let st = self.styles_type.clone();
            vec![self.virtual_type_parameter(tp_pos, &st)]
        } else {
            self.parse_type_parameters()
        };
        let params = self.parse_parameters_full(flags);
        let type_start_pos = self.scanner.start_pos as u32;
        let mut ty = self.parse_return_type();
        if ty.is_none() {
            if is_styles && !self.styles_type.is_empty() {
                let st = self.styles_type.clone();
                ty = Some(self.parse_ets_type(type_start_pos, &st));
            } else if let Some(et) = &extend_type {
                let et = et.clone();
                ty = Some(self.parse_ets_type(type_start_pos, &et));
            }
        }
        let body = self.parse_function_block_or_semicolon(flags);
        self.ets_flags = saved_ets;
        self.extend_instance = saved_extend_instance;
        self.set_node(id, "asteriskToken", asterisk);
        self.set_node(id, "name", name);
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", ty);
        self.set_node(id, "body", body);
        self.finish(id, pos)
    }

    fn parse_parameter(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let decorators = self.parse_decorators();
        let modifiers = combine_decorators_modifiers(&decorators, &self.parse_modifiers());
        let dotdotdot = self.parse_optional_token(25);
        let name = if self.token() == 22 {
            self.parse_array_binding_pattern()
        } else if self.token() == 18 {
            self.parse_object_binding_pattern()
        } else if self.token() == 109 {
            self.create_identifier()
        } else {
            self.parse_identifier()
        };
        let question = self.parse_optional_token(57);
        let ty = self.parse_type_annotation();
        let init = self.parse_initializer();
        let id = self.arena.alloc(K::PARAMETER.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "dotDotDotToken", dotdotdot);
        self.set_node(id, "name", Some(name));
        self.set_node(id, "questionToken", question);
        self.set_node(id, "type", ty);
        self.set_node(id, "initializer", init);
        self.finish(id, pos)
    }

    fn parse_import_declaration(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(275);
        self.parse_expected(101);
        let after_import_pos = self.scanner.start_pos as u32;
        let mut identifier: Option<NodeId> = None;
        if self.token() == 79 || self.token() > 117 {
            identifier = Some(self.parse_identifier());
        }
        let mut is_type_only = false;
        let mut is_lazy = false;
        let id_text = identifier.and_then(|i| self.arena.get(i).str_field("escapedText").map(|s| s.to_string()));
        if self.token() != 160 && id_text.as_deref() == Some("type") && (self.token() == 79 || self.token() > 117 || self.token() == 41 || self.token() == 18) {
            is_type_only = true;
            identifier = if self.token() == 79 || self.token() > 117 { Some(self.parse_identifier()) } else { None };
        } else if id_text.as_deref() == Some("lazy") && self.is_set_lazy() {
            is_lazy = true;
            identifier = if self.token() == 79 || self.token() > 117 { Some(self.parse_identifier()) } else { None };
        }
        if let Some(identifier) = identifier {
            if self.token() == 63 {
                return self.parse_import_equals_declaration(pos, identifier, is_type_only);
            }
        }
        if identifier.is_some() || self.token() == 41 || self.token() == 18 {
            let clause = self.parse_import_clause(identifier, after_import_pos, is_type_only, is_lazy);
            self.set_node(id, "importClause", Some(clause));
            self.parse_expected(160);
        }
        let module = self.parse_string_literal();
        self.set_node(id, "moduleSpecifier", Some(module));
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_import_equals_declaration(&mut self, pos: u32, name: NodeId, is_type_only: bool) -> NodeId {
        self.parse_expected(63);
        let module_ref = self.parse_external_module_reference();
        let id = self.arena.alloc(K::IMPORT_EQUALS_DECLARATION.0, pos, pos);
        self.set_node(id, "name", Some(name));
        self.set_node(id, "moduleReference", Some(module_ref));
        self.arena.get_mut(id).set_field("isTypeOnly", FieldValue::Bool(is_type_only));
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_external_module_reference(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let _require = self.parse_identifier();
        self.parse_expected(20);
        let expr = self.parse_string_literal();
        self.parse_expected(21);
        let id = self.arena.alloc(K::EXTERNAL_MODULE_REFERENCE.0, pos, pos);
        self.set_node(id, "expression", Some(expr));
        self.finish(id, pos)
    }

    fn is_set_lazy(&mut self) -> bool {
        if self.token() == 18 {
            return true;
        }
        if self.token() == 79 {
            if self.look_ahead(|p| p.next_token() == 160) {
                return true;
            }
            return self.look_ahead(|p| p.next_token() == 27 && p.next_token() == 18);
        }
        false
    }

    fn parse_import_clause(&mut self, identifier: Option<NodeId>, pos: u32, is_type_only: bool, is_lazy: bool) -> NodeId {
        let id = self.arena.alloc(276, pos, pos);
        let mut named_bindings: Option<NodeId> = None;
        if identifier.is_none() || self.parse_optional(27) {
            named_bindings = Some(self.parse_named_imports());
        }
        self.set_node(id, "name", identifier);
        self.set_node(id, "namedBindings", named_bindings);
        self.arena.get_mut(id).set_field("isTypeOnly", FieldValue::Bool(is_type_only));
        self.arena.get_mut(id).set_field("isLazy", FieldValue::Bool(is_lazy));
        self.finish(id, pos)
    }

    fn parse_named_imports(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 41 {
            let id = self.alloc(K::NAMESPACE_IMPORT.0);
            self.next_token();
            self.parse_expected(129);
            let name = self.parse_identifier();
            self.set_node(id, "name", Some(name));
            return self.finish(id, pos);
        }
        let id = self.alloc(K::NAMED_IMPORTS.0);
        self.parse_expected(18);
        let elements = self.parse_delimited_list(Parser::parse_import_specifier, 19);
        self.set_nodes(id, "elements", elements);
        self.parse_expected(19);
        self.finish(id, pos)
    }

    fn parse_import_specifier(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let (name, property_name, is_type_only) = self.parse_import_specifier_name();
        let id = self.alloc(K::IMPORT_SPECIFIER.0);
        self.set_node(id, "propertyName", property_name);
        self.set_node(id, "name", Some(name));
        self.arena.get_mut(id).set_field("isTypeOnly", FieldValue::Bool(is_type_only));
        self.finish(id, pos)
    }

    fn parse_import_specifier_name(&mut self) -> (NodeId, Option<NodeId>, bool) {
        let mut name = self.parse_identifier_name();
        let mut property_name: Option<NodeId> = None;
        let mut is_type_only = false;
        if self.arena.get(name).str_field("escapedText") != Some("type") {
            if self.token() == 129 {
                property_name = Some(name);
                self.parse_expected(129);
                name = self.parse_identifier_name();
            }
            return (name, property_name, is_type_only);
        }
        let mut can_parse_as = true;
        if self.token() == 129 {
            let first_as = self.parse_identifier_name();
            if self.token() == 129 {
                return self.finish_import_specifier_second_as(name, first_as, is_type_only);
            }
            if self.token() >= 79 {
                property_name = Some(name);
                name = self.parse_identifier_name();
                can_parse_as = false;
            } else {
                is_type_only = true;
                name = first_as;
            }
        } else if self.token() >= 79 {
            is_type_only = true;
            name = self.parse_identifier_name();
        }
        if can_parse_as && self.token() == 129 {
            property_name = Some(name);
            self.parse_expected(129);
            name = self.parse_identifier_name();
        }
        (name, property_name, is_type_only)
    }

    fn finish_import_specifier_second_as(&mut self, mut name: NodeId, first_as: NodeId, mut is_type_only: bool) -> (NodeId, Option<NodeId>, bool) {
        let second_as = self.parse_identifier_name();
        if self.token() >= 79 {
            is_type_only = true;
            name = self.parse_identifier_name();
            (name, Some(first_as), is_type_only)
        } else {
            (second_as, Some(name), is_type_only)
        }
    }

    fn parse_export_assignment(&mut self, pos: u32) -> NodeId {
        let is_eq = self.parse_optional(63);
        if !is_eq {
            self.parse_expected(89);
        }
        let id = self.arena.alloc(K::EXPORT_ASSIGNMENT.0, pos, pos);
        if is_eq {
            self.arena.get_mut(id).set_field("isExportEquals", FieldValue::Bool(true));
        }
        let saved = self.context_flags;
        self.context_flags |= AWAIT;
        let expr = self.parse_assignment_expression_or_higher();
        self.context_flags = saved;
        self.set_node(id, "expression", Some(expr));
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_export_declaration_after_export(&mut self, pos: u32) -> NodeId {
        let id = self.arena.alloc(K::EXPORT_DECLARATION.0, pos, pos);
        let saved = self.context_flags;
        self.context_flags |= AWAIT;
        if self.token() == 41 {
            self.next_token();
            if self.parse_optional(129) {
                let ns_pos = self.get_node_pos();
                let ns = self.arena.alloc(K::NAMESPACE_EXPORT.0, ns_pos, ns_pos);
                let name = self.parse_identifier_name();
                self.set_node(ns, "name", Some(name));
                self.finish(ns, ns_pos);
                self.set_node(id, "exportClause", Some(ns));
            }
            self.parse_expected(160);
            let module = self.parse_string_literal();
            self.set_node(id, "moduleSpecifier", Some(module));
        } else {
            let clause = self.parse_named_exports();
            self.set_node(id, "exportClause", Some(clause));
            if self.token() == 160 || (self.token() == 10 && !self.scanner.has_preceding_line_break()) {
                self.parse_expected(160);
                let module = self.parse_string_literal();
                self.set_node(id, "moduleSpecifier", Some(module));
            }
        }
        self.context_flags = saved;
        self.parse_semicolon();
        self.finish(id, pos)
    }

    fn parse_named_exports(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(282);
        if self.token() == 41 {
            self.next_token();
            if self.parse_optional(129) {
                let name = self.parse_identifier_name();
                self.set_node(id, "name", Some(name));
            }
            return self.finish(id, pos);
        }
        self.parse_expected(18);
        let elements = self.parse_delimited_list(Parser::parse_export_specifier, 19);
        self.set_nodes(id, "elements", elements);
        self.parse_expected(19);
        self.finish(id, pos)
    }

    fn parse_export_specifier(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::EXPORT_SPECIFIER.0);
        let is_type_only = (self.token() == 155 || (self.token() == 79 && self.scanner.get_token_text() == "type"))
            && self.look_ahead(|p| {
                p.next_token();
                p.token() == 79 || p.token() == 10 || p.token() == 8 || p.token() == 80 || p.token() == 79
            });
        if is_type_only {
            self.next_token();
            self.arena.get_mut(id).set_field("isTypeOnly", FieldValue::Bool(true));
        }
        let name = self.parse_identifier_name();
        if self.parse_optional(129) {
            let local = self.parse_identifier_name();
            self.set_node(id, "propertyName", Some(name));
            self.set_node(id, "name", Some(local));
        } else {
            self.set_node(id, "name", Some(name));
        }
        self.finish(id, pos)
    }

    fn parse_string_literal(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let value = self.scanner.token_value.clone();
        let id = self.arena.alloc(10, pos, pos);
        self.arena.get_mut(id).set_field("text", FieldValue::Str(value));
        self.next_token();
        self.finish(id, pos)
    }

    fn parse_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let mut expr = self.parse_assignment_expression_or_higher();
        while let Some(op) = self.parse_optional_token(27) {
            let right = self.parse_assignment_expression_or_higher();
            expr = self.make_binary_expression(expr, op, right, pos);
        }
        expr
    }

    fn make_binary_expression(&mut self, left: NodeId, op: NodeId, right: NodeId, pos: u32) -> NodeId {
        let id = self.arena.alloc(227, pos, pos);
        self.set_node(id, "left", Some(left));
        self.set_node(id, "operatorToken", Some(op));
        self.set_node(id, "right", Some(right));
        self.finish(id, pos)
    }

    fn parse_assignment_expression_or_higher(&mut self) -> NodeId {
        if let Some(arrow) = self.try_parse_parenthesized_arrow() {
            return arrow;
        }
        if self.is_yield_expression() {
            return self.parse_yield_expression();
        }
        let pos = self.get_node_pos();
        let expr = self.parse_binary_expression_or_higher(0);
        if self.arena.get(expr).kind == 79 && self.token() == 38 {
            return self.parse_simple_arrow_function(pos, expr);
        }
        if (self.in_build_context() || self.in_builder_context()) && self.in_ets_flag(UI_CALLBACK) && self.arena.get(expr).kind == K::CALL_EXPRESSION.0 && self.token() == 18 {
            let name = self.arena.get(expr).node_field("expression");
            let arguments = self.arena.get(expr).nodes_field("arguments");
            let body = self.parse_function_block(0);
            let id = self.arena.alloc(K::ETS_COMPONENT_EXPRESSION.0, pos, pos);
            self.set_node(id, "expression", name);
            self.set_nodes(id, "arguments", arguments);
            self.set_node(id, "body", Some(body));
            let (bpos, bend) = {
                let b = self.arena.get(body);
                (b.pos, b.end)
            };
            let arrow = self.arena.alloc(219, bpos, bend);
            self.set_node(arrow, "body", Some(body));
            self.set_node(id, "builder", Some(arrow));
            return self.finish(id, pos);
        }
        self.scanner.re_scan_greater_token();
        if is_assignment_operator(self.token()) && is_left_hand_side(self.arena.get(expr).kind) {
            let op = self.parse_token_node();
            let right = self.parse_assignment_expression_or_higher();
            return self.make_binary_expression(expr, op, right, pos);
        }
        self.parse_conditional_expression_rest(expr, pos)
    }

    fn try_parse_parenthesized_arrow(&mut self) -> Option<NodeId> {
        if self.token() != 20 && self.token() != 133 && self.token() != 29 {
            return None;
        }
        self.try_parse(|p| p.parse_parenthesized_arrow_worker())
    }

    fn parse_parenthesized_arrow_worker(&mut self) -> Option<NodeId> {
        let pos = self.get_node_pos();
        let async_mod = if self.token() == 133 {
            let am_pos = self.get_node_pos();
            self.next_token();
            if self.scanner.has_preceding_line_break() || self.token() != 20 {
                return None;
            }
            let am = self.arena.alloc(133, am_pos, am_pos);
            self.finish(am, am_pos);
            Some(am)
        } else {
            None
        };
        let type_params = self.parse_type_parameters();
        self.parse_expected(20);
        if self.token() == 20 {
            return None;
        }
        let params = self.parse_delimited_list(Parser::parse_parameter, 21);
        if !self.parse_expected(21) {
            return None;
        }
        let ty = self.parse_return_type();
        if self.token() != 38 {
            return None;
        }
        let egt = self.parse_token_node();
        let body = self.parse_arrow_function_body(async_mod.is_some());
        let id = self.arena.alloc(K::ARROW_FUNCTION.0, pos, pos);
        if let Some(am) = async_mod {
            self.set_nodes(id, "modifiers", vec![am]);
        }
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", ty);
        self.set_node(id, "equalsGreaterThanToken", Some(egt));
        self.set_node(id, "body", Some(body));
        Some(self.finish(id, pos))
    }

    fn parse_arrow_function_body(&mut self, is_async: bool) -> NodeId {
        if self.token() == 18 {
            self.parse_function_block(if is_async { 2 } else { 0 })
        } else {
            self.parse_assignment_expression_or_higher()
        }
    }

    fn next_token_is_identifier_or_keyword_or_literal_on_same_line(&mut self) -> bool {
        let t = self.next_token();
        (t >= 79 || t == 8 || t == 9 || t == 10) && !self.scanner.has_preceding_line_break()
    }

    fn is_yield_expression(&mut self) -> bool {
        if self.token() == 126 {
            if self.in_context(YIELD) {
                return true;
            }
            return self.look_ahead(|p| p.next_token_is_identifier_or_keyword_or_literal_on_same_line());
        }
        false
    }

    fn parse_yield_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.next_token();
        let id = self.arena.alloc(K::YIELD_EXPRESSION.0, pos, pos);
        if !self.scanner.has_preceding_line_break() && (self.token() == 41 || is_start_of_expression(self.token())) {
            let asterisk = self.parse_optional_token(41);
            self.set_node(id, "asteriskToken", asterisk);
            let expr = self.parse_assignment_expression_or_higher();
            self.set_node(id, "expression", Some(expr));
        }
        self.finish(id, pos)
    }

    fn is_await_expression(&mut self) -> bool {
        if self.token() == 134 {
            if self.in_context(AWAIT) {
                return true;
            }
            return self.look_ahead(|p| p.next_token_is_identifier_or_keyword_or_literal_on_same_line());
        }
        false
    }

    fn parse_simple_arrow_function(&mut self, pos: u32, identifier: NodeId) -> NodeId {
        let param = self.arena.alloc(168, self.arena.get(identifier).pos, self.arena.get(identifier).pos);
        self.set_node(param, "name", Some(identifier));
        let param_end = self.arena.get(identifier).end;
        let param_pos = self.arena.get(identifier).pos;
        self.arena.get_mut(param).pos = param_pos;
        self.arena.get_mut(param).end = param_end;
        let equals_greater_than = self.parse_expected_token(38);
        let body = self.parse_arrow_function_body(false);
        let id = self.arena.alloc(K::ARROW_FUNCTION.0, pos, pos);
        self.set_nodes(id, "parameters", vec![param]);
        self.set_node(id, "equalsGreaterThanToken", Some(equals_greater_than));
        self.set_node(id, "body", Some(body));
        self.finish(id, pos)
    }

    fn parse_conditional_expression_rest(&mut self, left: NodeId, pos: u32) -> NodeId {
        let question = match self.parse_optional_token(57) {
            Some(q) => q,
            None => return left,
        };
        let saved = self.context_flags;
        self.context_flags &= !(DISALLOW_IN | DECORATOR);
        let when_true = self.parse_assignment_expression_or_higher();
        self.context_flags = saved;
        let colon = self.parse_expected_token(58);
        let when_false = self.parse_assignment_expression_or_higher();
        let id = self.arena.alloc(228, pos, pos);
        self.set_node(id, "condition", Some(left));
        self.set_node(id, "questionToken", Some(question));
        self.set_node(id, "whenTrue", Some(when_true));
        self.set_node(id, "colonToken", Some(colon));
        self.set_node(id, "whenFalse", Some(when_false));
        self.finish(id, pos)
    }

    fn parse_binary_expression_or_higher(&mut self, precedence: u8) -> NodeId {
        let pos = self.get_node_pos();
        let left = self.parse_unary_expression_or_higher();
        self.parse_binary_expression_rest(precedence, left, pos)
    }

    fn parse_binary_expression_rest(&mut self, precedence: u8, mut left: NodeId, pos: u32) -> NodeId {
        loop {
            self.scanner.re_scan_greater_token();
            let new_precedence = binary_precedence(self.token());
            let consume = if self.token() == 42 { new_precedence >= precedence } else { new_precedence > precedence };
            if !consume {
                break;
            }
            if self.token() == 102 && self.in_context(DISALLOW_IN) {
                break;
            }
            let is_type_operator = self.token() == 129 || self.token() == 151;
            if is_type_operator && self.scanner.has_preceding_line_break() {
                break;
            }
            if is_type_operator {
                left = self.parse_binary_type_operator(left);
                continue;
            }
            let op = self.parse_token_node();
            let right = self.parse_binary_expression_or_higher(new_precedence);
            left = self.make_binary_expression(left, op, right, pos);
        }
        left
    }

    fn parse_binary_type_operator(&mut self, left: NodeId) -> NodeId {
        let keyword = self.token();
        self.next_token();
        let ty = self.parse_type();
        let kind = if keyword == 151 { 239 } else { 235 };
        let id = self.arena.alloc(kind, self.arena.get(left).pos, self.arena.get(left).pos);
        self.set_node(id, "expression", Some(left));
        self.set_node(id, "type", Some(ty));
        self.finish(id, self.arena.get(left).pos)
    }

    fn parse_unary_expression_or_higher(&mut self) -> NodeId {
        if is_update_expression(self.token(), self.language_variant) {
            let pos = self.get_node_pos();
            let update = self.parse_update_expression();
            if self.token() == 42 {
                return self.parse_binary_expression_rest(binary_precedence(42), update, pos);
            }
            return update;
        }
        self.parse_simple_unary_expression()
    }

    fn parse_simple_unary_expression(&mut self) -> NodeId {
        // TypeScript type assertion `<Foo>bar` (only outside ETS/JSX contexts).
        if self.token() == 29 && !self.in_ets_context() {
            if let Some(node) = self.try_parse(Parser::try_parse_type_assertion) {
                return node;
            }
        }
        match self.token() {
            39 | 40 | 54 | 53 => {
                let pos = self.get_node_pos();
                let op = self.token();
                self.next_token();
                let operand = self.parse_simple_unary_expression();
                let id = self.arena.alloc(225, pos, pos);
                let opn = self.arena.alloc(op, pos, pos);
                self.arena.get_mut(id).set_field("operator", FieldValue::Int(op as i64));
                self.set_node(id, "operand", Some(operand));
                let _ = opn;
                self.finish(id, pos)
            }
            90 => self.parse_prefix_keyword_expression(221),
            113 => self.parse_prefix_keyword_expression(222),
            115 => self.parse_prefix_keyword_expression(223),
            134 => {
                if self.is_await_expression() {
                    self.parse_prefix_keyword_expression(224)
                } else {
                    self.parse_update_expression()
                }
            }
            _ => self.parse_update_expression(),
        }
    }

    fn try_parse_type_assertion(&mut self) -> Option<NodeId> {
        if self.scanner.re_scan_less_than_token() != 29 {
            return None;
        }
        let pos = self.get_node_pos();
        self.next_token();
        let ty = self.parse_type();
        if self.scanner.re_scan_greater_token() != 31 {
            return None;
        }
        self.next_token();
        let expression = self.parse_simple_unary_expression();
        let id = self.arena.alloc(216, pos, pos);
        self.set_node(id, "type", Some(ty));
        self.set_node(id, "expression", Some(expression));
        Some(self.finish(id, pos))
    }

    fn parse_prefix_keyword_expression(&mut self, kind: u16) -> NodeId {
        let pos = self.get_node_pos();
        self.next_token();
        let operand = self.parse_simple_unary_expression();
        let id = self.arena.alloc(kind, pos, pos);
        self.set_node(id, "expression", Some(operand));
        self.finish(id, pos)
    }

    fn parse_update_expression(&mut self) -> NodeId {
        if self.token() == 45 || self.token() == 46 {
            let pos = self.get_node_pos();
            let op = self.token();
            self.next_token();
            let operand = self.parse_left_hand_side_expression_or_higher();
            let id = self.arena.alloc(225, pos, pos);
            self.arena.get_mut(id).set_field("operator", FieldValue::Int(op as i64));
            self.set_node(id, "operand", Some(operand));
            return self.finish(id, pos);
        }
        let expression = self.parse_left_hand_side_expression_or_higher();
        if (self.token() == 45 || self.token() == 46) && !self.scanner.has_preceding_line_break() {
            let op = self.token();
            self.next_token();
            let id = self.arena.alloc(226, self.arena.get(expression).pos, self.arena.get(expression).pos);
            self.set_node(id, "operand", Some(expression));
            self.arena.get_mut(id).set_field("operator", FieldValue::Int(op as i64));
            return self.finish(id, self.arena.get(expression).pos);
        }
        expression
    }

    fn parse_left_hand_side_expression_or_higher(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let expression = if self.token() == 107 { self.parse_token_node() } else { self.parse_member_expression_or_higher() };
        self.parse_call_expression_rest(pos, expression)
    }

    fn parse_member_expression_or_higher(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let expression = match self.leading_dot_base() {
            Some(base) if self.token() == 24 => self.virtual_identifier(pos, &base),
            _ => self.parse_primary_expression(),
        };
        self.parse_member_expression_rest(pos, expression, true)
    }

    fn leading_dot_base(&self) -> Option<String> {
        if let Some(root) = &self.state_styles_root {
            return Some(format!("{}Instance", root));
        }
        if self.in_ets_flag(ETS_STYLES) {
            return Some("CommonInstance".to_string());
        }
        if self.in_ets_flag(ETS_EXTEND) {
            if let Some(inst) = &self.extend_instance {
                return Some(inst.clone());
            }
        }
        None
    }

    fn virtual_identifier(&mut self, pos: u32, text: &str) -> NodeId {
        let ident = self.arena.alloc(79, pos, pos);
        self.arena.get_mut(ident).set_field("escapedText", FieldValue::Str(text.to_string()));
        self.finish_virtual(ident, pos, pos)
    }

    fn parse_member_expression_rest(&mut self, pos: u32, mut expression: NodeId, allow_optional_chain: bool) -> NodeId {
        loop {
            let mut question_dot: Option<NodeId> = None;
            let is_property_access;
            if allow_optional_chain && self.token() == 28 {
                question_dot = Some(self.parse_expected_token(28));
                is_property_access = self.token() >= 79;
            } else {
                is_property_access = self.parse_optional(24);
            }
            if is_property_access {
                let name = self.parse_right_side_of_dot();
                expression = self.finish_property_access_expression(pos, expression, name, question_dot);
                continue;
            }
            if (question_dot.is_some() || !self.in_context(DECORATOR)) && self.parse_optional(22) {
                let argument = self.parse_expression();
                self.parse_expected(23);
                expression = self.finish_element_access_expression(pos, expression, argument, question_dot);
                continue;
            }
            if self.token() == 14 || self.token() == 15 {
                let template = self.parse_template_expression(false);
                let id = self.arena.alloc(K::TAGGED_TEMPLATE_EXPRESSION.0, pos, pos);
                self.set_node(id, "tag", Some(expression));
                self.set_node(id, "template", Some(template));
                expression = self.finish(id, pos);
                continue;
            }
            if question_dot.is_some() {
                return expression;
            }
            if self.token() == 53 && !self.scanner.has_preceding_line_break() {
                self.next_token();
                let id = self.arena.alloc(236, pos, pos);
                self.set_node(id, "expression", Some(expression));
                expression = self.finish(id, pos);
                continue;
            }
            if self.token() == 29
                && let Some(type_args) = self.try_parse(Parser::try_parse_type_arguments_in_expression)
            {
                let id = self.arena.alloc(K::EXPRESSION_WITH_TYPE_ARGUMENTS.0, pos, pos);
                self.set_node(id, "expression", Some(expression));
                self.set_nodes(id, "typeArguments", type_args);
                expression = self.finish(id, pos);
                continue;
            }
            return expression;
        }
    }

    fn finish_property_access_expression(&mut self, pos: u32, expression: NodeId, name: NodeId, question_dot: Option<NodeId>) -> NodeId {
        let is_optional = question_dot.is_some() || (self.arena.get(expression).flags & 32 != 0);
        let id = self.arena.alloc(K::PROPERTY_ACCESS_EXPRESSION.0, pos, pos);
        self.set_node(id, "expression", Some(expression));
        if let Some(q) = question_dot {
            self.set_node(id, "questionDotToken", Some(q));
        }
        self.set_node(id, "name", Some(name));
        if is_optional {
            self.arena.get_mut(id).flags |= 32;
        }
        self.finish(id, pos)
    }

    fn finish_element_access_expression(&mut self, pos: u32, expression: NodeId, argument: NodeId, question_dot: Option<NodeId>) -> NodeId {
        let is_optional = question_dot.is_some() || (self.arena.get(expression).flags & 32 != 0);
        let id = self.arena.alloc(K::ELEMENT_ACCESS_EXPRESSION.0, pos, pos);
        self.set_node(id, "expression", Some(expression));
        if let Some(q) = question_dot {
            self.set_node(id, "questionDotToken", Some(q));
        }
        self.set_node(id, "argumentExpression", Some(argument));
        if is_optional {
            self.arena.get_mut(id).flags |= 32;
        }
        self.finish(id, pos)
    }

    fn try_parse_type_arguments_in_expression(&mut self) -> Option<Vec<NodeId>> {
        if self.scanner.re_scan_less_than_token() != 29 {
            return None;
        }
        self.next_token();
        let type_args = self.parse_delimited_list(Parser::parse_type, 31);
        if self.scanner.re_scan_greater_token() != 31 {
            return None;
        }
        self.next_token();
        if self.can_follow_type_arguments_in_expression() { Some(type_args) } else { None }
    }

    fn can_follow_type_arguments_in_expression(&self) -> bool {
        match self.token() {
            20 | 14 | 15 => true,
            29 | 31 | 39 | 40 => false,
            _ => self.scanner.has_preceding_line_break() || binary_precedence(self.token()) > 0 || !is_start_of_expression(self.token()),
        }
    }

    fn parse_right_side_of_dot(&mut self) -> NodeId {
        if self.token() == 80 {
            let pos = self.get_node_pos();
            let text = self.scanner.token_value.clone();
            let id = self.arena.alloc(80, pos, pos);
            self.arena.get_mut(id).set_field("escapedText", FieldValue::Str(text));
            self.next_token();
            return self.finish(id, pos);
        }
        self.parse_identifier_name()
    }

    fn parse_call_expression_rest(&mut self, pos: u32, mut expression: NodeId) -> NodeId {
        loop {
            expression = self.parse_member_expression_rest(pos, expression, true);
            let question_dot = self.parse_optional_token(28);
            if question_dot.is_some() || self.token() == 20 {
                let type_args = self.parse_call_type_arguments(pos, &mut expression, question_dot);
                let (is_state_styles_call, type_args) = self.parse_call_state_styles_type_args(pos, expression, type_args);
                let arguments = self.parse_argument_list();
                expression = self.finish_call_expression(pos, expression, question_dot, type_args, arguments, is_state_styles_call);
                continue;
            }
            if let Some(q) = question_dot {
                let name_pos = self.get_node_pos();
                let name = self.arena.alloc(79, name_pos, name_pos);
                self.arena.get_mut(name).set_field("escapedText", FieldValue::Str(String::new()));
                let id = self.arena.alloc(K::PROPERTY_ACCESS_EXPRESSION.0, pos, pos);
                self.set_node(id, "expression", Some(expression));
                self.set_node(id, "questionDotToken", Some(q));
                self.set_node(id, "name", Some(name));
                expression = self.finish(id, pos);
            }
            break;
        }
        expression
    }

    fn parse_call_type_arguments(&mut self, pos: u32, expression: &mut NodeId, question_dot: Option<NodeId>) -> Option<Vec<NodeId>> {
        if question_dot.is_none() && self.arena.get(*expression).kind == K::EXPRESSION_WITH_TYPE_ARGUMENTS.0 {
            let type_args = self.arena.get(*expression).nodes_field("typeArguments");
            *expression = self.arena.get(*expression).node_field("expression").unwrap();
            return Some(type_args);
        }
        if !self.is_valid_virtual_type_args_context() || self.arena.get(*expression).kind != K::PROPERTY_ACCESS_EXPRESSION.0 {
            return None;
        }
        let (root, typ) = self.get_root_component(*expression)?;
        if typ != "etsComponentType" {
            return None;
        }
        let root_name = self
            .arena
            .get(root)
            .node_field("expression")
            .and_then(|e| self.arena.get(e).str_field("escapedText").map(|s| s.to_string()))
            .unwrap_or_default();
        Some(self.parse_ets_type_arguments(pos, &format!("{}Attribute", root_name)))
    }

    fn parse_call_state_styles_type_args(&mut self, pos: u32, expression: NodeId, mut type_args: Option<Vec<NodeId>>) -> (bool, Option<Vec<NodeId>>) {
        if self.arena.get(expression).kind != K::PROPERTY_ACCESS_EXPRESSION.0 {
            return (false, type_args);
        }
        let pa_name = self
            .arena
            .get(expression)
            .node_field("name")
            .and_then(|nm| self.arena.get(nm).str_field("escapedText").map(|s| s.to_string()))
            .unwrap_or_default();
        let state_root = self.state_styles_root.clone();
        if state_root.is_none() && self.is_valid_virtual_type_args_context() && pa_name == "stateStyles" {
            let root_name = self.state_styles_root_name(expression);
            self.state_styles_root = Some(root_name.clone());
            if type_args.is_none() {
                type_args = Some(self.parse_ets_type_arguments(pos, &format!("{}Attribute", root_name)));
            }
            return (true, type_args);
        }
        if let Some(root) = state_root {
            if type_args.is_none() {
                type_args = Some(self.parse_ets_type_arguments(pos, &format!("{}Attribute", root)));
            }
        }
        (false, type_args)
    }

    fn state_styles_root_name(&self, expression: NodeId) -> String {
        match self.get_root_component(expression) {
            Some((_, "otherType")) => "Common".to_string(),
            Some((root, _)) => self
                .arena
                .get(root)
                .node_field("expression")
                .and_then(|e| self.arena.get(e).str_field("escapedText").map(|s| s.to_string()))
                .unwrap_or_else(|| "Common".to_string()),
            None => match &self.extend_instance {
                Some(inst) => inst.strip_suffix("Instance").unwrap_or(inst).to_string(),
                None => "Common".to_string(),
            },
        }
    }

    fn finish_call_expression(&mut self, pos: u32, expression: NodeId, question_dot: Option<NodeId>, type_args: Option<Vec<NodeId>>, arguments: Vec<NodeId>, is_state_styles_call: bool) -> NodeId {
        let id = self.arena.alloc(K::CALL_EXPRESSION.0, pos, pos);
        self.set_node(id, "expression", Some(expression));
        if let Some(q) = question_dot {
            self.set_node(id, "questionDotToken", Some(q));
        }
        if let Some(ta) = type_args {
            self.set_nodes(id, "typeArguments", ta);
        }
        self.set_nodes(id, "arguments", arguments);
        let finished = self.finish(id, pos);
        if is_state_styles_call {
            self.state_styles_root = None;
        }
        finished
    }

    fn is_valid_virtual_type_args_context(&self) -> bool {
        self.in_build_context() || self.in_builder_context() || self.in_ets_flag(ETS_STYLES) || self.in_ets_flag(ETS_EXTEND)
    }

    fn get_root_component(&self, mut node: NodeId) -> Option<(NodeId, &'static str)> {
        loop {
            let n = self.arena.get(node);
            if n.kind == K::ETS_COMPONENT_EXPRESSION.0 {
                return Some((node, "etsComponentType"));
            }
            if n.kind == K::CALL_EXPRESSION.0
                && let Some(expr) = n.node_field("expression")
                && self.arena.get(expr).kind == 79
            {
                return Some((node, "otherType"));
            }
            let e = n.node_field("expression")?;
            node = e;
        }
    }

    fn parse_ets_type_arguments(&mut self, pos: u32, name: &str) -> Vec<NodeId> {
        vec![self.parse_ets_type(pos, name)]
    }

    fn parse_ets_type(&mut self, pos: u32, name: &str) -> NodeId {
        let ident = self.arena.alloc(79, pos, pos);
        self.arena.get_mut(ident).set_field("escapedText", FieldValue::Str(name.to_string()));
        self.finish_virtual(ident, pos, pos);
        let tr = self.arena.alloc(183, pos, pos);
        self.set_node(tr, "typeName", Some(ident));
        self.finish_virtual(tr, pos, pos)
    }

    fn parse_argument_list(&mut self) -> Vec<NodeId> {
        self.parse_expected(20);
        let args = self.parse_delimited_list(Parser::parse_argument_expression, 21);
        self.parse_expected(21);
        args
    }

    fn parse_argument_expression(&mut self) -> NodeId {
        let saved = self.context_flags;
        self.context_flags &= !(DISALLOW_IN | DECORATOR);
        let result = self.parse_argument_expression_inner();
        self.context_flags = saved;
        result
    }

    fn parse_argument_expression_inner(&mut self) -> NodeId {
        if self.token() == 25 {
            let pos = self.get_node_pos();
            self.next_token();
            let expr = self.parse_assignment_expression_or_higher();
            let id = self.arena.alloc(K::SPREAD_ELEMENT.0, pos, pos);
            self.set_node(id, "expression", Some(expr));
            return self.finish(id, pos);
        }
        if self.token() == 27 {
            let pos = self.get_node_pos();
            let id = self.alloc(233);
            return self.finish(id, pos);
        }
        self.parse_assignment_expression_or_higher()
    }

    fn parse_primary_expression(&mut self) -> NodeId {
        match self.token() {
            8 | 9 | 10 | 14 => self.parse_literal_node(),
            109 | 107 | 105 | 111 | 96 => self.parse_token_node(),
            20 => self.parse_parenthesized_expression(),
            22 => self.parse_array_literal_expression(),
            18 => self.parse_object_literal_expression(),
            99 => self.parse_function_expression(),
            84 => {
                let pos = self.get_node_pos();
                self.parse_class_declaration_or_expression(pos, Vec::new(), K::CLASS_EXPRESSION.0)
            }
            104 => self.parse_new_expression(),
            43 | 68 => {
                if self.scanner.re_scan_slash_token() == 13 {
                    self.parse_literal_node()
                } else {
                    self.parse_identifier()
                }
            }
            15 => self.parse_template_expression(false),
            80 => self.parse_right_side_of_dot(),
            101 => {
                let pos = self.get_node_pos();
                let id = self.arena.alloc(79, pos, pos);
                self.arena.get_mut(id).set_field("escapedText", FieldValue::Str("import".to_string()));
                self.next_token();
                self.finish(id, pos)
            }
            _ => {
                if self.is_ets_component_token() && !self.in_ets_flag(ETS_NEW_EXPR) {
                    self.parse_ets_component_expression()
                } else {
                    self.parse_identifier()
                }
            }
        }
    }

    fn parse_literal_node(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let kind = self.token();
        let value = self.scanner.token_value.clone();
        let id = self.arena.alloc(kind, pos, pos);
        self.arena.get_mut(id).set_field("text", FieldValue::Str(value));
        if matches!(kind, 14..=17) {
            let raw = self.scanner.raw_token_value.clone();
            self.arena.get_mut(id).set_field("rawText", FieldValue::Str(raw));
        }
        self.next_token();
        self.finish(id, pos)
    }

    fn parse_literal_type_node(&mut self, negative: bool) -> NodeId {
        let pos = self.get_node_pos();
        if negative {
            self.next_token();
        }
        let mut expression = if matches!(self.token(), 111 | 96 | 105) {
            self.parse_token_node()
        } else {
            self.parse_literal_node()
        };
        if negative {
            let id = self.arena.alloc(225, pos, pos);
            self.arena.get_mut(id).set_field("operator", FieldValue::Int(40));
            self.set_node(id, "operand", Some(expression));
            self.finish(id, pos);
            expression = id;
        }
        let id = self.arena.alloc(K::LITERAL_TYPE.0, pos, pos);
        self.set_node(id, "literal", Some(expression));
        self.finish(id, pos)
    }

    fn parse_parenthesized_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_expected(20);
        let expr = self.parse_expression();
        self.parse_expected(21);
        let id = self.arena.alloc(217, pos, pos);
        self.set_node(id, "expression", Some(expr));
        self.finish(id, pos)
    }

    fn parse_array_literal_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_expected(22);
        let elements = self.parse_delimited_list(Parser::parse_argument_expression, 23);
        self.parse_expected(23);
        let id = self.arena.alloc(209, pos, pos);
        self.set_nodes(id, "elements", elements);
        self.finish(id, pos)
    }

    fn parse_object_literal_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_expected(18);
        let properties = self.parse_delimited_list(Parser::parse_object_literal_element, 19);
        self.parse_expected(19);
        let id = self.arena.alloc(210, pos, pos);
        self.set_nodes(id, "properties", properties);
        self.finish(id, pos)
    }

    fn parse_object_literal_element(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 25 {
            self.next_token();
            let expr = self.parse_assignment_expression_or_higher();
            let id = self.arena.alloc(307, pos, pos);
            self.set_node(id, "expression", Some(expr));
            return self.finish(id, pos);
        }
        if self.token() == 24 && self.state_styles_root.is_some() {
            let name_text = format!("{}Instance", self.state_styles_root.as_ref().unwrap());
            let name = self.virtual_identifier(pos, &name_text);
            let init = self.parse_assignment_expression_or_higher();
            let id = self.arena.alloc(305, pos, pos);
            self.set_node(id, "name", Some(name));
            self.set_node(id, "initializer", Some(init));
            return self.finish(id, pos);
        }
        if self.parse_contextual_modifier(138) {
            return self.parse_accessor_declaration(pos, Vec::new(), K::GET_ACCESSOR.0);
        }
        if self.parse_contextual_modifier(152) {
            return self.parse_accessor_declaration(pos, Vec::new(), K::SET_ACCESSOR.0);
        }
        let name = self.parse_property_name();
        if self.token() == 20 || self.token() == 29 || self.token() == 41 {
            return self.parse_method_declaration(pos, name);
        }
        if self.arena.get(name).kind == 79 && self.token() != 58 {
            let equals = self.parse_optional_token(63);
            let init = if equals.is_some() { Some(self.parse_assignment_expression_or_higher()) } else { None };
            let id = self.arena.alloc(306, pos, pos);
            self.set_node(id, "name", Some(name));
            if let Some(e) = equals {
                self.set_node(id, "equalsToken", Some(e));
            }
            self.set_node(id, "objectAssignmentInitializer", init);
            return self.finish(id, pos);
        }
        self.parse_expected(58);
        let init = self.parse_assignment_expression_or_higher();
        let id = self.arena.alloc(305, pos, pos);
        self.set_node(id, "name", Some(name));
        self.set_node(id, "initializer", Some(init));
        self.finish(id, pos)
    }

    fn parse_property_name(&mut self) -> NodeId {
        match self.token() {
            10 | 8 => self.parse_literal_node(),
            22 => {
                let pos = self.get_node_pos();
                self.next_token();
                let expr = self.parse_expression();
                self.parse_expected(23);
                let id = self.arena.alloc(166, pos, pos);
                self.set_node(id, "expression", Some(expr));
                self.finish(id, pos)
            }
            _ => self.parse_identifier_name(),
        }
    }

    fn parse_method_declaration(&mut self, pos: u32, name: NodeId) -> NodeId {
        let id = self.arena.alloc(174, pos, pos);
        if self.token() == 41 {
            let tok = self.parse_token_node();
            self.set_node(id, "asteriskToken", Some(tok));
        }
        self.set_node(id, "name", Some(name));
        self.parse_expected(20);
        let params = self.parse_delimited_list(Parser::parse_parameter, 21);
        self.set_nodes(id, "parameters", params);
        self.parse_expected(21);
        if self.parse_optional(58) {
            let ty = self.parse_type();
            self.set_node(id, "type", Some(ty));
        }
        if self.token() == 18 {
            let body = self.parse_block();
            self.set_node(id, "body", Some(body));
        }
        self.finish(id, pos)
    }

    fn parse_function_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::FUNCTION_EXPRESSION.0);
        self.next_token();
        if self.token() == 41 {
            let tok = self.parse_token_node();
            self.set_node(id, "asteriskToken", Some(tok));
        }
        if self.token() == 79 {
            let name = self.parse_identifier();
            self.set_node(id, "name", Some(name));
        }
        self.parse_expected(20);
        let params = self.parse_delimited_list(Parser::parse_parameter, 21);
        self.set_nodes(id, "parameters", params);
        self.parse_expected(21);
        if self.parse_optional(58) {
            let ty = self.parse_type();
            self.set_node(id, "type", Some(ty));
        }
        let body = self.parse_block();
        self.set_node(id, "body", Some(body));
        self.finish(id, pos)
    }

    fn parse_new_expression(&mut self) -> NodeId {
        self.set_ets_flag(ETS_NEW_EXPR, self.in_ets_components_context());
        let pos = self.get_node_pos();
        self.parse_expected(104);
        let expression_pos = self.get_node_pos();
        let primary = self.parse_primary_expression();
        let mut expression = self.parse_member_expression_rest(expression_pos, primary, false);
        let mut type_args: Option<Vec<NodeId>> = None;
        if self.arena.get(expression).kind == K::EXPRESSION_WITH_TYPE_ARGUMENTS.0 {
            type_args = Some(self.arena.get(expression).nodes_field("typeArguments"));
            expression = self.arena.get(expression).node_field("expression").unwrap();
        }
        let arguments = if self.token() == 20 { Some(self.parse_argument_list()) } else { None };
        self.set_ets_flag(ETS_NEW_EXPR, false);
        let id = self.arena.alloc(K::NEW_EXPRESSION.0, pos, pos);
        self.set_node(id, "expression", Some(expression));
        if let Some(ta) = type_args {
            self.set_nodes(id, "typeArguments", ta);
        }
        if let Some(a) = arguments {
            self.set_nodes(id, "arguments", a);
        }
        self.finish(id, pos)
    }

    fn parse_template_expression(&mut self, is_tagged: bool) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::TEMPLATE_EXPRESSION.0);
        if is_tagged {
            self.scanner.re_scan_template_head_or_no_substitution_template();
        }
        let head = self.parse_literal_node();
        self.set_node(id, "head", Some(head));
        let mut spans = Vec::new();
        loop {
            let span_pos = self.get_node_pos();
            let span = self.arena.alloc(K::TEMPLATE_SPAN.0, span_pos, span_pos);
            let expr = self.parse_expression();
            self.set_node(span, "expression", Some(expr));
            let literal = if self.token() == 19 {
                self.scanner.re_scan_template_token(is_tagged);
                self.parse_literal_node()
            } else {
                self.parse_expected_token(17)
            };
            let lit_kind = self.arena.get(literal).kind;
            self.set_node(span, "literal", Some(literal));
            self.finish(span, span_pos);
            spans.push(span);
            if lit_kind != 16 {
                break;
            }
        }
        self.set_nodes(id, "templateSpans", spans);
        self.finish(id, pos)
    }

    fn parse_type(&mut self) -> NodeId {
        let saved_type_ctx = self.context_flags;
        self.context_flags &= !(YIELD | AWAIT);
        let ty = self.parse_union_type_or_higher();
        self.context_flags = saved_type_ctx;
        ty
    }

    fn parse_union_type_or_higher(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 51 {
            self.next_token();
        }
        let mut ty = self.parse_intersection_type_or_higher();
        if self.token() == 51 {
            let mut types = vec![ty];
            while self.parse_optional(51) {
                types.push(self.parse_intersection_type_or_higher());
            }
            let id = self.arena.alloc(K::UNION_TYPE.0, pos, pos);
            self.set_nodes(id, "types", types);
            ty = self.finish(id, pos);
        }
        ty
    }

    fn parse_intersection_type_or_higher(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 50 {
            self.next_token();
        }
        let mut ty = self.parse_type_operator_or_higher();
        if self.token() == 50 {
            let mut types = vec![ty];
            while self.parse_optional(50) {
                types.push(self.parse_type_operator_or_higher());
            }
            let id = self.arena.alloc(K::INTERSECTION_TYPE.0, pos, pos);
            self.set_nodes(id, "types", types);
            ty = self.finish(id, pos);
        }
        ty
    }

    fn parse_type_operator_or_higher(&mut self) -> NodeId {
        match self.token() {
            142 | 158 | 147 => {
                let op = self.token();
                self.parse_type_operator(op)
            }
            139 => self.parse_infer_type(),
            _ => self.parse_postfix_type_or_higher(),
        }
    }

    fn parse_infer_type(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_expected(139);
        let type_parameter = self.parse_type_parameter();
        let id = self.arena.alloc(K::INFER_TYPE.0, pos, pos);
        self.set_node(id, "typeParameter", Some(type_parameter));
        self.finish(id, pos)
    }

    fn parse_type_operator(&mut self, operator: u16) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_expected(operator);
        let ty = self.parse_type_operator_or_higher();
        let id = self.arena.alloc(K::TYPE_OPERATOR.0, pos, pos);
        self.arena.get_mut(id).set_field("operator", FieldValue::Int(operator as i64));
        self.set_node(id, "type", Some(ty));
        self.finish(id, pos)
    }

    fn parse_postfix_type_or_higher(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let mut ty = self.parse_base_type();
        while !self.scanner.has_preceding_line_break() {
            let Some(updated) = self.parse_postfix_type_step(pos, ty) else {
                return ty;
            };
            ty = updated;
        }
        ty
    }

    fn parse_postfix_type_step(&mut self, pos: u32, ty: NodeId) -> Option<NodeId> {
        match self.token() {
            53 => {
                self.next_token();
                let id = self.arena.alloc(K::JS_DOC_NON_NULLABLE_TYPE.0, pos, pos);
                self.set_node(id, "type", Some(ty));
                Some(self.finish(id, pos))
            }
            57 => {
                if self.look_ahead(|p| is_start_of_type_token(p.next_token())) {
                    return None;
                }
                self.next_token();
                let id = self.arena.alloc(K::JS_DOC_NULLABLE_TYPE.0, pos, pos);
                self.set_node(id, "type", Some(ty));
                Some(self.finish(id, pos))
            }
            22 => {
                let arr_pos = self.arena.get(ty).pos;
                self.next_token();
                if self.token() == 23 {
                    self.next_token();
                    let id = self.arena.alloc(K::ARRAY_TYPE.0, arr_pos, arr_pos);
                    self.set_node(id, "elementType", Some(ty));
                    Some(self.finish(id, arr_pos))
                } else {
                    let index = self.parse_type();
                    self.parse_expected(23);
                    let id = self.arena.alloc(K::INDEXED_ACCESS_TYPE.0, arr_pos, arr_pos);
                    self.set_node(id, "objectType", Some(ty));
                    self.set_node(id, "indexType", Some(index));
                    Some(self.finish(id, arr_pos))
                }
            }
            _ => None,
        }
    }

    fn parse_base_type(&mut self) -> NodeId {
        if self.is_start_of_function_type() {
            return self.parse_function_or_constructor_type();
        }
        let pos = self.get_node_pos();
        match self.token() {
            101 => self.parse_import_type(),
            15 => self.parse_template_type(),
            22 => self.parse_tuple_type(),
            113 => {
                if self.look_ahead(|p| p.next_token() == 101) {
                    self.parse_import_type()
                } else {
                    self.parse_type_query()
                }
            }
            132 | 135 | 149 | 153 | 154 | 162 | 159 | 145 | 115 | 157 | 110 | 150 => self.parse_token_node(),
            109 => {
                let id = self.arena.alloc(197, pos, pos);
                self.next_token();
                let this_node = self.finish(id, pos);
                if self.token() == 141 && !self.scanner.has_preceding_line_break() {
                    self.next_token();
                    let ty = self.parse_type();
                    let pred = self.arena.alloc(K::TYPE_PREDICATE.0, pos, pos);
                    self.set_node(pred, "parameterName", Some(this_node));
                    self.set_node(pred, "type", Some(ty));
                    return self.finish(pred, pos);
                }
                this_node
            }
            130 => {
                if self.look_ahead(|p| {
                    let t = p.next_token();
                    t >= 79 && !p.scanner.has_preceding_line_break()
                }) {
                    self.parse_asserts_type_predicate()
                } else {
                    let name = self.parse_identifier_name();
                    let id = self.arena.alloc(183, pos, pos);
                    self.set_node(id, "typeName", Some(name));
                    self.finish(id, pos)
                }
            }
            40 => {
                if self.look_ahead(|p| {
                    p.next_token();
                    matches!(p.token(), 8 | 9)
                }) {
                    self.parse_literal_type_node(true)
                } else {
                    let id = self.arena.alloc(132, pos, pos);
                    self.next_token();
                    self.finish(id, pos)
                }
            }
            8 | 9 | 10 | 14 | 111 | 96 | 105 => self.parse_literal_type_node(false),
            79 => {
                let mut name = self.parse_identifier();
                while self.token() == 24 {
                    self.next_token();
                    let right = self.parse_identifier_name();
                    let qn = self.arena.alloc(165, self.arena.get(name).pos, self.arena.get(name).pos);
                    self.set_node(qn, "left", Some(name));
                    self.set_node(qn, "right", Some(right));
                    self.finish(qn, self.arena.get(name).pos);
                    name = qn;
                }
                let id = self.arena.alloc(183, pos, pos);
                self.set_node(id, "typeName", Some(name));
                if self.token() == 29 && !self.scanner.has_preceding_line_break() {
                    let type_args = self.parse_bracketed_list(Parser::parse_type, 29, 31);
                    self.set_nodes(id, "typeArguments", type_args);
                }
                self.finish(id, pos)
            }
            18 => {
                let members = self.parse_object_type_members();
                let id = self.arena.alloc(K::TYPE_LITERAL.0, pos, pos);
                self.set_nodes(id, "members", members);
                self.finish(id, pos)
            }
            20 => {
                self.next_token();
                let inner = self.parse_type();
                self.parse_expected(21);
                let id = self.arena.alloc(196, pos, pos);
                self.set_node(id, "type", Some(inner));
                self.finish(id, pos)
            }
            _ => {
                let id = self.arena.alloc(132, pos, pos);
                self.next_token();
                self.finish(id, pos)
            }
        }
    }

    fn is_start_of_function_type(&mut self) -> bool {
        if self.token() == 29 {
            return true;
        }
        if self.token() == 20 && self.look_ahead(|p| p.is_unambiguously_start_of_function_type()) {
            return true;
        }
        self.token() == 104 || (self.token() == 127 && self.look_ahead(|p| p.next_token() == 104))
    }

    fn is_unambiguously_start_of_function_type(&mut self) -> bool {
        self.next_token();
        if self.token() == 21 || self.token() == 25 {
            return true;
        }
        if !self.skip_parameter_start() {
            return false;
        }
        if matches!(self.token(), 58 | 27 | 57 | 63) {
            return true;
        }
        if self.token() != 21 {
            return false;
        }
        self.next_token();
        self.token() == 38
    }

    fn skip_parameter_start(&mut self) -> bool {
        if is_modifier_kind(self.token()) {
            self.parse_modifiers();
        }
        if self.token() == 79 || self.token() > 117 || self.token() == 109 {
            self.next_token();
            return true;
        }
        if self.token() == 22 || self.token() == 18 {
            self.parse_identifier_or_pattern();
            return true;
        }
        false
    }

    fn parse_function_or_constructor_type(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let abstract_tok = self.parse_optional_token(127);
        let is_constructor = self.parse_optional(104);
        let type_params = self.parse_type_parameters();
        let params = self.parse_parameters_full(4);
        self.parse_expected(38);
        let ty = self.parse_type_or_type_predicate();
        let kind = if is_constructor { K::CONSTRUCTOR_TYPE.0 } else { K::FUNCTION_TYPE.0 };
        let id = self.arena.alloc(kind, pos, pos);
        if let Some(a) = abstract_tok {
            self.set_nodes(id, "modifiers", vec![a]);
        }
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", Some(ty));
        self.finish(id, pos)
    }

    fn parse_entity_name(&mut self) -> NodeId {
        let mut name = self.parse_identifier_name();
        while self.token() == 24 {
            self.next_token();
            let right = self.parse_identifier_name();
            let qn = self.arena.alloc(165, self.arena.get(name).pos, self.arena.get(name).pos);
            self.set_node(qn, "left", Some(name));
            self.set_node(qn, "right", Some(right));
            self.finish(qn, self.arena.get(name).pos);
            name = qn;
        }
        name
    }

    fn parse_import_type(&mut self) -> NodeId {
        self.source_flags |= 2097152;
        let pos = self.get_node_pos();
        let is_typeof = self.parse_optional(113);
        self.parse_expected(101);
        self.parse_expected(20);
        let argument = self.parse_type();
        self.parse_expected(21);
        let qualifier = if self.parse_optional(24) { Some(self.parse_entity_name()) } else { None };
        let type_args = if self.token() == 29 && !self.scanner.has_preceding_line_break() {
            Some(self.parse_bracketed_list(Parser::parse_type, 29, 31))
        } else {
            None
        };
        let id = self.arena.alloc(K::IMPORT_TYPE.0, pos, pos);
        self.set_node(id, "argument", Some(argument));
        self.set_node(id, "qualifier", qualifier);
        if let Some(ta) = type_args {
            self.set_nodes(id, "typeArguments", ta);
        }
        self.arena.get_mut(id).set_field("isTypeOf", FieldValue::Bool(is_typeof));
        self.finish(id, pos)
    }

    fn parse_type_query(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        self.parse_expected(113);
        let expr_name = self.parse_entity_name();
        let type_args = if !self.scanner.has_preceding_line_break() && self.token() == 29 {
            Some(self.parse_bracketed_list(Parser::parse_type, 29, 31))
        } else {
            None
        };
        let id = self.arena.alloc(K::TYPE_QUERY.0, pos, pos);
        self.set_node(id, "exprName", Some(expr_name));
        if let Some(ta) = type_args {
            self.set_nodes(id, "typeArguments", ta);
        }
        self.finish(id, pos)
    }

    fn parse_template_type(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::TEMPLATE_LITERAL_TYPE.0);
        let head = self.parse_literal_node();
        self.set_node(id, "head", Some(head));
        let mut spans = Vec::new();
        loop {
            let span_pos = self.get_node_pos();
            let span = self.arena.alloc(K::TEMPLATE_LITERAL_TYPE_SPAN.0, span_pos, span_pos);
            let ty = self.parse_type();
            self.set_node(span, "type", Some(ty));
            let literal = if self.token() == 19 {
                self.scanner.re_scan_template_token(false);
                self.parse_literal_node()
            } else {
                self.parse_expected_token(17)
            };
            let lit_kind = self.arena.get(literal).kind;
            self.set_node(span, "literal", Some(literal));
            self.finish(span, span_pos);
            spans.push(span);
            if lit_kind != 16 {
                break;
            }
        }
        self.set_nodes(id, "templateSpans", spans);
        self.finish(id, pos)
    }

    fn parse_tuple_type(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let elements = self.parse_bracketed_list(Parser::parse_tuple_element, 22, 23);
        let id = self.arena.alloc(K::TUPLE_TYPE.0, pos, pos);
        self.set_nodes(id, "elements", elements);
        self.finish(id, pos)
    }

    fn parse_tuple_element(&mut self) -> NodeId {
        if self.look_ahead(|p| p.is_tuple_element_name()) {
            let pos = self.get_node_pos();
            let dotdotdot = self.parse_optional_token(25);
            let name = self.parse_identifier_name();
            let question = self.parse_optional_token(57);
            self.parse_expected(58);
            let ty = self.parse_tuple_element_type();
            let id = self.arena.alloc(K::NAMED_TUPLE_MEMBER.0, pos, pos);
            self.set_node(id, "dotDotDotToken", dotdotdot);
            self.set_node(id, "name", Some(name));
            self.set_node(id, "questionToken", question);
            self.set_node(id, "type", Some(ty));
            return self.finish(id, pos);
        }
        self.parse_tuple_element_type()
    }

    fn parse_tuple_element_type(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.parse_optional(25) {
            let ty = self.parse_type();
            let id = self.arena.alloc(K::REST_TYPE.0, pos, pos);
            self.set_node(id, "type", Some(ty));
            return self.finish(id, pos);
        }
        let ty = self.parse_type();
        if self.arena.get(ty).kind == K::JS_DOC_NULLABLE_TYPE.0 {
            let inner = self.arena.get(ty).node_field("type");
            let nullable_pos = self.arena.get(ty).pos;
            if inner.map(|i| self.arena.get(i).pos) == Some(nullable_pos) {
                let end = self.arena.get(ty).end;
                let flags = self.arena.get(ty).flags;
                let id = self.arena.alloc(K::OPTIONAL_TYPE.0, nullable_pos, end);
                self.set_node(id, "type", inner);
                self.arena.get_mut(id).flags = flags;
                return id;
            }
        }
        ty
    }

    fn is_tuple_element_name(&mut self) -> bool {
        if self.token() == 25 {
            let t = self.next_token();
            return t >= 79 && self.is_next_token_colon_or_question_colon();
        }
        self.token() >= 79 && self.is_next_token_colon_or_question_colon()
    }

    fn is_next_token_colon_or_question_colon(&mut self) -> bool {
        if self.next_token() == 58 {
            return true;
        }
        self.token() == 57 && self.next_token() == 58
    }

    fn parse_type_member(&mut self) -> NodeId {
        if self.token() == 20 || self.token() == 29 {
            return self.parse_signature_member(K::CALL_SIGNATURE.0);
        }
        if self.token() == 104
            && self.look_ahead(|p| {
                let t = p.next_token();
                t == 20 || t == 29
            })
        {
            return self.parse_signature_member(K::CONSTRUCT_SIGNATURE.0);
        }
        let pos = self.get_node_pos();
        let modifiers = self.parse_modifiers();
        if self.parse_contextual_modifier(138) {
            return self.parse_accessor_declaration(pos, modifiers, K::GET_ACCESSOR.0);
        }
        if self.parse_contextual_modifier(152) {
            return self.parse_accessor_declaration(pos, modifiers, K::SET_ACCESSOR.0);
        }
        if self.is_index_signature() {
            return self.parse_index_signature_declaration(pos, modifiers);
        }
        self.parse_property_or_method_signature(pos, modifiers)
    }

    fn is_unambiguously_index_signature(&mut self) -> bool {
        self.next_token();
        if self.token() == 25 || self.token() == 23 {
            return true;
        }
        if is_modifier_kind(self.token()) {
            self.next_token();
            if self.token() == 79 || self.token() > 117 {
                return true;
            }
        } else if !(self.token() == 79 || self.token() > 117) {
            return false;
        } else {
            self.next_token();
        }
        if self.token() == 58 || self.token() == 27 {
            return true;
        }
        if self.token() != 57 {
            return false;
        }
        self.next_token();
        self.token() == 58 || self.token() == 27 || self.token() == 23
    }

    fn is_index_signature(&mut self) -> bool {
        self.token() == 22 && self.look_ahead(|p| p.is_unambiguously_index_signature())
    }

    fn parse_index_signature_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        let parameters = self.parse_bracketed_list(Self::parse_parameter, 22, 23);
        let ty = self.parse_type_annotation();
        if ty.is_none() {
            let at = self.get_node_pos();
            self.parse_diagnostics.push((at, at));
        }
        self.parse_type_member_semicolon();
        let id = self.arena.alloc(K::INDEX_SIGNATURE.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_nodes(id, "parameters", parameters);
        self.set_node(id, "type", ty);
        self.finish(id, pos)
    }

    fn parse_signature_member(&mut self, kind: u16) -> NodeId {
        let pos = self.get_node_pos();
        if kind == K::CONSTRUCT_SIGNATURE.0 {
            self.parse_expected(104);
        }
        let type_params = self.parse_type_parameters();
        let params = self.parse_parameters_full(4);
        let ty = self.parse_return_type();
        self.parse_type_member_semicolon();
        let id = self.arena.alloc(kind, pos, pos);
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", ty);
        self.finish(id, pos)
    }

    fn parse_property_or_method_signature(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        let name = self.parse_property_name();
        let question = self.parse_optional_token(57);
        let id;
        if self.token() == 20 || self.token() == 29 {
            let type_params = self.parse_type_parameters();
            let params = self.parse_parameters_full(4);
            let ty = self.parse_return_type();
            id = self.arena.alloc(K::METHOD_SIGNATURE.0, pos, pos);
            if !type_params.is_empty() {
                self.set_nodes(id, "typeParameters", type_params);
            }
            self.set_nodes(id, "parameters", params);
            self.set_node(id, "type", ty);
        } else {
            let ty = self.parse_type_annotation();
            id = self.arena.alloc(K::PROPERTY_SIGNATURE.0, pos, pos);
            self.set_node(id, "type", ty);
        }
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(name));
        self.set_node(id, "questionToken", question);
        self.parse_type_member_semicolon();
        self.finish(id, pos)
    }

    fn parse_type_member_semicolon(&mut self) {
        if self.parse_optional(27) {
            return;
        }
        self.parse_semicolon();
    }

    fn parse_object_type_members(&mut self) -> Vec<NodeId> {
        self.parse_expected(18);
        let mut members = Vec::new();
        while self.token() != 19 && self.token() != 1 {
            let start = self.scanner.start_pos;
            let m = self.parse_type_member();
            members.push(m);
            if start == self.scanner.start_pos {
                self.next_token();
            }
        }
        self.parse_expected(19);
        members
    }

    fn parse_modifiers(&mut self) -> Vec<NodeId> {
        self.parse_modifiers_full(false)
    }

    fn parse_modifiers_full(&mut self, should_add_readonly: bool) -> Vec<NodeId> {
        let mut list = Vec::new();
        let mut has_seen_static = false;
        let mut has_readonly = false;
        loop {
            let pos = self.get_node_pos();
            let kind = self.token();
            if kind == 125 && has_seen_static {
                break;
            }
            if !is_modifier_kind(kind) {
                break;
            }
            let ok = self.try_parse(|p| if p.next_token_can_follow_modifier() { Some(()) } else { None });
            if ok.is_none() {
                break;
            }
            let id = self.arena.alloc(kind, pos, pos);
            self.finish(id, pos);
            if kind == 125 {
                has_seen_static = true;
            }
            if kind == 147 {
                has_readonly = true;
            }
            list.push(id);
        }
        if should_add_readonly && !has_readonly {
            let ro = self.arena.alloc(147, 0, 0);
            self.finish_virtual(ro, 0, 0);
            list.push(ro);
        }
        list
    }

    fn has_param_and_no_once_decorator(&self, decorators: &[NodeId]) -> bool {
        let mut has_param = false;
        let mut has_once = false;
        for &d in decorators {
            let node = self.arena.get(d);
            let Some(expr) = node.node_field("expression") else {
                continue;
            };
            let en = self.arena.get(expr);
            if en.kind != 79 {
                continue;
            }
            match en.str_field("escapedText") {
                Some("Param") => has_param = true,
                Some("Once") => has_once = true,
                _ => {}
            }
        }
        has_param && !has_once
    }

    fn parse_contextual_modifier(&mut self, t: u16) -> bool {
        if self.token() != t {
            return false;
        }
        self.try_parse(|p| if p.next_token_can_follow_modifier() { Some(()) } else { None }).is_some()
    }

    fn next_token_can_follow_modifier(&mut self) -> bool {
        match self.token() {
            86 => self.next_token() == 93,
            94 => {
                self.next_token();
                if self.token() == 89 {
                    return self.look_ahead(|p| p.next_token_can_follow_default_keyword());
                }
                if self.token() == 155 {
                    return self.look_ahead(Parser::next_token_can_follow_export_modifier);
                }
                self.can_follow_export_modifier()
            }
            89 => self.next_token_can_follow_default_keyword(),
            128 | 125 | 138 | 152 => {
                self.next_token();
                self.can_follow_modifier()
            }
            _ => {
                self.next_token();
                if self.scanner.has_preceding_line_break() { false } else { self.can_follow_modifier() }
            }
        }
    }

    fn next_token_can_follow_export_modifier(&mut self) -> bool {
        self.next_token();
        self.can_follow_export_modifier()
    }

    fn can_follow_modifier(&self) -> bool {
        let t = self.token();
        t == 22 || t == 18 || t == 41 || t == 25 || is_literal_property_name(t)
    }

    fn can_follow_export_modifier(&self) -> bool {
        let t = self.token();
        t != 41 && t != 129 && t != 18 && self.can_follow_modifier()
    }

    fn next_token_can_follow_default_keyword(&mut self) -> bool {
        self.next_token();
        let t = self.token();
        t == 84 || (self.in_context(ETS_CONTEXT) && t == 85) || t == 99 || t == 119 || t == 127
    }

    fn parse_decorators(&mut self) -> Vec<NodeId> {
        let mut list = Vec::new();
        loop {
            let pos = self.get_node_pos();
            if !self.parse_optional(59) {
                break;
            }
            let saved = self.context_flags;
            self.context_flags |= DECORATOR;
            let expr = self.parse_left_hand_side_expression_or_higher();
            self.context_flags = saved;
            let id = self.arena.alloc(K::DECORATOR.0, pos, pos);
            self.set_node(id, "expression", Some(expr));
            self.finish(id, pos);
            list.push(id);
        }
        list
    }

    fn parse_type_parameters(&mut self) -> Vec<NodeId> {
        if self.token() == 29 {
            self.parse_bracketed_list(Parser::parse_type_parameter, 29, 31)
        } else {
            Vec::new()
        }
    }

    fn parse_bracketed_list(&mut self, parse_element: fn(&mut Self) -> NodeId, open: u16, close: u16) -> Vec<NodeId> {
        if self.parse_expected(open) {
            let result = self.parse_delimited_list(parse_element, close);
            self.parse_expected(close);
            result
        } else {
            Vec::new()
        }
    }

    fn parse_type_parameter(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let modifiers = self.parse_modifiers();
        let name = self.parse_identifier();
        let id = self.arena.alloc(K::TYPE_PARAMETER.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(name));
        if self.parse_optional(95) {
            let constraint = self.parse_type();
            self.set_node(id, "constraint", Some(constraint));
        }
        if self.parse_optional(63) {
            let default = self.parse_type();
            self.set_node(id, "default", Some(default));
        }
        self.finish(id, pos)
    }

    fn parse_type_annotation(&mut self) -> Option<NodeId> {
        if self.parse_optional(58) { Some(self.parse_type()) } else { None }
    }

    fn parse_initializer(&mut self) -> Option<NodeId> {
        if self.parse_optional(63) { Some(self.parse_assignment_expression_or_higher()) } else { None }
    }

    fn parse_return_type(&mut self) -> Option<NodeId> {
        if self.parse_optional(58) { Some(self.parse_type_or_type_predicate()) } else { None }
    }

    fn parse_type_or_type_predicate(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let type_predicate_variable = if self.token() == 79 || self.token() > 117 {
            self.try_parse(|p| p.parse_type_predicate_prefix())
        } else {
            None
        };
        let ty = self.parse_type();
        if let Some(var) = type_predicate_variable {
            let id = self.arena.alloc(K::TYPE_PREDICATE.0, pos, pos);
            self.set_node(id, "parameterName", Some(var));
            self.set_node(id, "type", Some(ty));
            self.finish(id, pos)
        } else {
            ty
        }
    }

    fn parse_type_predicate_prefix(&mut self) -> Option<NodeId> {
        let id = self.parse_identifier();
        if self.token() == 141 && !self.scanner.has_preceding_line_break() {
            self.next_token();
            return Some(id);
        }
        None
    }

    fn parse_asserts_type_predicate(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let asserts_modifier = self.parse_expected_token(130);
        let parameter_name = if self.token() == 109 {
            let this_pos = self.get_node_pos();
            let id = self.arena.alloc(197, this_pos, this_pos);
            self.next_token();
            self.finish(id, this_pos)
        } else {
            self.parse_identifier()
        };
        let ty = if self.parse_optional(141) { Some(self.parse_type()) } else { None };
        let id = self.arena.alloc(K::TYPE_PREDICATE.0, pos, pos);
        self.set_node(id, "assertsModifier", Some(asserts_modifier));
        self.set_node(id, "parameterName", Some(parameter_name));
        self.set_node(id, "type", ty);
        self.finish(id, pos)
    }

    fn parse_parameters_full(&mut self, flags: u32) -> Vec<NodeId> {
        if !self.parse_expected(20) {
            return Vec::new();
        }
        let saved_yield = self.in_context(YIELD);
        let saved_await = self.in_context(AWAIT);
        self.set_context(YIELD, flags & 1 != 0);
        self.set_context(AWAIT, flags & 2 != 0);
        let params = self.parse_delimited_list(Parser::parse_parameter, 21);
        self.set_context(YIELD, saved_yield);
        self.set_context(AWAIT, saved_await);
        self.parse_expected(21);
        params
    }

    fn parse_function_block(&mut self, flags: u32) -> NodeId {
        let saved_yield = self.in_context(YIELD);
        let saved_await = self.in_context(AWAIT);
        self.set_context(YIELD, flags & 1 != 0);
        self.set_context(AWAIT, flags & 2 != 0);
        let block = self.parse_block();
        self.set_context(YIELD, saved_yield);
        self.set_context(AWAIT, saved_await);
        block
    }

    fn parse_function_block_or_semicolon(&mut self, flags: u32) -> Option<NodeId> {
        if self.token() != 18 {
            if self.can_parse_semicolon() {
                self.parse_semicolon();
            }
            return None;
        }
        Some(self.parse_function_block(flags))
    }

    fn parse_heritage_clauses(&mut self) -> Vec<NodeId> {
        let mut clauses = Vec::new();
        while self.token() == 95 || self.token() == 118 {
            let clause = self.parse_heritage_clause();
            clauses.push(clause);
        }
        clauses
    }

    fn parse_heritage_clause(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let tok = self.token();
        self.next_token();
        let types = self.parse_delimited_list(Parser::parse_expression_with_type_arguments, 18);
        let id = self.arena.alloc(K::HERITAGE_CLAUSE.0, pos, pos);
        self.arena.get_mut(id).set_field("token", FieldValue::Int(tok as i64));
        self.set_nodes(id, "types", types);
        self.finish(id, pos)
    }

    fn parse_expression_with_type_arguments(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let expression = self.parse_left_hand_side_expression_or_higher();
        if self.arena.get(expression).kind == K::EXPRESSION_WITH_TYPE_ARGUMENTS.0 {
            return expression;
        }
        let type_args = if self.token() == 29 { Some(self.parse_bracketed_list(Parser::parse_type, 29, 31)) } else { None };
        let id = self.arena.alloc(K::EXPRESSION_WITH_TYPE_ARGUMENTS.0, pos, pos);
        self.set_node(id, "expression", Some(expression));
        if let Some(ta) = type_args {
            self.set_nodes(id, "typeArguments", ta);
        }
        self.finish(id, pos)
    }

    fn parse_class_declaration_or_expression(&mut self, pos: u32, modifiers: Vec<NodeId>, kind: u16) -> NodeId {
        let saved_await = self.in_context(AWAIT);
        self.parse_expected(84);
        let name = if self.token() == 79 { Some(self.parse_identifier()) } else { None };
        let type_params = self.parse_type_parameters();
        if modifiers.iter().any(|&m| self.arena.get(m).kind == 94) {
            self.set_context(AWAIT, true);
        }
        let heritage = self.parse_heritage_clauses();
        let id = self.arena.alloc(kind, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", name);
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        if !heritage.is_empty() {
            self.set_nodes(id, "heritageClauses", heritage);
        }
        self.parse_expected(18);
        let members = self.parse_class_members();
        self.set_nodes(id, "members", members);
        self.parse_expected(19);
        self.set_context(AWAIT, saved_await);
        self.finish(id, pos)
    }

    fn parse_struct_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        let saved_await = self.in_context(AWAIT);
        self.parse_expected(85);
        self.set_ets_flag(ETS_STRUCT, true);
        let name = if self.token() == 79 { Some(self.parse_identifier()) } else { None };
        let type_params = self.parse_type_parameters();
        if modifiers.iter().any(|&m| self.arena.get(m).kind == 94) {
            self.set_context(AWAIT, true);
        }
        let mut heritage = self.parse_heritage_clauses();
        if heritage.is_empty() && !self.custom_component.is_empty() {
            heritage = self.create_virtual_heritage();
        }
        let id = self.arena.alloc(K::STRUCT_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", name);
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        if !heritage.is_empty() {
            self.set_nodes(id, "heritageClauses", heritage);
        }
        self.parse_expected(18);
        let members = self.parse_struct_members(pos);
        self.set_nodes(id, "members", members);
        if let Some(props) = self.struct_props_type_literal.take() {
            self.set_node(id, "structPropsTypeLiteral", Some(props));
        }
        self.parse_expected(19);
        self.set_context(AWAIT, saved_await);
        self.set_ets_flag(ETS_STRUCT, false);
        self.finish(id, pos)
    }

    fn finish_virtual(&mut self, id: NodeId, pos: u32, end: u32) -> NodeId {
        let n = self.arena.get_mut(id);
        n.pos = pos;
        n.end = end;
        n.flags |= self.context_flags;
        id
    }

    fn create_virtual_heritage(&mut self) -> Vec<NodeId> {
        let cur_pos = self.get_node_pos();
        let ident = self.arena.alloc(79, cur_pos, cur_pos);
        let cc = self.custom_component.clone();
        self.arena.get_mut(ident).set_field("escapedText", FieldValue::Str(cc));
        self.finish_virtual(ident, cur_pos, cur_pos);
        let ewta = self.arena.alloc(K::EXPRESSION_WITH_TYPE_ARGUMENTS.0, cur_pos, cur_pos);
        self.set_node(ewta, "expression", Some(ident));
        self.finish_virtual(ewta, cur_pos, cur_pos);
        let clause = self.arena.alloc(K::HERITAGE_CLAUSE.0, cur_pos, cur_pos);
        self.arena.get_mut(clause).set_field("token", FieldValue::Int(95));
        self.set_nodes(clause, "types", vec![ewta]);
        self.finish_virtual(clause, cur_pos, cur_pos);
        vec![clause]
    }

    fn parse_struct_members(&mut self, pos: u32) -> Vec<NodeId> {
        let members = self.parse_class_members();
        let mut virtual_members = Vec::new();
        let mut virtual_param_props = Vec::new();
        for &m in &members {
            virtual_members.push(m);
            if self.arena.get(m).kind != K::PROPERTY_DECLARATION.0 {
                continue;
            }
            let name = self.arena.get(m).node_field("name");
            let ty = self.arena.get(m).node_field("type");
            let mods: Vec<NodeId> = self.arena.get(m).nodes_field("modifiers").into_iter().filter(|&id| self.arena.get(id).kind != K::DECORATOR.0).collect();
            let ps = self.arena.alloc(K::PROPERTY_SIGNATURE.0, 0, 0);
            if !mods.is_empty() {
                self.set_nodes(ps, "modifiers", mods);
            }
            self.set_node(ps, "name", name);
            let qt = self.arena.alloc(57, 0, 0);
            self.set_node(ps, "questionToken", Some(qt));
            self.set_node(ps, "type", ty);
            self.finish_virtual(ps, 0, 0);
            virtual_param_props.push(ps);
        }
        let mut props_type_literal: Option<NodeId> = None;
        if !virtual_param_props.is_empty() {
            let tl = self.arena.alloc(K::TYPE_LITERAL.0, 0, 0);
            self.set_nodes(tl, "members", virtual_param_props.clone());
            self.finish_virtual(tl, 0, 0);
            props_type_literal = Some(tl);
        }
        let has_explicit_ctor = members.iter().any(|&member| self.arena.get(member).kind == K::CONSTRUCTOR.0);
        if has_explicit_ctor {
            self.struct_props_type_literal = props_type_literal;
            return virtual_members;
        }
        self.struct_props_type_literal = None;
        let mut parameters = Vec::new();
        if let Some(tl) = props_type_literal {
            let value_id = self.arena.alloc(79, 0, 0);
            self.arena.get_mut(value_id).set_field("escapedText", FieldValue::Str("value".to_string()));
            self.finish_virtual(value_id, 0, 0);
            let qt = self.arena.alloc(57, 0, 0);
            let param = self.arena.alloc(K::PARAMETER.0, 0, 0);
            self.set_node(param, "name", Some(value_id));
            self.set_node(param, "questionToken", Some(qt));
            self.set_node(param, "type", Some(tl));
            self.finish_virtual(param, 0, 0);
            parameters.push(param);
        }
        let storage_id = self.arena.alloc(79, 0, 0);
        self.arena.get_mut(storage_id).set_field("escapedText", FieldValue::Str("##storage".to_string()));
        self.finish_virtual(storage_id, 0, 0);
        let qt = self.arena.alloc(57, 0, 0);
        let ls_id = self.arena.alloc(79, 0, 0);
        self.arena.get_mut(ls_id).set_field("escapedText", FieldValue::Str("LocalStorage".to_string()));
        self.finish_virtual(ls_id, 0, 0);
        let ls_ref = self.arena.alloc(183, 0, 0);
        self.set_node(ls_ref, "typeName", Some(ls_id));
        self.finish_virtual(ls_ref, 0, 0);
        let storage_param = self.arena.alloc(K::PARAMETER.0, 0, 0);
        self.set_node(storage_param, "name", Some(storage_id));
        self.set_node(storage_param, "questionToken", Some(qt));
        self.set_node(storage_param, "type", Some(ls_ref));
        self.finish_virtual(storage_param, 0, 0);
        parameters.push(storage_param);
        let empty_body = self.arena.alloc(K::BLOCK.0, 0, 0);
        self.set_nodes(empty_body, "statements", Vec::new());
        self.finish_virtual(empty_body, 0, 0);
        let ctor = self.arena.alloc(K::CONSTRUCTOR.0, 0, 0);
        self.set_nodes(ctor, "parameters", parameters);
        self.set_node(ctor, "body", Some(empty_body));
        self.finish_virtual(ctor, pos, pos);
        virtual_members.insert(0, ctor);
        virtual_members
    }

    fn parse_class_members(&mut self) -> Vec<NodeId> {
        let mut members = Vec::new();
        while self.token() != 19 && self.token() != 1 {
            let start = self.scanner.start_pos;
            let m = self.parse_class_element();
            members.push(m);
            if start == self.scanner.start_pos {
                self.next_token();
            }
        }
        members
    }

    fn parse_class_element(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        if self.token() == 26 {
            self.next_token();
            let id = self.alloc(K::SEMICOLON_CLASS_ELEMENT.0);
            return self.finish(id, pos);
        }
        let decorators = self.parse_decorators();
        if self.token() == 125 && self.look_ahead(|p| p.next_token() == 18) {
            self.parse_expected(125);
            let body = self.parse_function_block(2);
            let id = self.arena.alloc(K::CLASS_STATIC_BLOCK_DECLARATION.0, pos, pos);
            self.set_node(id, "body", Some(body));
            return self.finish(id, pos);
        }
        let should_add_readonly = self.in_struct_context() && self.has_param_and_no_once_decorator(&decorators);
        let modifiers = self.parse_modifiers_full(should_add_readonly);
        let combined = combine_decorators_modifiers(&decorators, &modifiers);
        if self.parse_contextual_modifier(138) {
            return self.parse_accessor_declaration(pos, combined, K::GET_ACCESSOR.0);
        }
        if self.parse_contextual_modifier(152) {
            return self.parse_accessor_declaration(pos, combined, K::SET_ACCESSOR.0);
        }
        if self.token() == 136 {
            let mods = combined.clone();
            if let Some(c) = self.try_parse(|p| p.try_parse_constructor(pos, mods)) {
                return c;
            }
        }
        if self.token() >= 79 || self.token() == 10 || self.token() == 8 || self.token() == 41 || self.token() == 22 {
            return self.parse_property_or_method_declaration(pos, combined);
        }
        let name_pos = self.get_node_pos();
        let name = self.arena.alloc(79, name_pos, name_pos);
        self.arena.get_mut(name).set_field("escapedText", FieldValue::Str(String::new()));
        self.parse_property_declaration(pos, combined, name, None)
    }

    fn try_parse_constructor(&mut self, pos: u32, modifiers: Vec<NodeId>) -> Option<NodeId> {
        if self.token() != 136 {
            return None;
        }
        if !self.look_ahead(|p| {
            let t = p.next_token();
            t == 20 || t == 29
        }) {
            return None;
        }
        self.next_token();
        let type_params = self.parse_type_parameters();
        let params = self.parse_parameters_full(0);
        let ty = self.parse_return_type();
        let body = self.parse_function_block_or_semicolon(0);
        let id = self.arena.alloc(K::CONSTRUCTOR.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", ty);
        self.set_node(id, "body", body);
        Some(self.finish(id, pos))
    }

    fn parse_accessor_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>, kind: u16) -> NodeId {
        let name = self.parse_property_name();
        let type_params = self.parse_type_parameters();
        let params = self.parse_parameters_full(0);
        let ty = self.parse_return_type();
        let body = self.parse_function_block_or_semicolon(0);
        let id = self.arena.alloc(kind, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(name));
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", ty);
        self.set_node(id, "body", body);
        self.finish(id, pos)
    }

    fn parse_property_or_method_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        if self.is_index_signature() {
            return self.parse_index_signature_declaration(pos, modifiers);
        }
        let asterisk = self.parse_optional_token(41);
        let name = self.parse_property_name();
        let question = self.parse_optional_token(57);
        if asterisk.is_some() || self.token() == 20 || self.token() == 29 {
            self.parse_class_method_declaration(pos, modifiers, asterisk, name, question)
        } else {
            self.parse_property_declaration(pos, modifiers, name, question)
        }
    }

    fn parse_property_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>, name: NodeId, question: Option<NodeId>) -> NodeId {
        let exclamation = if question.is_none() && !self.scanner.has_preceding_line_break() {
            self.parse_optional_token(53)
        } else {
            None
        };
        let ty = self.parse_type_annotation();
        let saved = self.context_flags;
        self.context_flags &= !(YIELD | AWAIT | DISALLOW_IN);
        let init = self.parse_initializer();
        self.context_flags = saved;
        self.parse_semicolon();
        let id = self.arena.alloc(K::PROPERTY_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(name));
        self.set_node(id, "questionToken", question);
        self.set_node(id, "exclamationToken", exclamation);
        self.set_node(id, "type", ty);
        self.set_node(id, "initializer", init);
        self.finish(id, pos)
    }

    fn parse_class_method_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>, asterisk: Option<NodeId>, name: NodeId, question: Option<NodeId>) -> NodeId {
        let method_name = self.arena.get(name).str_field("escapedText").unwrap_or("").to_string();
        let is_build = method_name == "build" || method_name == "pageTransition";
        let is_builder = self.has_builder_decorator(&modifiers);
        let is_styles = self.has_styles_decorator(&modifiers);
        let saved_ets = self.ets_flags;
        self.set_ets_flag(ETS_BUILD, is_build);
        self.set_ets_flag(ETS_BUILDER, is_builder);
        self.set_ets_flag(ETS_STYLES, is_styles);
        let ui_callback = self.in_build_context() || self.in_builder_context();
        self.set_ets_flag(UI_CALLBACK, ui_callback);
        let in_struct = self.in_struct_context();
        self.set_ets_flag(ETS_COMPONENTS, in_struct && (is_build || is_builder));
        let type_params = if is_styles && !self.styles_type.is_empty() {
            let st = self.styles_type.clone();
            vec![self.virtual_type_parameter(pos, &st)]
        } else {
            self.parse_type_parameters()
        };
        let is_generator = asterisk.is_some();
        let is_async = modifiers.iter().any(|&m| self.arena.get(m).kind == 133);
        let flags = (if is_generator { 1 } else { 0 }) | (if is_async { 2 } else { 0 });
        let params = self.parse_parameters_full(flags);
        let type_start_pos = self.scanner.start_pos as u32;
        let mut ty = self.parse_return_type();
        if ty.is_none() && is_styles && !self.styles_type.is_empty() {
            let st = self.styles_type.clone();
            ty = Some(self.parse_ets_type(type_start_pos, &st));
        }
        let body = self.parse_function_block_or_semicolon(flags);
        self.ets_flags = saved_ets;
        let id = self.arena.alloc(K::METHOD_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "asteriskToken", asterisk);
        self.set_node(id, "name", Some(name));
        self.set_node(id, "questionToken", question);
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_nodes(id, "parameters", params);
        self.set_node(id, "type", ty);
        self.set_node(id, "body", body);
        self.finish(id, pos)
    }

    fn has_builder_decorator(&self, modifiers: &[NodeId]) -> bool {
        for &m in modifiers {
            let node = self.arena.get(m);
            if node.kind != K::DECORATOR.0 {
                continue;
            }
            let Some(expr) = node.node_field("expression") else {
                continue;
            };
            let text = self.arena.get(expr).str_field("escapedText").unwrap_or("");
            if text == "Builder" || text == "LocalBuilder" {
                return true;
            }
        }
        false
    }

    fn has_styles_decorator(&self, modifiers: &[NodeId]) -> bool {
        for &m in modifiers {
            let node = self.arena.get(m);
            if node.kind != K::DECORATOR.0 {
                continue;
            }
            let Some(expr) = node.node_field("expression") else {
                continue;
            };
            if self.arena.get(expr).str_field("escapedText") == Some("Styles") {
                return true;
            }
        }
        false
    }

    fn get_extend_type(&self, modifiers: &[NodeId]) -> Option<String> {
        for &m in modifiers {
            let node = self.arena.get(m);
            if node.kind != K::DECORATOR.0 {
                continue;
            }
            let expr = match node.node_field("expression") {
                Some(e) => e,
                None => continue,
            };
            let en = self.arena.get(expr);
            if en.kind != K::CALL_EXPRESSION.0 {
                continue;
            }
            let callee = match en.node_field("expression") {
                Some(c) => c,
                None => continue,
            };
            let callee_text = self.arena.get(callee).str_field("escapedText").unwrap_or("");
            if callee_text != "Extend" && callee_text != "AnimatableExtend" {
                continue;
            }
            let args = en.nodes_field("arguments");
            let Some(&arg0) = args.first() else {
                continue;
            };
            let comp_name = self.arena.get(arg0).str_field("escapedText").unwrap_or("");
            if let Some((_, ty)) = self.extend_components.iter().find(|(n, _)| n == comp_name) {
                return Some(ty.clone());
            }
        }
        None
    }

    fn virtual_type_parameter(&mut self, pos: u32, name: &str) -> NodeId {
        let ident = self.arena.alloc(79, pos, pos);
        self.arena.get_mut(ident).set_field("escapedText", FieldValue::Str(name.to_string()));
        self.finish_virtual(ident, pos, pos);
        let tp = self.arena.alloc(K::TYPE_PARAMETER.0, pos, pos);
        self.set_node(tp, "name", Some(ident));
        self.finish_virtual(tp, pos, pos)
    }

    fn is_ets_component_token(&self) -> bool {
        if !self.in_ets_components_context() || self.in_ets_flag(NO_ETS_COMPONENT) {
            return false;
        }
        let text = self.scanner.get_token_text();
        self.components.contains(&text)
    }

    fn parse_ets_component_expression(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let name = self.parse_identifier();
        let arguments = self.parse_argument_list();
        let body = if self.token() == 18 { Some(self.parse_function_block(0)) } else { None };
        let id = self.arena.alloc(K::ETS_COMPONENT_EXPRESSION.0, pos, pos);
        self.set_node(id, "expression", Some(name));
        self.set_nodes(id, "arguments", arguments);
        self.set_node(id, "body", body);
        if let Some(body_id) = body {
            let (bpos, bend) = {
                let b = self.arena.get(body_id);
                (b.pos, b.end)
            };
            let arrow = self.arena.alloc(219, bpos, bend);
            self.set_node(arrow, "body", Some(body_id));
            self.set_node(id, "builder", Some(arrow));
        }
        self.finish(id, pos)
    }

    fn parse_interface_declaration(&mut self, pos: u32, decorators: Vec<NodeId>, modifiers: Vec<NodeId>) -> NodeId {
        self.parse_expected(119);
        let name = self.parse_identifier();
        let type_params = self.parse_type_parameters();
        let heritage = self.parse_heritage_clauses();
        let members = self.parse_object_type_members();
        let id = self.arena.alloc(K::INTERFACE_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        if !decorators.is_empty() {
            self.set_nodes(id, "illegalDecorators", decorators);
        }
        self.set_node(id, "name", Some(name));
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        if !heritage.is_empty() {
            self.set_nodes(id, "heritageClauses", heritage);
        }
        self.set_nodes(id, "members", members);
        self.finish(id, pos)
    }

    fn parse_type_alias_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        self.parse_expected(155);
        let name = self.parse_identifier();
        let type_params = self.parse_type_parameters();
        self.parse_expected(63);
        let ty = self.parse_type();
        self.parse_semicolon();
        let id = self.arena.alloc(K::TYPE_ALIAS_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(name));
        if !type_params.is_empty() {
            self.set_nodes(id, "typeParameters", type_params);
        }
        self.set_node(id, "type", Some(ty));
        self.finish(id, pos)
    }

    fn parse_enum_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        self.parse_expected(93);
        let name = self.parse_identifier();
        let id = self.arena.alloc(K::ENUM_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(name));
        self.parse_expected(18);
        let saved = self.context_flags;
        self.context_flags &= !(YIELD | AWAIT);
        let members = self.parse_delimited_list(Parser::parse_enum_member, 19);
        self.context_flags = saved;
        self.set_nodes(id, "members", members);
        self.parse_expected(19);
        self.finish(id, pos)
    }

    fn parse_enum_member(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let name = self.parse_property_name();
        let saved = self.context_flags;
        self.context_flags &= !DISALLOW_IN;
        let init = self.parse_initializer();
        self.context_flags = saved;
        let id = self.arena.alloc(K::ENUM_MEMBER.0, pos, pos);
        self.set_node(id, "name", Some(name));
        self.set_node(id, "initializer", init);
        self.finish(id, pos)
    }

    fn parse_module_declaration(&mut self, pos: u32, modifiers: Vec<NodeId>) -> NodeId {
        let flags = if self.token() == 144 { 16u32 } else { 0 };
        self.next_token();
        let mut segments = vec![self.parse_identifier()];
        while self.token() == 24 {
            self.next_token();
            segments.push(self.parse_identifier());
        }
        let mut body = self.parse_module_block();
        for segment in segments.iter().skip(1).rev() {
            let segment_pos = self.arena.get(*segment).pos;
            let inner = self.arena.alloc(K::MODULE_DECLARATION.0, segment_pos, segment_pos);
            self.set_node(inner, "name", Some(*segment));
            self.set_node(inner, "body", Some(body));
            body = self.finish(inner, segment_pos);
        }
        let id = self.arena.alloc(K::MODULE_DECLARATION.0, pos, pos);
        if !modifiers.is_empty() {
            self.set_nodes(id, "modifiers", modifiers);
        }
        self.set_node(id, "name", Some(segments[0]));
        self.set_node(id, "body", Some(body));
        let n = self.arena.get_mut(id);
        n.flags |= flags;
        self.finish(id, pos)
    }

    fn parse_module_block(&mut self) -> NodeId {
        let pos = self.get_node_pos();
        let id = self.alloc(K::MODULE_BLOCK.0);
        self.parse_expected(18);
        let statements = self.parse_statement_list();
        self.set_nodes(id, "statements", statements);
        self.parse_expected(19);
        self.finish(id, pos)
    }
}

fn combine_decorators_modifiers(decorators: &[NodeId], modifiers: &[NodeId]) -> Vec<NodeId> {
    let mut out = Vec::with_capacity(decorators.len() + modifiers.len());
    out.extend_from_slice(decorators);
    out.extend_from_slice(modifiers);
    out
}

fn is_modifier_kind(t: u16) -> bool {
    matches!(t, 127 | 128 | 133 | 86 | 137 | 89 | 94 | 102 | 124 | 122 | 123 | 147 | 125 | 146 | 163)
}

fn is_literal_property_name(t: u16) -> bool {
    t >= 79 || t == 10 || t == 8
}

fn is_start_of_expression(t: u16) -> bool {
    matches!(
        t,
        8 | 9 | 10 | 14 | 15 | 20 | 22 | 18 | 99 | 84 | 104 | 43 | 68 | 133 | 126 | 134 | 90 | 113 | 115 | 39 | 40 | 54 | 53 | 45 | 46 | 29 | 109 | 107 | 105 | 111 | 96 | 80
    ) || t >= 79
}

fn is_start_of_type_token(t: u16) -> bool {
    matches!(
        t,
        8 | 9 | 10 | 14 | 15 | 20 | 22 | 18 | 101 | 113 | 109 | 105 | 111 | 96 | 132 | 135 | 149 | 153 | 154 | 162 | 159 | 145 | 115 | 157 | 110 | 142 | 158 | 147 | 139 | 29 | 40 | 130
    ) || t >= 79
}

fn is_assignment_operator(t: u16) -> bool {
    (63..=78).contains(&t)
}

fn is_left_hand_side(kind: u16) -> bool {
    matches!(
        kind,
        211 | 212
            | 213
            | 214
            | 215
            | 234
            | 79
            | 80
            | 107
            | 109
            | 217
            | 209
            | 210
            | 236
            | 235
            | 239
            | 229
            | 218
            | 219
            | 232
            | 220
            | 8
            | 9
            | 10
            | 14
            | 13
            | 105
            | 111
            | 96
            | 225
            | 226
            | 221
            | 222
            | 223
            | 224
            | 230
    )
}

fn is_update_expression(t: u16, language_variant: u32) -> bool {
    match t {
        39 | 40 | 54 | 53 | 90 | 113 | 115 | 134 => false,
        29 => language_variant == 1,
        _ => true,
    }
}

fn binary_precedence(t: u16) -> u8 {
    match t {
        60 => 4,
        56 => 5,
        55 => 6,
        51 => 7,
        52 => 8,
        50 => 9,
        34..=37 => 10,
        29 | 31 | 32 | 33 | 103 | 102 | 129 | 151 => 11,
        47..=49 => 12,
        39 | 40 => 13,
        41 | 43 | 44 => 14,
        42 => 15,
        _ => 0,
    }
}

pub fn parse(file_name: &str, text: &str, language_version: u32, script_kind: u32) -> (Arena, NodeId) {
    parse_with_full_options_result(file_name, text, language_version, script_kind, EtsOptions::default()).into_parts()
}

pub fn parse_with_options(file_name: &str, text: &str, language_version: u32, script_kind: u32, components: Vec<String>, custom_component: String) -> (Arena, NodeId) {
    parse_with_options_result(file_name, text, language_version, script_kind, components, custom_component).into_parts()
}

pub fn parse_with_options_result(file_name: &str, text: &str, language_version: u32, script_kind: u32, components: Vec<String>, custom_component: String) -> ParseResult {
    parse_with_full_options_result(
        file_name,
        text,
        language_version,
        script_kind,
        EtsOptions {
            components,
            custom_component,
            ..EtsOptions::default()
        },
    )
}

#[derive(Clone, Debug, Default)]
pub struct EtsOptions {
    pub components: Vec<String>,
    pub custom_component: String,
    pub styles_type: String,
    pub extend_components: Vec<(String, String)>,
}

pub fn parse_with_full_options_result(file_name: &str, text: &str, language_version: u32, script_kind: u32, ets_options: EtsOptions) -> ParseResult {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut parser = Parser::new(file_name, utf16, language_version, script_kind);
    parser.set_ets_options(ets_options.components, ets_options.custom_component);
    parser.set_ets_styles_extend(ets_options.styles_type, ets_options.extend_components);
    let root = parser.parse_source_file();
    parser.arena.fixup_parent_references(root);
    let diagnostics = parser.diagnostics();
    ParseResult {
        arena: parser.arena,
        root,
        diagnostics,
    }
}

pub fn parse_with_full_options(file_name: &str, text: &str, language_version: u32, script_kind: u32, ets_options: EtsOptions) -> (Arena, NodeId) {
    parse_with_full_options_result(file_name, text, language_version, script_kind, ets_options).into_parts()
}

pub fn serialize_node_text(arena: &Arena, id: NodeId, text: &[u16]) -> String {
    let node = arena.get(id);
    let start = skip_trivia(text, node.pos as usize, false, false, false);
    substring(text, start, node.end as usize)
}
