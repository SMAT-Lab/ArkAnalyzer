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

mod arrays;
mod builders;
mod calls;
mod declarations;
mod expressions;
mod literals;
mod lookup;
mod members;
mod objects;

use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::position::FullPosition;
use crate::frontend::arkts::builder::AstView;
use crate::frontend::arkts::builder::CallableOptions;
use crate::frontend::arkts::builder::ClassTarget;
use crate::frontend::arkts::builder::ark_method_builder::build_ark_method_signature_from_class;
use crate::frontend::arkts::builder::ark_method_builder::build_callable_method;
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::graph::cfg::Cfg;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::FieldSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_start;
use arkanalyzer_parser::utilities::get_text;
use indexmap::IndexMap;
use lookup::declaring_class_from_method_signature;
use lookup::declaring_class_from_this;
use lookup::unknown_declaring_class;

pub use expressions::{is_compound_assignment_operator, more_than_one_address};
pub use literals::literal_node_to_value;
pub(crate) use lookup::{binop_type_id, value_type_id, value_type_id_with_reg};

#[cfg(test)]
mod tests;

pub struct ValueAndStmts {
    pub value: ValueId,
    pub positions: Vec<FullPosition>,
    pub stmts: Vec<StmtId>,
}

impl ValueAndStmts {
    pub fn new(value: ValueId, positions: Vec<FullPosition>) -> Self {
        Self { value, positions, stmts: Vec::new() }
    }
}

pub struct CallArgs {
    pub arg_values: Vec<ValueId>,
    pub arg_positions: Vec<FullPosition>,
    pub spread_flags: Option<Vec<bool>>,
    pub real_generic_type_ids: Option<Vec<u32>>,
}

pub struct ValueTransformer {
    pub locals: IndexMap<String, ValueId>,
    pub this_local: ValueId,
    pub temp_local_no: u32,
    pub globals: Option<IndexMap<String, ValueId>>,
    pub line_starts: std::rc::Rc<Vec<u32>>,
    pub conditional_operator_no: u32,
    pub declaring_class: Option<ArkClass>,
    pub declaring_method_name: Option<String>,
    pub nested_function_names: std::collections::HashSet<String>,
    pub declaring_method_sig_id: Option<u32>,
    pub alias_declaring_method_sig_id: Option<u32>,
    pub alias_map: IndexMap<String, u32>,
    pub pending_nested: Vec<(ArkMethod, Cfg)>,
    pub pending_nested_classes: Vec<(ArkClass, Vec<Cfg>)>,
    pub in_builder_method: bool,
    pub defer_callable_bodies: bool,
    pub deferred_bodies: Vec<(NodeId, ArkMethod, u32)>,
    pub builder_context_flag: bool,
    pub builder_arg_index: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct EnumFieldInfo {
    pub last_field_name: String,
    pub cur_value: f64,
    pub is_cur_value_valid: bool,
}

impl Default for EnumFieldInfo {
    fn default() -> Self {
        Self {
            last_field_name: String::new(),
            cur_value: 0.0,
            is_cur_value_valid: true,
        }
    }
}

pub struct LoweringEnv<'a> {
    pub arena: &'a mut IrArena,
    pub reg: &'a mut Registry,
    pub ast: &'a Arena,
    pub text: &'a [u16],
}

struct LoweringState<'a> {
    arena: &'a mut IrArena,
    reg: &'a mut Registry,
}

pub struct EnumFieldSpec<'a> {
    pub field_sig: &'a FieldSignature,
    pub field_name: &'a str,
}

struct ArrayLiteral<'a> {
    values: &'a [ValueId],
    types: &'a [u32],
    positions: &'a [FullPosition],
}

struct ArrayShape {
    base_type_id: u32,
    length_value: ValueId,
    array_length: usize,
}

struct ArrayPayload<'a> {
    values: &'a [ValueId],
    positions: &'a [FullPosition],
}

impl ValueTransformer {
    pub fn new(arena: &mut IrArena, this_type_id: u32) -> Self {
        let this_local = arena.add_named_local("this", this_type_id);
        let mut locals = IndexMap::new();
        locals.insert("this".to_string(), this_local);
        Self {
            locals,
            this_local,
            temp_local_no: 0,
            globals: None,
            line_starts: std::rc::Rc::new(Vec::new()),
            conditional_operator_no: 0,
            declaring_class: None,
            declaring_method_name: None,
            nested_function_names: std::collections::HashSet::new(),
            declaring_method_sig_id: None,
            alias_declaring_method_sig_id: None,
            alias_map: IndexMap::new(),
            pending_nested: Vec::new(),
            pending_nested_classes: Vec::new(),
            in_builder_method: false,
            defer_callable_bodies: false,
            deferred_bodies: Vec::new(),
            builder_context_flag: false,
            builder_arg_index: None,
        }
    }

    #[doc(alias = "setModelContext")]
    pub fn set_model_context(&mut self, declaring_class: ArkClass, declaring_method_name: Option<String>) {
        self.declaring_class = Some(declaring_class);
        self.declaring_method_name = declaring_method_name;
    }

    pub(crate) fn restore_model_context(&mut self, arena: &IrArena, reg: &mut Registry) {
        if self.declaring_class.is_some() && self.declaring_method_name.is_some() {
            return;
        }
        if let Some(sig_id) = self.declaring_method_sig_id
            && let Some(sig) = reg.method_sig_canonicalizer.get(sig_id as usize)
        {
            if self.declaring_method_name.is_none() {
                self.declaring_method_name = Some(sig.method_sub_signature.method_name.to_string());
            }
            if self.declaring_class.is_none() {
                self.declaring_class = declaring_class_from_method_signature(reg, &sig);
            }
        }
        if self.declaring_class.is_none() {
            self.declaring_class = declaring_class_from_this(arena, reg, self.this_local);
        }
        if self.declaring_class.is_none() {
            self.declaring_class = Some(unknown_declaring_class(reg));
        }
    }

    pub fn drain_pending_nested(&mut self) -> Vec<(ArkMethod, Cfg)> {
        std::mem::take(&mut self.pending_nested)
    }

    pub fn drain_pending_nested_classes(&mut self) -> Vec<(ArkClass, Vec<Cfg>)> {
        std::mem::take(&mut self.pending_nested_classes)
    }

    pub fn drain_deferred_bodies(&mut self) -> Vec<(NodeId, ArkMethod, u32)> {
        std::mem::take(&mut self.deferred_bodies)
    }

    pub fn callable_node_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        self.restore_model_context(arena, reg);
        let mut cls = match self.declaring_class.take() {
            Some(c) => c,
            None => unknown_declaring_class(reg),
        };
        let this_type_id = match arena.value(self.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let outer_method_sig_id = if self.declaring_method_name.as_deref() == Some(crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME) {
            None
        } else {
            self.declaring_method_sig_id
        };
        if self.defer_callable_bodies {
            let mut mtd = build_ark_method_signature_from_class(reg, ast, node, text, &mut cls, self.declaring_method_name.as_deref());
            mtd.outer_method_sig_id = outer_method_sig_id;
            self.declaring_class = Some(cls);
            let name = mtd.get_name(reg);
            let func_type_id = mtd.get_signature(reg).cloned().map(|s| reg.function_type_id(&s, None)).unwrap_or_else(|| reg.unknown_type_id());
            let callable_value = self.add_new_local(arena, &name, func_type_id);
            let position = self.node_position(ast, node, text);
            self.deferred_bodies.push((node, mtd, this_type_id));
            return ValueAndStmts::new(callable_value, vec![position]);
        }
        let (method, body_cfg, _globals, nested, nested_classes) = build_callable_method(
            reg,
            arena,
            AstView { ast, text },
            node,
            ClassTarget { cls: &mut cls, this_type_id },
            CallableOptions {
                declaring_method_name: self.declaring_method_name.as_deref(),
                outer_method_sig_id,
                builder_flag: self.builder_context_flag,
            },
        );
        self.declaring_class = Some(cls);
        let name = method.get_name(reg);
        let sig = method.get_signature(reg).cloned();
        let func_type_id = match sig {
            Some(s) => reg.function_type_id(&s, None),
            None => reg.unknown_type_id(),
        };
        let callable_value = self.add_new_local(arena, &name, func_type_id);
        let position = self.node_position(ast, node, text);
        let body_cfg = body_cfg.unwrap_or_else(Cfg::new);
        if self.declaring_method_name.as_deref() == Some(crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME) {
            self.pending_nested.push((method, body_cfg));
            self.pending_nested.extend(nested);
        } else {
            self.pending_nested.extend(nested);
            self.pending_nested.push((method, body_cfg));
        }
        self.pending_nested_classes.extend(nested_classes);
        ValueAndStmts::new(callable_value, vec![position])
    }

    #[doc(alias = "setLineStarts")]
    pub fn set_line_starts(&mut self, line_starts: std::rc::Rc<Vec<u32>>) {
        self.line_starts = line_starts;
    }

    pub(crate) fn node_position(&self, ast: &Arena, node: NodeId, text: &[u16]) -> FullPosition {
        if self.line_starts.is_empty() {
            FullPosition::DEFAULT
        } else {
            full_position_from_node(ast, node, text, &self.line_starts)
        }
    }

    /// Mainline `ArkValueTransformer.applyInvokePosition`: the invoke span starts at the
    /// callee name node (the property name / element argument for access callees) and ends at
    /// the call expression, not at the callee expression start.
    fn invoke_position(&self, ast: &Arena, callee: NodeId, call: NodeId, text: &[u16]) -> Option<FullPosition> {
        if self.line_starts.is_empty() {
            return None;
        }
        let mut name_node = callee;
        loop {
            let kind = ast.get(name_node).kind;
            if matches!(kind, 216 | 217 | 235 | 236)
                && let Some(inner) = ast.get(name_node).node_field("expression")
            {
                name_node = inner;
                continue;
            }
            break;
        }
        let name_node = match ast.get(name_node).kind {
            211 => ast.get(name_node).node_field("name")?,
            212 => ast.get(name_node).node_field("argumentExpression")?,
            _ => name_node,
        };
        let start = get_start(ast, name_node, text) as u32;
        let end = ast.get(call).end;
        Some(FullPosition::build_from_offsets(&self.line_starts, start, end))
    }

    pub fn add_new_local(&mut self, arena: &mut IrArena, name: &str, type_id: u32) -> ValueId {
        let local = arena.add_named_local(name, type_id);
        self.locals.insert(name.to_string(), local);
        local
    }

    #[doc(alias = "getOrCreateLocal")]
    pub fn get_or_create_local(&mut self, arena: &mut IrArena, reg: &mut crate::registry::Registry, name: &str, type_id: u32) -> ValueId {
        if let Some(&local) = self.locals.get(name) {
            return local;
        }
        let type_id = self
            .declaring_class
            .as_ref()
            .and_then(|class| reg.file_scope_types.get(&class.declaring_file_id))
            .and_then(|types| types.get(name).copied())
            .unwrap_or(type_id);
        let local = self.add_new_local(arena, name, type_id);
        self.globals.get_or_insert_with(IndexMap::new).insert(name.to_string(), local);
        local
    }

    pub fn generate_temp_local(&mut self, arena: &mut IrArena, type_id: u32) -> ValueId {
        let name = format!("%{}", self.temp_local_no);
        self.temp_local_no += 1;
        let local = arena.add_named_local(&name, type_id);
        self.locals.insert(name, local);
        local
    }

    pub fn generate_assign_stmt_for_value_into(&mut self, arena: &mut IrArena, value: ValueId, positions: &[FullPosition], stmts: &mut Vec<StmtId>) -> (ValueId, Vec<FullPosition>) {
        let type_id = value_type_id(arena, value);
        let left_op = self.generate_temp_local(arena, type_id);
        if positions.is_empty() {
            return (left_op, Vec::new());
        }
        let left_op_position = positions[0];
        let mut operand_positions = Vec::with_capacity(1 + positions.len());
        operand_positions.push(left_op_position);
        operand_positions.extend_from_slice(positions);
        let stmt = arena.add_stmt(StmtKind::Assign { left: left_op, right: value });
        arena.set_stmt_operand_original_positions(stmt, &operand_positions);
        stmts.push(stmt);
        (left_op, vec![left_op_position])
    }

    pub fn handle_expression_value_with_temp_var_if_needed(&mut self, arena: &mut IrArena, value: ValueId, positions: Vec<FullPosition>, stmts: &mut Vec<StmtId>) -> (ValueId, Vec<FullPosition>) {
        if more_than_one_address(arena.value(value)) {
            return self.generate_assign_stmt_for_value_into(arena, value, &positions, stmts);
        }
        (value, positions)
    }

    pub fn ts_node_to_single_address_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut result = self.ts_node_to_value_and_stmts(arena, reg, ast, node, text);
        let mut stmts = std::mem::take(&mut result.stmts);
        let orig_type = value_type_id_with_reg(arena, reg, result.value);
        let (value, positions) = self.handle_expression_value_with_temp_var_if_needed(arena, result.value, result.positions, &mut stmts);
        if value != result.value
            && orig_type != 0
            && let ValueData::Local(l) = arena.value_mut(value)
            && l.type_id == 0
        {
            l.type_id = orig_type;
        }
        result.value = value;
        result.positions = positions;
        result.stmts = stmts;
        result
    }

    pub fn ts_node_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let kind = ast.get(node).kind;
        match kind {
            227 => self.binary_expression_to_value_and_stmts(arena, reg, ast, node, text),
            213 => self.call_expression_to_value_and_stmts(arena, reg, ast, node, text),
            220 => self.ets_component_expression_to_value_and_stmts(arena, reg, ast, node, text),
            262 => self.variable_declaration_list_to_value_and_stmts(arena, reg, ast, node, text),
            214 => self.new_expression_to_value_and_stmts(arena, reg, ast, node, text),
            209 => self.array_literal_expression_to_value_and_stmts(arena, reg, ast, node, text),
            211 => self.property_access_expression_to_value(arena, reg, ast, node, text),
            212 => self.element_access_expression_to_value_and_stmts(arena, reg, ast, node, text),
            225 => self.prefix_unary_expression_to_value_and_stmts(arena, reg, ast, node, text),
            226 => self.postfix_unary_expression_to_value_and_stmts(arena, reg, ast, node, text),
            228 => self.conditional_expression_to_value_and_stmts(arena, reg, ast, node, text),
            219 | 218 => self.callable_node_to_value_and_stmts(arena, reg, ast, node, text),
            210 => self.object_literal_expression_to_value_and_stmts(arena, reg, ast, node, text),
            232 => self.class_expression_to_value_and_stmts(arena, reg, ast, node, text),
            229 => self.template_expression_to_value_and_stmts(arena, reg, ast, node, text),
            215 => self.tagged_template_expression_to_value_and_stmts(arena, reg, ast, node, text),
            224 => self.await_expression_to_value_and_stmts(arena, reg, ast, node, text),
            230 => self.yield_expression_to_value_and_stmts(arena, reg, ast, node, text),
            221 => self.delete_expression_to_value_and_stmts(arena, reg, ast, node, text),
            223 => self.void_expression_to_value_and_stmts(arena, reg, ast, node, text),
            222 => self.type_of_expression_to_value_and_stmts(arena, reg, ast, node, text),
            235 => self.as_expression_to_value_and_stmts(arena, reg, ast, node, text, true),
            216 => self.as_expression_to_value_and_stmts(arena, reg, ast, node, text, false),
            236 => {
                let inner = ast.get(node).node_field("expression").unwrap();
                self.ts_node_to_value_and_stmts(arena, reg, ast, inner, text)
            }
            79 => self.identifier_to_value_and_stmts(arena, reg, ast, node, text, false),
            217 | 231 => {
                let inner = ast.get(node).node_field("expression").unwrap();
                self.ts_node_to_value_and_stmts(arena, reg, ast, inner, text)
            }
            109 => self.this_expression_to_value_and_stmts(ast, node, text),
            _ => {
                if let Some(vs) = self.literal_to_value_and_stmts(arena, reg, ast, node, text) {
                    return vs;
                }
                let name = get_text(ast, node, text);
                let value = self.get_or_create_local(arena, reg, &name, reg.unknown_type_id());
                ValueAndStmts::new(value, vec![self.node_position(ast, node, text)])
            }
        }
    }

    pub fn prebuild_stmts(&mut self, arena: &mut IrArena, parameters: &[(String, u32)], params_position: &IndexMap<String, FullPosition>) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        for (index, (name, type_id)) in parameters.iter().enumerate() {
            let param_ref = arena.add_value(ValueData::ParameterRef {
                index: index as u32,
                param_type_id: *type_id,
            });
            let local = self.add_new_local(arena, name, *type_id);
            let position = params_position.get(name).copied().unwrap_or(FullPosition::DEFAULT);
            let stmt = arena.add_stmt(StmtKind::Assign { left: local, right: param_ref });
            arena.set_stmt_operand_original_positions(stmt, &[position, position]);
            stmts.push(stmt);
        }
        let this_type = match arena.value(self.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let this_ref = arena.add_value(ValueData::ThisRef { type_id: this_type });
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: self.this_local,
            right: this_ref,
        }));
        stmts
    }
}
