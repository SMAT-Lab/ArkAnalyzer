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
use super::lookup::class_exists_in_file;
use super::lookup::find_class_signature_scoped;
use super::lookup::import_file_exists_on_disk;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::position::FullPosition;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

impl ValueTransformer {
    pub(super) fn is_custom_view_call(&self, reg: &Registry, callee_name: &str) -> bool {
        let Some(declaring) = self.declaring_class.as_ref() else {
            return false;
        };
        let file_id = declaring.get_declaring_file_id();
        let candidate_ids: Vec<i32> = if reg.class_sig_name_index.is_empty() {
            (0..reg.class_sig_canonicalizer.size() as i32).collect()
        } else {
            reg.class_sig_name_index.get(callee_name).cloned().unwrap_or_default()
        };
        let in_file = candidate_ids.into_iter().any(|id| {
            reg.class_sig_canonicalizer
                .get_model(id.max(0) as usize)
                .map(|class| class.get_name(reg) == callee_name && class.declaring_file_id == file_id && class.has_component_decorator())
                .unwrap_or(false)
        });
        if in_file {
            return true;
        }
        if let Some(imported) = self.resolve_imported_class(reg, callee_name) {
            return imported.has_component_decorator();
        }
        if !reg.custom_component_map.contains_key(callee_name) {
            return false;
        }
        let Some(file) = reg.file_sig_canonicalizer.get_model(file_id as usize) else {
            return false;
        };
        let Some(from) = file.get_import_info(callee_name).and_then(|info| info.get_from()) else {
            return false;
        };
        import_file_exists_on_disk(reg, file.get_absolute_file_path(), from)
    }

    pub fn ets_component_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expr = n.node_field("expression").unwrap();
        let component_name = ast.get(expr).str_field("escapedText").unwrap_or("").to_string();
        let mut stmts = Vec::new();
        let args = self.parse_arguments(arena, reg, ast, &n.nodes_field("arguments"), text, &mut stmts);
        if crate::frontend::arkts::builder::ark_signature_builder::is_ets_system_component(&component_name) {
            self.generate_system_component_stmt(LoweringEnv { arena, reg, ast, text }, &component_name, args, node, stmts)
        } else {
            self.generate_custom_view_stmt(LoweringEnv { arena, reg, ast, text }, &component_name, args, node, stmts)
        }
    }

    pub(super) fn generate_system_component_stmt(
        &mut self,
        env: LoweringEnv<'_>,
        component_name: &str,
        args: crate::frontend::arkts::lowering::value_transformer::CallArgs,
        node: NodeId,
        mut stmts: Vec<StmtId>,
    ) -> ValueAndStmts {
        let LoweringEnv { arena, reg, ast, text } = env;
        let position = self.node_position(ast, node, text);
        let (create_sig_id, create_temp_id) = Self::component_method_sig(reg, component_name, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION);
        let create_args = arena.intern_invoke_args(&args.arg_values);
        let create_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: create_sig_id,
                temp_method_sig_id: create_temp_id,
                args: create_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: args.spread_flags.clone().map(Box::new),
            }),
        });
        let mut create_positions = vec![position];
        create_positions.extend(args.arg_positions.iter().copied());
        let (component_value, component_positions) = self.generate_assign_stmt_for_value_into(arena, create_invoke, &create_positions, &mut stmts);
        if let Some(body) = ast.get(node).node_field("body") {
            for &stmt_node in &ast.get(body).nodes_field("statements") {
                stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, stmt_node, text));
            }
        }
        let (pop_sig_id, pop_temp_id) = Self::component_method_sig(reg, component_name, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_POP_FUNCTION);
        let pop_args = arena.intern_invoke_args(&[]);
        let pop_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: pop_sig_id,
                temp_method_sig_id: pop_temp_id,
                args: pop_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let pop_stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: pop_invoke });
        arena.set_stmt_operand_original_positions(pop_stmt, &[position]);
        stmts.push(pop_stmt);
        ValueAndStmts {
            value: component_value,
            positions: component_positions,
            stmts,
        }
    }

    pub fn builder_stmt_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        match ast.get(node).kind {
            245 => {
                let expr_node = ast.get(node).node_field("expression").unwrap();
                let result = self.ts_node_to_value_and_stmts(arena, reg, ast, expr_node, text);
                let mut stmts = result.stmts;
                if matches!(
                    arena.value(result.value),
                    ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. }
                ) {
                    let stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: result.value });
                    arena.set_stmt_operand_original_positions(stmt, &result.positions);
                    stmts.push(stmt);
                } else if crate::frontend::arkts::lowering::ir_transformer::should_generate_extra_assign_stmt(ast, expr_node) {
                    self.generate_assign_stmt_for_value_into(arena, result.value, &result.positions, &mut stmts);
                }
                self.rewrite_repeat_in_stmts(arena, reg, &mut stmts);
                stmts
            }
            246 => self.builder_if_to_stmts(arena, reg, ast, node, text),
            242 => {
                let mut stmts = Vec::new();
                for &s in &ast.get(node).nodes_field("statements") {
                    stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, s, text));
                }
                stmts
            }
            254 => {
                let mut stmts = Vec::new();
                match ast.get(node).node_field("expression") {
                    Some(expr) => {
                        let result = self.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
                        stmts.extend(result.stmts);
                        let (value, positions) = self.handle_expression_value_with_temp_var_if_needed(arena, result.value, result.positions, &mut stmts);
                        let stmt = arena.add_stmt(StmtKind::Return { op: value });
                        arena.set_stmt_operand_original_positions(stmt, &positions);
                        stmts.push(stmt);
                    }
                    None => stmts.push(arena.add_stmt(StmtKind::ReturnVoid)),
                }
                stmts
            }
            _ => Vec::new(),
        }
    }

    fn builder_if_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        let condition = ast.get(node).node_field("expression").unwrap();
        stmts.extend(self.builder_logical_expr_to_stmts(arena, reg, ast, condition, text, 0));
        let then_node = ast.get(node).node_field("thenStatement").unwrap();
        stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, then_node, text));
        if let Some(else_node) = ast.get(node).node_field("elseStatement") {
            let else_position = self.node_position(ast, else_node, text);
            stmts.push(self.generate_builder_if_branch(arena, reg, 1, Some(else_position)));
            stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, else_node, text));
        }
        stmts.push(self.generate_component_pop_stmt(arena, reg, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_IF, None));
        stmts
    }

    fn builder_condition_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let result = self.condition_to_value_and_stmts(arena, reg, ast, node, text);
        let mut stmts = result.stmts;
        let (condition_local, condition_positions) = self.generate_assign_stmt_for_value_into(arena, result.value, &result.positions, &mut stmts);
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
        stmts
    }

    fn builder_logical_expr_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], depth: u32) -> Vec<StmtId> {
        let mut expr = node;
        if ast.get(expr).kind == 217 {
            expr = ast.get(expr).node_field("expression").unwrap();
        }
        if ast.get(expr).kind == 227 {
            let op_token = ast.get(expr).node_field("operatorToken").unwrap();
            let op_kind = ast.get(op_token).kind;
            if op_kind == 55 || op_kind == 56 {
                let left = ast.get(expr).node_field("left").unwrap();
                let right = ast.get(expr).node_field("right").unwrap();
                let mut stmts = self.builder_logical_expr_to_stmts(arena, reg, ast, left, text, depth + 1);
                let signal = match op_kind {
                    55 => crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_AND_SIGNAL,
                    _ => crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_OR_SIGNAL,
                };
                stmts.push(arena.add_dummy_stmt(&format!("{}{}", signal, depth)));
                stmts.extend(self.builder_logical_expr_to_stmts(arena, reg, ast, right, text, depth + 1));
                stmts.push(arena.add_dummy_stmt(&format!("{}{}", crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_END, depth)));
                return stmts;
            }
        }
        self.builder_condition_to_stmts(arena, reg, ast, expr, text)
    }

    pub(super) fn generate_custom_view_stmt(
        &mut self,
        env: LoweringEnv<'_>,
        component_name: &str,
        args: crate::frontend::arkts::lowering::value_transformer::CallArgs,
        node: NodeId,
        mut stmts: Vec<StmtId>,
    ) -> ValueAndStmts {
        let LoweringEnv { arena, reg, ast, text } = env;
        let position = self.node_position(ast, node, text);
        let declaring_file_id = self.declaring_class.as_ref().map(|class| class.get_declaring_file_id()).unwrap_or(0);
        let declaring_namespace_id = self.declaring_class.as_ref().and_then(|class| class.get_declaring_namespace_sig_id());
        let class_sig = if let Some(signature) = find_class_signature_scoped(reg, component_name, declaring_file_id, declaring_namespace_id) {
            signature
        } else if let Some(imported) = self.resolve_imported_class(reg, component_name) {
            imported.get_signature(reg).clone()
        } else if class_exists_in_file(reg, declaring_file_id, component_name) {
            crate::model::ark_signature::ClassSignature::new(component_name, declaring_file_id, declaring_namespace_id)
        } else {
            crate::model::ark_signature::ClassSignature::new(component_name, 0, None)
        };
        let (class_sig_id, class_temp_id) = reg.route_class_signature(&class_sig);
        let class_type_id = reg.class_type_id(&class_sig, None);
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id });
        let (new_local, new_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[position], &mut stmts);
        let ctor_sub = MethodSubSignature::new(crate::base::names::source::CONSTRUCTOR_NAME, Vec::new(), reg.unknown_type_id(), false);
        let declared_ctor = reg
            .class_sig_canonicalizer
            .get_model(class_sig_id.max(0) as usize)
            .and_then(|class| class.get_method_with_name(reg, crate::base::names::source::CONSTRUCTOR_NAME))
            .and_then(|method| method.get_signature(reg).cloned());
        let ctor_sig = declared_ctor.unwrap_or_else(|| MethodSignature::new(class_sig_id, ctor_sub, class_temp_id));
        let (ctor_sig_id, ctor_temp_id) = reg.route_method_signature(&ctor_sig);
        let ctor_method_name = arena.intern_shared(crate::base::names::source::CONSTRUCTOR_NAME);
        let ctor_args = arena.intern_invoke_args(&args.arg_values);
        let ctor_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: new_local,
            invoke: Box::new(InvokeExprData {
                signature: Some(SharedMethodSignature::new(ctor_sig.clone())),
                method_name: Some(ctor_method_name),
                method_sig_id: ctor_sig_id,
                temp_method_sig_id: ctor_temp_id,
                args: ctor_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: args.spread_flags.clone().map(Box::new),
            }),
        });
        let mut assign_positions = vec![position, position];
        assign_positions.extend(new_positions.iter().copied());
        assign_positions.extend(args.arg_positions.iter().copied());
        let assign_stmt = arena.add_stmt(StmtKind::Assign { left: new_local, right: ctor_invoke });
        arena.set_stmt_operand_original_positions(assign_stmt, &assign_positions);
        stmts.push(assign_stmt);
        let new_pos = new_positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let mut create_args = vec![new_local];
        let mut create_arg_positions = vec![new_pos];
        if let Some(builder_node) = ast.get(node).node_field("builder") {
            let builder_result = self.callable_node_to_value_and_stmts(arena, reg, ast, builder_node, text);
            create_args.push(builder_result.value);
            create_arg_positions.push(builder_result.positions.first().copied().unwrap_or(FullPosition::DEFAULT));
        }
        let (view_value, view_positions, create_stmts) = self.generate_component_creation_stmts_full(
            arena,
            reg,
            crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_CUSTOMVIEW,
            &create_args,
            &create_arg_positions,
            position,
        );
        stmts.extend(create_stmts);
        stmts.push(self.generate_component_pop_stmt(arena, reg, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_CUSTOMVIEW, Some(position)));
        ValueAndStmts {
            value: view_value,
            positions: view_positions,
            stmts,
        }
    }

    fn generate_component_creation_stmts_full(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        component_name: &str,
        args: &[ValueId],
        arg_positions: &[FullPosition],
        position: FullPosition,
    ) -> (ValueId, Vec<FullPosition>, Vec<StmtId>) {
        let (create_sig_id, create_temp_id) = Self::component_method_sig(reg, component_name, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION);
        let create_args = arena.intern_invoke_args(args);
        let create_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: create_sig_id,
                temp_method_sig_id: create_temp_id,
                args: create_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let mut positions = vec![position];
        positions.extend(arg_positions.iter().copied());
        let mut stmts = Vec::new();
        let (value, value_positions) = self.generate_assign_stmt_for_value_into(arena, create_invoke, &positions, &mut stmts);
        (value, value_positions, stmts)
    }

    pub(super) fn generate_component_creation_stmts(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        component_name: &str,
        args: &[ValueId],
        arg_positions: &[FullPosition],
        position: FullPosition,
    ) -> (ValueId, Vec<StmtId>) {
        let (create_sig_id, create_temp_id) = Self::component_method_sig(reg, component_name, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION);
        let create_args = arena.intern_invoke_args(args);
        let create_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: create_sig_id,
                temp_method_sig_id: create_temp_id,
                args: create_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let mut positions = vec![position];
        positions.extend(arg_positions.iter().copied());
        let mut stmts = Vec::new();
        let (value, _) = self.generate_assign_stmt_for_value_into(arena, create_invoke, &positions, &mut stmts);
        (value, stmts)
    }

    pub(super) fn generate_builder_if_branch(&mut self, arena: &mut IrArena, reg: &mut Registry, index: u32, position: Option<FullPosition>) -> StmtId {
        let (branch_sig_id, branch_temp_id) = Self::component_method_sig(
            reg,
            crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_IF,
            crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_BRANCH_FUNCTION,
        );
        let index_const = arena.add_constant(&index.to_string(), reg.number_type_id());
        let branch_args = arena.intern_invoke_args(&[index_const]);
        let branch_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: branch_sig_id,
                temp_method_sig_id: branch_temp_id,
                args: branch_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: branch_invoke });
        let position = position.unwrap_or(FullPosition::DEFAULT);
        arena.set_stmt_operand_original_positions(stmt, &[position, FullPosition::DEFAULT]);
        stmt
    }

    pub(super) fn generate_component_pop_stmt(&mut self, arena: &mut IrArena, reg: &mut Registry, component_name: &str, position: Option<FullPosition>) -> StmtId {
        let (pop_sig_id, pop_temp_id) = Self::component_method_sig(reg, component_name, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_POP_FUNCTION);
        let pop_args = arena.intern_invoke_args(&[]);
        let pop_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: Box::new(InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: pop_sig_id,
                temp_method_sig_id: pop_temp_id,
                args: pop_args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: pop_invoke });
        if let Some(position) = position {
            arena.set_stmt_operand_original_positions(stmt, &[position]);
        }
        stmt
    }

    pub fn rewrite_repeat_in_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, stmts: &mut Vec<StmtId>) {
        let mut has_repeat = false;
        let snapshot: Vec<StmtId> = stmts.clone();
        for &s in &snapshot {
            if let StmtKind::Assign { left, right } = arena.stmt(s).kind
                && let ValueData::StaticInvokeExpr { invoke } = arena.value(right)
                && Self::invoke_method_name(reg, invoke).as_deref() == Some(crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_REPEAT)
            {
                let (create_sig_id, create_temp_id) = Self::component_method_sig(
                    reg,
                    crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_REPEAT,
                    crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION,
                );
                let new_invoke = arena.add_value(ValueData::StaticInvokeExpr {
                    invoke: Box::new(InvokeExprData {
                        signature: None,
                        method_name: None,
                        method_sig_id: create_sig_id,
                        temp_method_sig_id: create_temp_id,
                        args: invoke.args,
                        real_generic_type_ids: None,
                        instantiated_type_id: None,
                        spread_flags: invoke.spread_flags.clone(),
                    }),
                });
                arena.transfer_invoke_position(right, new_invoke);
                arena.stmt_mut(s).kind = StmtKind::Assign { left, right: new_invoke };
                has_repeat = true;
            }
        }
        if has_repeat {
            stmts.push(self.generate_component_pop_stmt(arena, reg, crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_REPEAT, None));
        }
    }

    fn component_method_sig(reg: &mut Registry, component_name: &str, method_name: &str) -> (i32, Option<u32>) {
        if method_name == crate::frontend::arkts::builder::ark_signature_builder::COMPONENT_POP_FUNCTION
            && let Some(result) = Self::pop_method_sig(reg, component_name, method_name)
        {
            return result;
        }
        let class_sig = crate::model::ark_signature::ClassSignature::new(component_name, 0, None);
        let (decl_id, temp_id) = reg.route_class_signature(&class_sig);
        let sub = MethodSubSignature::new(method_name, Vec::new(), 0, false);
        let sig = MethodSignature::new(decl_id, sub, temp_id);
        reg.route_method_signature(&sig)
    }

    fn pop_method_sig(reg: &mut Registry, component_name: &str, method_name: &str) -> Option<(i32, Option<u32>)> {
        let Some(crate::registry::SdkGlobal::Class(common_cid)) = crate::sdk::get_sdk_global(reg, "CommonMethod") else {
            return None;
        };
        let common_cls = reg.class_sig_canonicalizer.get_model(common_cid as usize).cloned()?;
        let m = common_cls.get_method_with_name(reg, method_name)?;
        let common_sig = m.get_signature(reg).cloned()?;
        let common_class_sig = common_cls.get_signature(reg).clone();
        let class_sig = crate::model::ark_signature::ClassSignature::new(component_name, common_class_sig.declaring_file_sig_id, common_class_sig.declaring_namespace_sig_id);
        let alias_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
        let origin_cid = reg.class_sig_canonicalizer.get_existing_id(&common_class_sig);
        if origin_cid != -1
            && let Some(origin_model) = reg.class_sig_canonicalizer.get_model(origin_cid as usize).cloned()
        {
            reg.class_sig_canonicalizer.set_model(alias_id as usize, origin_model);
        }
        let sig = MethodSignature::new(alias_id, common_sig.method_sub_signature.clone(), None);
        let alias_mid = reg.method_sig_canonicalizer.get_or_create_id(&sig) as i32;
        let origin_mid = reg.method_sig_canonicalizer.get_existing_id(&common_sig);
        if origin_mid != -1
            && let Some(origin_mmodel) = reg.method_sig_canonicalizer.get_model(origin_mid as usize).cloned()
        {
            reg.method_sig_canonicalizer.set_model(alias_mid as usize, origin_mmodel);
        }
        Some((alias_mid, None))
    }
}
