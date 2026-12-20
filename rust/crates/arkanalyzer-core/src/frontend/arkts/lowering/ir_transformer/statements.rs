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

use super::DUMMY_CONDITIONAL_OPERATOR_END_STMT;
use super::DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT;
use super::DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT;
use super::DUMMY_LOOP_INITIALIZER_STMT;
use super::IrTransformer;
use super::builders::should_generate_extra_assign_stmt;
use crate::base::ir::AliasTypeDefineData;
use crate::base::ir::BinopExprData;
use crate::base::ir::FieldRefData;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::position::FullPosition;
use crate::frontend::arkts::builder::AstView;
use crate::frontend::arkts::builder::CallableOptions;
use crate::frontend::arkts::builder::ClassTarget;
use crate::frontend::arkts::lowering::value_transformer::ValueAndStmts;
use crate::frontend::arkts::lowering::value_transformer::more_than_one_address;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use crate::registry::type_ids::builtin_class_signature;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

#[derive(Clone, Copy)]
struct RangeForSource<'a> {
    ast: &'a Arena,
    node: NodeId,
    text: &'a [u16],
}

struct RangeForIteration {
    iterable_value: crate::base::ir::ValueId,
    iterator_result_local: crate::base::ir::ValueId,
    iterator_result_positions: Vec<FullPosition>,
    iterator_result_sig: crate::model::ark_signature::ClassSignature,
    generic_t: u32,
}

struct RangeForValueTypes {
    value_class_sig_id: i32,
    value_temp_sig_id: Option<u32>,
    value_type_id: u32,
}

impl IrTransformer {
    pub fn ts_node_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let kind = ast.get(node).kind;
        let stmts = match kind {
            245 => self.expression_statement_to_stmts(arena, reg, ast, node, text),
            242 => self.block_to_stmts(arena, reg, ast, node, text),
            254 => self.return_statement_to_stmts(arena, reg, ast, node, text),
            258 => self.throw_statement_to_stmts(arena, reg, ast, node, text),
            244 => {
                let decl_list = ast.get(node).node_field("declarationList").unwrap();
                self.vt.variable_declaration_list_to_value_and_stmts(arena, reg, ast, decl_list, text).stmts
            }
            262 => self.vt.variable_declaration_list_to_value_and_stmts(arena, reg, ast, node, text).stmts,
            268 => self.type_alias_declaration_to_stmts(arena, reg, ast, node, text),
            246 => self.if_statement_to_stmts(arena, reg, ast, node, text),
            248 => self.while_statement_to_stmts(arena, reg, ast, node, text),
            249 => self.for_statement_to_stmts(arena, reg, ast, node, text),
            247 => self.do_statement_to_stmts(arena, reg, ast, node, text),
            250 | 251 => self.range_for_statement_to_stmts(arena, reg, ast, node, text),
            301 => self.catch_clause_to_stmts(arena, reg, ast, node, text),
            168 => self.parameter_to_stmts(arena, reg, ast, node, text),
            263 => {
                self.function_declaration_to_stmts(arena, reg, ast, node, text);
                Vec::new()
            }
            264 => {
                self.class_declaration_to_stmts(arena, reg, ast, node, text);
                Vec::new()
            }
            280 => self.export_assignment_to_stmts(arena, reg, ast, node, text),
            _ => Vec::new(),
        };
        if !stmts.is_empty() && !self.vt.line_starts.is_empty() {
            let pos = crate::frontend::arkts::builder::method_builder::full_position_from_node(ast, node, text, &self.vt.line_starts);
            set_missing_origin_positions(arena, &stmts, pos);
        }
        stmts
    }

    fn function_declaration_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) {
        let decl_method_name = self.vt.declaring_method_name.clone();
        if decl_method_name.as_deref() == Some(crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME) {
            return;
        }
        let mut cls = match self.vt.declaring_class.take() {
            Some(c) => c,
            None => return,
        };
        let this_type_id = match arena.value(self.vt.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let outer_method_sig_id = self.vt.declaring_method_sig_id;
        let builder_flag = self.vt.builder_context_flag;
        let (method, body_cfg, _globals, nested, nested_classes) = crate::frontend::arkts::builder::ark_method_builder::build_callable_method(
            reg,
            arena,
            AstView { ast, text },
            node,
            ClassTarget { cls: &mut cls, this_type_id },
            CallableOptions {
                declaring_method_name: decl_method_name.as_deref(),
                outer_method_sig_id,
                builder_flag,
            },
        );
        self.vt.declaring_class = Some(cls);
        let body_cfg = body_cfg.unwrap_or_else(crate::graph::cfg::Cfg::new);
        self.vt.pending_nested.extend(nested);
        self.vt.pending_nested.push((method, body_cfg));
        self.vt.pending_nested_classes.extend(nested_classes);
    }

    fn class_declaration_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) {
        self.register_local_class(arena, reg, ast, node, text);
    }

    pub fn collect_nested_function_names(&mut self, ast: &Arena, root: NodeId) {
        let mut stack: Vec<NodeId> = ast.children(root);
        while let Some(node) = stack.pop() {
            ast.for_each_child(node, |child| stack.push(child));
            if ast.get(node).kind != 263 {
                continue;
            }
            if let Some(name) = ast.get(node).node_field("name").and_then(|name| ast.get(name).str_field("escapedText")) {
                self.vt.nested_function_names.insert(name.to_string());
            }
        }
    }

    pub fn pre_register_local_classes(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, root: NodeId, text: &[u16]) {
        let mut stack: Vec<NodeId> = ast.children(root);
        while let Some(node) = stack.pop() {
            let kind = ast.get(node).kind;
            if kind == 264 {
                self.register_local_class(arena, reg, ast, node, text);
                continue;
            }
            if matches!(kind, 174 | 219 | 218) {
                continue;
            }
            ast.for_each_child(node, |child| stack.push(child));
        }
    }

    fn register_local_class(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) {
        let decl_method_name = self.vt.declaring_method_name.clone();
        if decl_method_name.as_deref() == Some(crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME) {
            return;
        }
        let (file_id, ns_id, decl_class_name) = match self.vt.declaring_class.as_ref() {
            Some(c) => (c.get_declaring_file_id(), c.get_declaring_namespace_sig_id(), c.get_name(reg)),
            None => return,
        };
        let bare_name = ast
            .get(node)
            .node_field("name")
            .map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())
            .unwrap_or_default();
        if bare_name.is_empty() {
            return;
        }
        let class_name = format!(
            "{}{}{}{}{}",
            bare_name,
            crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER,
            decl_class_name,
            crate::base::names::synthetic::NESTED_CLASS_METHOD_DELIMITER,
            decl_method_name.unwrap_or_default()
        );
        if self.vt.pending_nested_classes.iter().any(|(existing, _)| existing.get_name(reg) == class_name) {
            return;
        }
        let mut cls = crate::model::ark_class::ArkClass::new(file_id, ns_id);
        let class_sig = crate::model::ark_signature::ClassSignature::new(&class_name, file_id, ns_id);
        cls.set_signature(reg, &class_sig);
        let this_type_id = reg.class_type_id(&class_sig, None);
        reg.register_class(cls.get_class_sig_id(), cls.clone());
        let mut local_cfgs: Vec<crate::graph::cfg::Cfg> = Vec::new();
        crate::frontend::arkts::builder::ark_class_builder::build_normal_ark_class(reg, arena, &mut local_cfgs, AstView { ast, text }, node, ClassTarget { cls: &mut cls, this_type_id });
        reg.register_class(cls.get_class_sig_id(), cls.clone());
        self.vt.pending_nested_classes.push((cls, local_cfgs));
    }

    fn export_assignment_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let expr = match ast.get(node).node_field("expression") {
            Some(e) => e,
            None => return Vec::new(),
        };
        let expr_kind = ast.get(expr).kind;
        if expr_kind != 214 && expr_kind != 210 {
            return Vec::new();
        }
        let r = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
        let mut stmts = r.stmts;
        let default_local = self.vt.add_new_local(arena, "default", reg.unknown_type_id());
        let mut positions = r.positions.clone();
        positions.extend(r.positions.iter().copied());
        let assign_stmt = arena.add_stmt(StmtKind::Assign { left: default_local, right: r.value });
        arena.set_stmt_operand_original_positions(assign_stmt, &positions);
        stmts.push(assign_stmt);
        stmts
    }

    fn catch_clause_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        if let Some(var_decl) = ast.get(node).node_field("variableDeclaration") {
            let name_node = ast.get(var_decl).node_field("name").unwrap();
            if ast.get(name_node).kind == 79 {
                let var_name = ast.get(name_node).str_field("escapedText").unwrap_or("");
                let catch_value = self.vt.add_new_local(arena, var_name, reg.unknown_type_id());
                let caught_ref = arena.add_value(ValueData::CaughtExceptionRef { type_id: reg.unknown_type_id() });
                let catch_position = self.vt.node_position(ast, name_node, text);
                let assign_stmt = arena.add_stmt(StmtKind::Assign { left: catch_value, right: caught_ref });
                arena.set_stmt_operand_original_positions(assign_stmt, &[catch_position]);
                stmts.push(assign_stmt);
            } else {
                panic!("catch binding-pattern destructuring deferred");
            }
        }
        stmts
    }

    fn parameter_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let n = ast.get(node);
        let initializer = match n.node_field("initializer") {
            Some(i) => i,
            None => return Vec::new(),
        };
        if !n.nodes_field("modifiers").is_empty()
            && let Some(sig_id) = self.vt.declaring_method_sig_id
            && let Some(sig) = reg.method_sig_canonicalizer.get(sig_id as usize)
            && sig.method_sub_signature.method_name == crate::base::names::source::CONSTRUCTOR_NAME
        {
            return Vec::new();
        }
        let name_node = match n.node_field("name") {
            Some(nm) => nm,
            None => return Vec::new(),
        };
        if ast.get(name_node).kind != 79 {
            return Vec::new();
        }
        let param_name = ast.get(name_node).str_field("escapedText").unwrap_or("");
        let param_local = match self.vt.locals.get(param_name) {
            Some(&l) => l,
            None => return Vec::new(),
        };
        let init_result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, initializer, text);
        let idx = self.vt.conditional_operator_no;
        self.vt.conditional_operator_no += 1;
        let undefined = self.vt.undefined_const(arena, reg);
        let binop = BinopExprData::new(param_local, undefined, reg.unknown_type_id(), crate::base::operators::BinaryOperator::Equality);
        let cond = arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) });
        let mut stmts = Vec::new();
        let if_stmt = arena.add_stmt(StmtKind::If { condition_expr: cond });
        arena.set_stmt_operand_original_positions(if_stmt, &[FullPosition::DEFAULT, FullPosition::DEFAULT]);
        stmts.push(if_stmt);
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT, idx)));
        stmts.extend(init_result.stmts);
        let mut assign_positions = vec![FullPosition::DEFAULT];
        assign_positions.extend(init_result.positions.iter().copied());
        let assign_stmt = arena.add_stmt(StmtKind::Assign {
            left: param_local,
            right: init_result.value,
        });
        arena.set_stmt_operand_original_positions(assign_stmt, &assign_positions);
        stmts.push(assign_stmt);
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT, idx)));
        stmts.push(arena.add_dummy_stmt(&format!("{}{}", DUMMY_CONDITIONAL_OPERATOR_END_STMT, idx)));
        stmts
    }

    fn do_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let condition = ast.get(node).node_field("expression").unwrap();
        self.process_logical_binary_expr_to_stmts(arena, reg, ast, condition, text)
    }

    fn for_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let n = ast.get(node);
        let mut stmts = Vec::new();
        if let Some(initializer) = n.node_field("initializer") {
            let r = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, initializer, text);
            stmts.extend(r.stmts);
        }
        stmts.push(arena.add_dummy_stmt(DUMMY_LOOP_INITIALIZER_STMT));
        if let Some(condition) = n.node_field("condition") {
            stmts.extend(self.process_logical_binary_expr_to_stmts(arena, reg, ast, condition, text));
        } else {
            let true_const = arena.add_bool_constant(true, reg.boolean_type_id());
            let binop = BinopExprData::new(true_const, true_const, reg.unknown_type_id(), crate::base::operators::BinaryOperator::Equality);
            let cond = arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) });
            stmts.push(arena.add_stmt(StmtKind::If { condition_expr: cond }));
        }
        if let Some(incrementor) = n.node_field("incrementor") {
            let r = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, incrementor, text);
            stmts.extend(r.stmts);
        }
        stmts
    }

    fn range_for_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        let source = RangeForSource { ast, node, text };
        let Some(iteration) = self.range_for_setup_iteration(arena, reg, source, &mut stmts) else {
            return stmts;
        };
        let value_types = self.range_for_done_condition(arena, reg, &iteration, &mut stmts);
        let (cast_expr, cast_positions) = self.range_for_value_cast(arena, reg, &iteration, &value_types, &mut stmts);
        self.range_for_initializer_assignment(arena, reg, source, &mut stmts, cast_expr, &cast_positions);
        stmts
    }

    fn range_for_setup_iteration(&mut self, arena: &mut IrArena, reg: &mut Registry, source: RangeForSource<'_>, stmts: &mut Vec<StmtId>) -> Option<RangeForIteration> {
        let ast = source.ast;
        let node = source.node;
        let text = source.text;
        let expression = ast.get(node).node_field("expression").unwrap();
        let iterable_result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(iterable_result.stmts);
        let mut iterable_value = iterable_result.value;
        let mut iterable_positions = iterable_result.positions;
        if !matches!(arena.value(iterable_value), ValueData::Local(_)) {
            let (v, p) = self.vt.generate_assign_stmt_for_value_into(arena, iterable_value, &iterable_positions, stmts);
            iterable_value = v;
            iterable_positions = p;
        }

        let generic_t = reg.generic_type_id("T", None, None, 0);
        let iterator_sig = builtin_class_signature("IterableIterator");
        let iterator_class_type_id = reg.class_type_id(&iterator_sig, Some(vec![generic_t]));
        let iterator_sub = MethodSubSignature::new("Symbol.iterator", Vec::new(), iterator_class_type_id, false);
        let iterator_msig = MethodSignature::new(0, iterator_sub, None);
        let (iterator_sig_id, iterator_temp_id) = reg.route_method_signature(&iterator_msig);
        let empty_args = arena.intern_invoke_args(&[]);
        let iterator_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: iterable_value,
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: iterator_sig_id,
                temp_method_sig_id: iterator_temp_id,
                args: empty_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let mut iterator_invoke_positions = vec![iterable_positions[0]];
        iterator_invoke_positions.extend(iterable_positions.iter().copied());
        let (iterator_local, iterator_positions) = self.vt.generate_assign_stmt_for_value_into(arena, iterator_invoke, &iterator_invoke_positions, stmts);
        if let ValueData::Local(l) = arena.value_mut(iterator_local) {
            l.type_id = iterator_class_type_id;
        }

        let mut iterator_result_sig = builtin_class_signature("IteratorResult");
        if let Some(crate::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, "IteratorReturnResult") {
            if let Some(signature) = reg.class_sig_canonicalizer.get(class_id as usize) {
                iterator_result_sig.declaring_file_sig_id = signature.declaring_file_sig_id;
                iterator_result_sig.declaring_namespace_sig_id = signature.declaring_namespace_sig_id;
            }
        }
        let mut iterator_result_class_type_id = reg.class_type_id(&iterator_result_sig, Some(vec![generic_t]));
        let iterator_class_sig = match crate::sdk::get_sdk_global(reg, "Iterator") {
            Some(crate::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize).unwrap_or_else(|| builtin_class_signature("Iterator")),
            _ => builtin_class_signature("Iterator"),
        };
        let (iterator_class_id, iterator_class_temp_id) = reg.route_class_signature(&iterator_class_sig);
        let next_sub = MethodSubSignature::new("next", Vec::new(), iterator_result_class_type_id, false);
        let mut next_msig = MethodSignature::new(iterator_class_id, next_sub, iterator_class_temp_id);
        if let Some(class) = reg.class_sig_canonicalizer.get_model(iterator_class_id as usize)
            && let Some(method) = class.get_method_with_name(reg, "next")
            && let Some(signature) = method.get_signature(reg).cloned()
        {
            iterator_result_class_type_id = signature.method_sub_signature.return_type_id;
            next_msig = signature;
        }
        let (next_sig_id, next_temp_id) = reg.route_method_signature(&next_msig);
        let next_method_name = arena.intern_shared("next");
        let next_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: iterator_local,
            invoke: Box::new(InvokeExprData {
                signature: Some(SharedMethodSignature::new(next_msig.clone())),
                method_name: Some(next_method_name),
                method_sig_id: next_sig_id,
                temp_method_sig_id: next_temp_id,
                args: empty_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let mut next_invoke_positions = vec![iterator_positions[0]];
        next_invoke_positions.extend(iterator_positions.iter().copied());
        let (iterator_result_local, iterator_result_positions) = self.vt.generate_assign_stmt_for_value_into(arena, next_invoke, &next_invoke_positions, stmts);
        if let ValueData::Local(l) = arena.value_mut(iterator_result_local) {
            l.type_id = iterator_result_class_type_id;
        }
        Some(RangeForIteration {
            iterable_value,
            iterator_result_local,
            iterator_result_positions,
            iterator_result_sig,
            generic_t,
        })
    }

    fn range_for_done_condition(&mut self, arena: &mut IrArena, reg: &mut Registry, iteration: &RangeForIteration, stmts: &mut Vec<StmtId>) -> RangeForValueTypes {
        let iterable_value = iteration.iterable_value;
        let iterator_result_sig = iteration.iterator_result_sig.clone();
        let generic_t = iteration.generic_t;
        let iterator_result_local = iteration.iterator_result_local;
        let iterator_result_positions = &iteration.iterator_result_positions;
        let iterable_type_id = match arena.value(iterable_value) {
            ValueData::Local(local) => local.type_id,
            _ => generic_t,
        };
        let iterable_is_array = matches!(reg.type_canonicalizer.get(iterable_type_id), Some(crate::base::r#type::TypeData::Array { .. }));
        let (ir_class_sig_id, ir_temp_sig_id) = reg.route_class_signature(&iterator_result_sig);
        let done_target = if iterable_is_array { "IteratorReturnResult" } else { "IteratorYieldResult" };
        let (done_class_sig_id, done_temp_sig_id) = match crate::sdk::get_sdk_global(reg, done_target) {
            Some(crate::registry::SdkGlobal::Class(class_id)) => reg.route_class_signature(&reg.class_sig_canonicalizer.get(class_id as usize).unwrap_or_else(|| iterator_result_sig.clone())),
            _ => (ir_class_sig_id, ir_temp_sig_id),
        };
        let (value_class_sig_id, value_temp_sig_id) = match crate::sdk::get_sdk_global(reg, "IteratorYieldResult") {
            Some(crate::registry::SdkGlobal::Class(class_id)) => reg.route_class_signature(&reg.class_sig_canonicalizer.get(class_id as usize).unwrap_or_else(|| iterator_result_sig.clone())),
            _ => (ir_class_sig_id, ir_temp_sig_id),
        };
        let value_type_id = match reg.type_canonicalizer.get(iterable_type_id) {
            Some(crate::base::r#type::TypeData::Array { base_type_id, .. }) => base_type_id,
            _ => generic_t,
        };
        let boolean_type_id = reg.boolean_type_id();
        let done_field_sig = FieldSignature::new_class("done", done_class_sig_id, boolean_type_id, false, done_temp_sig_id);
        let (done_sig_id, done_temp_id) = reg.route_field_signature(&done_field_sig);
        let done_ref = arena.add_value(ValueData::InstanceFieldRef {
            base: iterator_result_local,
            field: FieldRefData::new(done_sig_id, done_temp_id.map(Into::into), None),
        });
        let mut done_ref_positions = vec![iterator_result_positions[0]];
        done_ref_positions.extend(iterator_result_positions.iter().copied());
        let (done_local, done_positions) = self.vt.generate_assign_stmt_for_value_into(arena, done_ref, &done_ref_positions, stmts);
        if let ValueData::Local(l) = arena.value_mut(done_local) {
            l.type_id = boolean_type_id;
        }

        let true_const = arena.add_bool_constant(true, boolean_type_id);
        let binop = BinopExprData::new(done_local, true_const, reg.unknown_type_id(), crate::base::operators::BinaryOperator::Inequality);
        let condition_expr = arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) });
        let mut condition_positions = vec![done_positions[0]];
        condition_positions.extend(done_positions.iter().copied());
        condition_positions.push(FullPosition::DEFAULT);
        let if_stmt = arena.add_stmt(StmtKind::If { condition_expr });
        arena.set_stmt_operand_original_positions(if_stmt, &condition_positions);
        stmts.push(if_stmt);
        RangeForValueTypes {
            value_class_sig_id,
            value_temp_sig_id,
            value_type_id,
        }
    }

    fn range_for_value_cast(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        iteration: &RangeForIteration,
        value_types: &RangeForValueTypes,
        stmts: &mut Vec<StmtId>,
    ) -> (crate::base::ir::ValueId, Vec<FullPosition>) {
        let iterator_result_local = iteration.iterator_result_local;
        let iterator_result_positions = &iteration.iterator_result_positions;
        let value_field_sig = FieldSignature::new_class("value", value_types.value_class_sig_id, value_types.value_type_id, false, value_types.value_temp_sig_id);
        let (value_sig_id, value_temp_id) = reg.route_field_signature(&value_field_sig);
        let value_ref = arena.add_value(ValueData::InstanceFieldRef {
            base: iterator_result_local,
            field: FieldRefData::new(value_sig_id, value_temp_id.map(Into::into), None),
        });
        let mut value_ref_positions = vec![iterator_result_positions[0]];
        value_ref_positions.extend(iterator_result_positions.iter().copied());
        let (yield_local, yield_positions) = self.vt.generate_assign_stmt_for_value_into(arena, value_ref, &value_ref_positions, stmts);

        let cast_type_id = match reg.type_canonicalizer.get(value_types.value_type_id) {
            Some(crate::base::r#type::TypeData::Number | crate::base::r#type::TypeData::String | crate::base::r#type::TypeData::Boolean | crate::base::r#type::TypeData::BigInt) => {
                value_types.value_type_id
            }
            _ => reg.unknown_type_id(),
        };
        let cast_expr = arena.add_value(ValueData::CastExpr {
            op: yield_local,
            type_id: cast_type_id,
        });
        let mut cast_positions = vec![yield_positions[0]];
        cast_positions.extend(yield_positions.iter().copied());
        (cast_expr, cast_positions)
    }

    fn range_for_initializer_assignment(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        source: RangeForSource<'_>,
        stmts: &mut Vec<StmtId>,
        cast_expr: crate::base::ir::ValueId,
        cast_positions: &[FullPosition],
    ) {
        let ast = source.ast;
        let node = source.node;
        let text = source.text;
        let initializer = ast.get(node).node_field("initializer").unwrap();
        if ast.get(initializer).kind != 262 {
            let init_result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, initializer, text);
            stmts.extend(init_result.stmts);
            let mut assign_positions = init_result.positions.clone();
            assign_positions.extend(cast_positions.iter().copied());
            let assign = arena.add_stmt(StmtKind::Assign {
                left: init_result.value,
                right: cast_expr,
            });
            arena.set_stmt_operand_original_positions(assign, &assign_positions);
            stmts.push(assign);
            return;
        }
        let decls = ast.get(initializer).nodes_field("declarations");
        let decl = decls[0];
        let name_node = ast.get(decl).node_field("name").unwrap();
        let name_kind = ast.get(name_node).kind;
        if !matches!(name_kind, 206 | 207 | 209 | 210) {
            let init_result = self.vt.identifier_to_value_and_stmts(arena, reg, ast, name_node, text, true);
            let mut assign_positions = init_result.positions.clone();
            assign_positions.extend(cast_positions.iter().copied());
            let assign = arena.add_stmt(StmtKind::Assign {
                left: init_result.value,
                right: cast_expr,
            });
            arena.set_stmt_operand_original_positions(assign, &assign_positions);
            stmts.push(assign);
            stmts.extend(init_result.stmts);
            return;
        }
        let is_const = ast.get(initializer).flags & 2 != 0;
        let declaration_type_id = match ast.get(decl).node_field("type") {
            Some(t) => self.vt.resolve_type_node(arena, reg, ast, t, text),
            None => reg.unknown_type_id(),
        };
        let init_result = match name_kind {
            207 | 209 => self.vt.array_destructuring_to_value_and_stmts(arena, reg, ast, name_node, text, is_const),
            _ => self.vt.object_destructuring_to_value_and_stmts(arena, reg, ast, name_node, text, is_const),
        };
        if let ValueData::Local(l) = arena.value_mut(init_result.value) {
            l.set_const_flag(is_const);
            l.type_id = declaration_type_id;
        }
        let mut assign_positions = init_result.positions.clone();
        assign_positions.extend(cast_positions.iter().copied());
        let assign = arena.add_stmt(StmtKind::Assign {
            left: init_result.value,
            right: cast_expr,
        });
        arena.set_stmt_operand_original_positions(assign, &assign_positions);
        stmts.push(assign);
        stmts.extend(init_result.stmts);
    }

    pub fn switch_statement_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<ValueAndStmts> {
        let mut result = Vec::new();
        let expr = ast.get(node).node_field("expression").unwrap();
        let mut switch_result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
        if more_than_one_address(arena.value(switch_result.value)) {
            let (v, p) = self
                .vt
                .generate_assign_stmt_for_value_into(arena, switch_result.value, &switch_result.positions, &mut switch_result.stmts);
            switch_result.value = v;
            switch_result.positions = p;
        }
        result.push(switch_result);
        let case_block = ast.get(node).node_field("caseBlock").unwrap();
        let clauses = ast.get(case_block).nodes_field("clauses");
        for clause in clauses {
            if ast.get(clause).kind != 298 {
                continue;
            }
            let case_expr = ast.get(clause).node_field("expression").unwrap();
            let mut case_result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, case_expr, text);
            if more_than_one_address(arena.value(case_result.value)) {
                let (v, p) = self.vt.generate_assign_stmt_for_value_into(arena, case_result.value, &case_result.positions, &mut case_result.stmts);
                case_result.value = v;
                case_result.positions = p;
            }
            result.push(case_result);
        }
        result
    }

    fn while_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        stmts.push(arena.add_dummy_stmt(DUMMY_LOOP_INITIALIZER_STMT));
        let condition = ast.get(node).node_field("expression").unwrap();
        stmts.extend(self.process_logical_binary_expr_to_stmts(arena, reg, ast, condition, text));
        stmts
    }

    fn if_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        if self.vt.in_builder_method {
            return self.vt.builder_stmt_to_stmts(arena, reg, ast, node, text);
        }
        let condition = ast.get(node).node_field("expression").unwrap();
        self.process_logical_binary_expr_to_stmts(arena, reg, ast, condition, text)
    }

    pub(super) fn condition_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let result = self.vt.condition_to_value_and_stmts(arena, reg, ast, node, text);
        let mut stmts = result.stmts;
        let if_stmt = arena.add_stmt(StmtKind::If { condition_expr: result.value });
        arena.set_stmt_operand_original_positions(if_stmt, &result.positions);
        stmts.push(if_stmt);
        stmts
    }

    fn type_alias_declaration_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let alias_name = ast
            .get(node)
            .node_field("name")
            .map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())
            .unwrap_or_default();
        let right_node = match ast.get(node).node_field("type") {
            Some(t) => t,
            None => return Vec::new(),
        };
        let file_id = self.vt.declaring_class.as_ref().map(|c| c.get_declaring_file_id()).unwrap_or(0);
        let ns = self.vt.declaring_class.as_ref().and_then(|c| c.get_declaring_namespace_sig_id());
        let type_params = ast.get(node).nodes_field("typeParameters");
        let base_ctx = crate::frontend::arkts::builder::ts_node2_type::TypeBuildContext::method(&[], &[]).with_declaring(file_id, ns);
        let generic_ids = crate::frontend::arkts::builder::ts_node2_type::build_type_parameters(reg, ast, &type_params, text, &base_ctx);
        let declaring_class_sig_id = self.vt.declaring_class.as_ref().map(|c| c.get_class_sig_id()).unwrap_or(0);
        let mut ctx = crate::frontend::arkts::builder::ts_node2_type::TypeBuildContext::method(&generic_ids, &[])
            .with_declaring(file_id, ns)
            .with_class_sig_id(declaring_class_sig_id)
            .with_alias_map(&self.vt.alias_map)
            .with_object_as_unknown(true);
        if ast.get(right_node).kind == 187 {
            ctx = ctx.with_type_literal_generics(&generic_ids);
        }
        if ast.get(right_node).kind == 186 {
            ctx = ctx.with_type_query_substitute_generics(true);
        }
        // TS parses mapped types as `MappedType` and turns them into an unresolved name that
        // inference settles to `unknown`; the Rust parser sees a type literal whose computed
        // member would otherwise create an extra anonymous class.
        let import_rhs = crate::frontend::arkts::builder::ts_node2_type::import_type_spec(ast, right_node, text);
        // TS's ArkValueTransformer.resolveTypeNode has no ConstructorType arm, so a type-alias
        // RHS `new () => T` falls through to Unknown while `tsNode2Type` keeps the kind name for
        // parameter/field annotations.
        let right_type_id = if crate::frontend::arkts::builder::ark_file_builder::is_mapped_type_literal(ast, right_node) || ast.get(right_node).kind == 185 {
            reg.unknown_type_id()
        } else if let Some(spec) = import_rhs.as_ref() {
            // TS keeps an import-type alias unresolved at build and resolves the import
            // during inference; encode the spec so inference can do the same.
            reg.unclear_reference_type_id(spec, None)
        } else {
            crate::frontend::arkts::builder::ts_node2_type::ts_node2_type(reg, ast, right_node, text, &ctx, None)
        };
        let right_type_id = crate::frontend::arkts::builder::ts_node2_type::normalize_ir_keyword_types(reg, right_type_id);
        let modifiers = crate::frontend::arkts::builder::builder_utils::build_modifiers(ast, node);
        let method_sig_id = self.vt.alias_declaring_method_sig_id.or(self.vt.declaring_method_sig_id).unwrap_or(0);
        let generic_opt = if generic_ids.is_empty() { None } else { Some(generic_ids) };
        let alias_type_id = reg.alias_type_id(method_sig_id, &alias_name, right_type_id, generic_opt, None);
        self.vt.alias_map.insert(alias_name.clone(), alias_type_id);
        let import_rhs = match import_rhs.as_deref() {
            Some(spec) => arena.strings.intern(spec) + 1,
            None => 0,
        };
        let stmt = arena.add_alias_type_define_stmt(AliasTypeDefineData {
            alias_type_id,
            right_type_id,
            modifiers,
            import_rhs,
        });
        let origin = crate::frontend::arkts::builder::method_builder::full_position_from_node(ast, node, text, &self.vt.line_starts);
        arena.stmt_mut(stmt).set_origin_full_position(origin);
        let left_position = ast
            .get(node)
            .node_field("name")
            .map(|name_node| self.vt.node_position(ast, name_node, text))
            .unwrap_or(FullPosition::DEFAULT);
        let right_position = self.vt.node_position(ast, right_node, text);
        arena.set_stmt_operand_original_positions(stmt, &[left_position, right_position]);
        vec![stmt]
    }

    fn block_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        for stmt_node in ast.get(node).nodes_field("statements") {
            stmts.extend(self.ts_node_to_stmts(arena, reg, ast, stmt_node, text));
        }
        stmts
    }

    fn return_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        let return_type_id = match ast.get(node).node_field("expression") {
            Some(expr) => {
                let result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
                stmts.extend(result.stmts);
                let return_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(arena, reg, result.value);
                let (value, positions) = self.vt.handle_expression_value_with_temp_var_if_needed(arena, result.value, result.positions, &mut stmts);
                let return_stmt = arena.add_stmt(StmtKind::Return { op: value });
                arena.set_stmt_operand_original_positions(return_stmt, &positions);
                stmts.push(return_stmt);
                return_type
            }
            None => {
                stmts.push(arena.add_stmt(StmtKind::ReturnVoid));
                reg.void_type_id()
            }
        };
        self.writeback_return_type(reg, return_type_id);
        stmts
    }

    fn writeback_return_type(&self, reg: &mut Registry, return_type_id: u32) {
        if return_type_id == reg.unknown_type_id() {
            return;
        }
        let sig_id = match self.vt.declaring_method_sig_id {
            Some(id) => id,
            None => return,
        };
        let current = reg.method_sig_canonicalizer.get(sig_id as usize).map(|s| s.method_sub_signature.return_type_id);
        if current != Some(reg.unknown_type_id()) {
            return;
        }
        let is_async = reg
            .method_sig_canonicalizer
            .get_model(sig_id as usize)
            .map(|m| m.base.contains_modifier(crate::model::ark_base_model::modifier_type::ASYNC))
            .unwrap_or(false);
        let new_ret = if is_async {
            match crate::sdk::get_sdk_global(reg, crate::base::names::source::PROMISE) {
                Some(crate::registry::SdkGlobal::Class(class_sig_id)) => match reg.class_sig_canonicalizer.get(class_sig_id as usize) {
                    Some(sig) => reg.class_type_id(&sig, Some(vec![return_type_id])),
                    None => reg.unclear_reference_type_id(crate::base::names::source::PROMISE, Some(vec![return_type_id])),
                },
                _ => reg.unclear_reference_type_id(crate::base::names::source::PROMISE, Some(vec![return_type_id])),
            }
        } else {
            return_type_id
        };
        if let Some(s) = reg.method_sig_canonicalizer.get_mut(sig_id as usize) {
            s.method_sub_signature.return_type_id = new_ret;
        }
    }

    fn throw_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let expr = ast.get(node).node_field("expression").unwrap();
        let result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
        let mut stmts = result.stmts;
        let (value, positions) = self.vt.handle_expression_value_with_temp_var_if_needed(arena, result.value, result.positions, &mut stmts);
        let throw_stmt = arena.add_stmt(StmtKind::Throw { op: value });
        arena.set_stmt_operand_original_positions(throw_stmt, &positions);
        stmts.push(throw_stmt);
        stmts
    }

    fn expression_statement_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let expr_node = ast.get(node).node_field("expression").unwrap();
        let result = self.vt.ts_node_to_value_and_stmts(arena, reg, ast, expr_node, text);
        let mut stmts = result.stmts;
        if matches!(
            arena.value(result.value),
            ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. }
        ) {
            let stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: result.value });
            arena.set_stmt_operand_original_positions(stmt, &result.positions);
            stmts.push(stmt);
        } else if should_generate_extra_assign_stmt(ast, expr_node) {
            self.vt.generate_assign_stmt_for_value_into(arena, result.value, &result.positions, &mut stmts);
        }
        self.vt.rewrite_repeat_in_stmts(arena, reg, &mut stmts);
        stmts
    }
}

fn set_missing_origin_positions(arena: &mut IrArena, stmts: &[StmtId], pos: FullPosition) {
    for &stmt in stmts {
        if arena.stmt(stmt).common.get_origin_full_position().is_none() {
            arena.stmt_mut(stmt).common.set_origin_full_position(pos);
        }
    }
}
