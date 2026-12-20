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

use super::ArrayPayload;
use super::ArrayShape;
use super::LoweringState;
use super::ValueAndStmts;
use super::ValueTransformer;
use super::expressions::more_than_one_address;
use super::lookup::cook_template_literal;
use crate::base::constant::Constant;
use crate::base::ir::BinopExprData;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::position::FullPosition;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::ark_signature_builder::ArkSignatureBuilder;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

fn is_empty_string_const(arena: &IrArena, v: ValueId) -> bool {
    match arena.value(v) {
        ValueData::Constant(c) => c.get_value(&arena.strings).is_empty(),
        _ => false,
    }
}

pub fn literal_node_to_value(strings: &mut crate::base::ir::StringIntern, reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16]) -> Option<Constant> {
    let n = arena.get(node);
    let constant = match n.kind {
        8 => Constant::number(strings, &get_text(arena, node, text), reg.number_type_id()),
        9 => {
            let raw = n.str_field("text").unwrap_or("");
            let stripped = raw.strip_suffix('n').unwrap_or(raw);
            Constant::big_int(strings, stripped, reg.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false))
        }
        10 => Constant::string(strings, n.str_field("text").unwrap_or(""), reg.string_type_id()),
        13 => Constant::new(strings, n.str_field("text").unwrap_or(""), reg.builtin_class_type_id(crate::registry::type_ids::BUILTIN_REGEXP)),
        14 => Constant::string(strings, n.str_field("text").unwrap_or(""), reg.string_type_id()),
        105 | 106 => Constant::new(strings, "null", reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false)),
        157 => Constant::new(strings, "undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false)),
        111 | 112 => Constant::boolean(strings, true, reg.boolean_type_id()),
        96 | 97 => Constant::boolean(strings, false, reg.boolean_type_id()),
        _ => return None,
    };
    Some(constant)
}

pub(super) fn format_enum_number(v: f64) -> String {
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{}", v) }
}

pub(super) fn identifier_text(ast: &Arena, node: NodeId, text: &[u16]) -> String {
    let n = ast.get(node);
    if n.kind == 79 {
        if let Some(raw) = n.str_field("escapedText") {
            let start = (n.pos as usize).min(text.len());
            let end = (n.end as usize).min(text.len());
            if start <= end && !text[start..end].contains(&92u16) {
                return raw.to_string();
            }
        }
    }
    get_text(ast, node, text)
}

struct TemplateToStringSignature {
    signature: MethodSignature,
    sig_id: i32,
    temp_id: Option<u32>,
}

impl ValueTransformer {
    pub fn tagged_template_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let Some(tag_node) = n.node_field("tag") else {
            return ValueAndStmts::new(self.undefined_const(arena, reg), vec![FullPosition::DEFAULT]);
        };
        let Some(template) = n.node_field("template") else {
            return ValueAndStmts::new(self.undefined_const(arena, reg), vec![FullPosition::DEFAULT]);
        };
        let tag = self.ts_node_to_value_and_stmts(arena, reg, ast, tag_node, text);
        let mut stmts = tag.stmts;
        let tag_name = Self::tagged_template_tag_name(arena, tag.value);
        let (cooked, expressions) = self.tagged_template_parts(arena, reg, ast, template, text, &mut stmts);
        let position = self.node_position(ast, node, text);
        let (strings_value, expression_array_value, stmts) = self.tagged_template_arrays(arena, reg, &cooked, &expressions, stmts, position);
        let invoke_value = Self::build_tagged_template_invoke(arena, reg, &tag_name, strings_value, expression_array_value);
        if let Some(span) = self.invoke_position(ast, tag_node, node, text) {
            arena.set_invoke_full_position(invoke_value, span);
        }
        ValueAndStmts {
            value: invoke_value,
            positions: vec![position],
            stmts,
        }
    }

    fn tagged_template_tag_name(arena: &IrArena, tag_value: ValueId) -> String {
        let tag_name_id = match arena.value(tag_value) {
            ValueData::Local(local) => Some(local.name_id),
            ValueData::GlobalRef { name_id, .. } => Some(*name_id),
            _ => None,
        };
        tag_name_id.map(|id| arena.strings.get(id).to_string()).unwrap_or_default()
    }

    fn tagged_template_parts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, template: NodeId, text: &[u16], stmts: &mut Vec<crate::base::ir::StmtId>) -> (Vec<String>, Vec<ValueId>) {
        let mut cooked: Vec<String> = Vec::new();
        if let Some(head) = ast.get(template).node_field("head") {
            cooked.push(cook_template_literal(&arkanalyzer_parser::utilities::get_text(ast, head, text), true, false));
        }
        let mut expressions = Vec::new();
        for span in ast.get(template).nodes_field("templateSpans") {
            if let Some(expression) = ast.get(span).node_field("expression") {
                let expression_value = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, expression, text);
                stmts.extend(expression_value.stmts);
                expressions.push(expression_value.value);
            }
            if let Some(literal) = ast.get(span).node_field("literal") {
                let kind = ast.get(literal).kind;
                let raw = arkanalyzer_parser::utilities::get_text(ast, literal, text);
                cooked.push(cook_template_literal(&raw, false, kind == 17));
            }
        }
        (cooked, expressions)
    }

    fn tagged_template_arrays(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        cooked: &[String],
        expressions: &[ValueId],
        stmts: Vec<crate::base::ir::StmtId>,
        position: FullPosition,
    ) -> (ValueId, ValueId, Vec<crate::base::ir::StmtId>) {
        let string_type = reg.string_type_id();
        let string_values: Vec<ValueId> = cooked.iter().map(|value| arena.add_constant(value, string_type)).collect();
        let string_count = string_values.len();
        let string_size = arena.add_constant(&string_count.to_string(), reg.number_type_id());
        let strings = self.generate_array_expr_and_stmts(
            LoweringState { arena, reg },
            ArrayShape {
                base_type_id: string_type,
                length_value: string_size,
                array_length: string_count,
            },
            ArrayPayload {
                values: &string_values,
                positions: &[],
            },
            stmts,
            position,
            true,
        );
        let mut stmts = strings.stmts;
        let any_type = reg.any_type_id();
        let expression_count = expressions.len();
        let expression_size = arena.add_constant(&expression_count.to_string(), reg.number_type_id());
        let expression_array = self.generate_array_expr_and_stmts(
            LoweringState { arena, reg },
            ArrayShape {
                base_type_id: any_type,
                length_value: expression_size,
                array_length: expression_count,
            },
            ArrayPayload { values: expressions, positions: &[] },
            stmts,
            position,
            true,
        );
        stmts = expression_array.stmts;
        (strings.value, expression_array.value, stmts)
    }

    fn build_tagged_template_invoke(arena: &mut IrArena, reg: &mut Registry, tag_name: &str, strings_value: ValueId, expression_array_value: ValueId) -> ValueId {
        let any_type = reg.any_type_id();
        let any_array = reg.array_type_id(any_type, 1, None);
        let parameters = vec![
            crate::model::ark_signature::MethodParameter {
                name: String::new(),
                type_id: any_type,
                optional: false,
                rest_flag: false,
                obj_elements: Vec::new(),
                array_elements: Vec::new(),
            },
            crate::model::ark_signature::MethodParameter {
                name: String::new(),
                type_id: any_array,
                optional: false,
                rest_flag: false,
                obj_elements: Vec::new(),
                array_elements: Vec::new(),
            },
        ];
        let mut signature = ArkSignatureBuilder::build_method_signature_from_method_name(tag_name, false);
        signature.method_sub_signature = crate::model::ark_signature::MethodSubSignature::new(tag_name, parameters, any_type, false);
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&signature);
        let args = arena.intern_invoke_args(&[strings_value, expression_array_value]);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(signature)),
            method_name: Some(arena.intern_shared(tag_name)),
            method_sig_id,
            temp_method_sig_id,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        arena.add_value(ValueData::StaticInvokeExpr { invoke: Box::new(invoke) })
    }

    pub fn template_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let (string_text_values, placeholder_values) = self.template_literal_parts(arena, reg, ast, node, text, &mut stmts);
        let to_string = Self::template_to_string_signature(reg);
        let placeholder_string_locals = self.template_placeholder_string_locals(arena, &placeholder_values, &to_string, &mut stmts);
        let mut template_parts: Vec<ValueId> = Vec::new();
        for i in 0..placeholder_string_locals.len() {
            if !is_empty_string_const(arena, string_text_values[i]) {
                template_parts.push(string_text_values[i]);
            }
            template_parts.push(placeholder_string_locals[i]);
        }
        let last = string_text_values[string_text_values.len() - 1];
        if !is_empty_string_const(arena, last) {
            template_parts.push(last);
        }
        let value = self.combine_template_parts(arena, reg, template_parts, &mut stmts);
        ValueAndStmts {
            value,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    fn template_literal_parts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], stmts: &mut Vec<crate::base::ir::StmtId>) -> (Vec<ValueId>, Vec<ValueId>) {
        let kind = ast.get(node).kind;
        let mut string_text_values: Vec<ValueId> = Vec::new();
        let mut placeholder_values: Vec<ValueId> = Vec::new();
        if kind == 14 {
            let s = get_text(ast, node, text);
            let v = arena.add_constant(&s, reg.string_type_id());
            string_text_values.push(v);
            return (string_text_values, placeholder_values);
        }
        let head = ast.get(node).node_field("head").unwrap();
        let head_raw = ast.get(head).str_field("rawText").unwrap_or("").to_string();
        let hv = arena.add_constant(&head_raw, reg.string_type_id());
        string_text_values.push(hv);
        let spans = ast.get(node).nodes_field("templateSpans");
        for span in spans {
            let expr = ast.get(span).node_field("expression").unwrap();
            let expr_result = self.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
            stmts.extend(expr_result.stmts);
            let mut expr_value = expr_result.value;
            if more_than_one_address(arena.value(expr_value)) {
                let (v, _) = self.generate_assign_stmt_for_value_into(arena, expr_value, &expr_result.positions, stmts);
                expr_value = v;
            }
            placeholder_values.push(expr_value);
            let literal = ast.get(span).node_field("literal").unwrap();
            let lit_raw = ast.get(literal).str_field("rawText").unwrap_or("").to_string();
            let lv = arena.add_constant(&lit_raw, reg.string_type_id());
            string_text_values.push(lv);
        }
        (string_text_values, placeholder_values)
    }

    fn template_to_string_signature(reg: &mut Registry) -> TemplateToStringSignature {
        // TS reuses one shared `Object` stub class for the placeholder `toString` (the same
        // stub `new Object()`/`Object.*` route through), so a temp-class graduation (see
        // resolve_new_exprs) also retires this stub to the built-in Object class.
        let object_type_id = reg.builtin_class_type_id(crate::registry::type_ids::BUILTIN_OBJECT);
        let (obj_sig_id, obj_temp_id) = match reg.type_canonicalizer.get(object_type_id) {
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => (class_sig_id, temp_sig_id),
            _ => {
                let object_sig = crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_OBJECT);
                reg.route_class_signature(&object_sig)
            }
        };
        let to_string_sub = MethodSubSignature::new("toString", Vec::new(), reg.string_type_id(), false);
        let signature = MethodSignature::new(obj_sig_id, to_string_sub, obj_temp_id);
        let (sig_id, temp_id) = reg.route_method_signature(&signature);
        TemplateToStringSignature { signature, sig_id, temp_id }
    }

    fn template_placeholder_string_locals(
        &mut self,
        arena: &mut IrArena,
        placeholder_values: &[ValueId],
        to_string: &TemplateToStringSignature,
        stmts: &mut Vec<crate::base::ir::StmtId>,
    ) -> Vec<ValueId> {
        let mut placeholder_string_locals: Vec<ValueId> = Vec::new();
        for &pv in placeholder_values {
            let mut placeholder = pv;
            if !matches!(arena.value(placeholder), ValueData::Local(_)) {
                let (v, _) = self.generate_assign_stmt_for_value_into(arena, placeholder, &[FullPosition::DEFAULT], stmts);
                placeholder = v;
            }
            let args = arena.intern_invoke_args(&[]);
            let invoke = InvokeExprData {
                signature: Some(SharedMethodSignature::new(to_string.signature.clone())),
                method_name: None,
                method_sig_id: to_string.sig_id,
                temp_method_sig_id: to_string.temp_id,
                args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            };
            let to_string_expr = arena.add_value(ValueData::InstanceInvokeExpr {
                base: placeholder,
                invoke: Box::new(invoke),
            });
            let (ps_local, _) = self.generate_assign_stmt_for_value_into(arena, to_string_expr, &[FullPosition::DEFAULT], stmts);
            if let ValueData::Local(l) = arena.value_mut(ps_local) {
                l.type_id = to_string.signature.method_sub_signature.return_type_id;
            }
            placeholder_string_locals.push(ps_local);
        }
        placeholder_string_locals
    }

    fn combine_template_parts(&mut self, arena: &mut IrArena, reg: &mut Registry, template_parts: Vec<ValueId>, stmts: &mut Vec<crate::base::ir::StmtId>) -> ValueId {
        if template_parts.is_empty() {
            return arena.add_constant("", reg.string_type_id());
        }
        let mut curr = template_parts[0];
        for &part in &template_parts[1..] {
            let binop = BinopExprData::new(curr, part, reg.string_type_id(), crate::base::operators::BinaryOperator::Addition);
            let binop_expr = arena.add_value(ValueData::NormalBinopExpr { binop: Box::new(binop) });
            let (combination, _) = self.generate_assign_stmt_for_value_into(arena, binop_expr, &[FullPosition::DEFAULT], stmts);
            curr = combination;
        }
        curr
    }

    pub fn literal_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Option<ValueAndStmts> {
        let constant = literal_node_to_value(&mut arena.strings, reg, ast, node, text)?;
        let value = arena.add_value(ValueData::Constant(constant));
        Some(ValueAndStmts::new(value, vec![self.node_position(ast, node, text)]))
    }

    pub fn this_expression_to_value_and_stmts(&self, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        ValueAndStmts::new(self.this_local, vec![self.node_position(ast, node, text)])
    }

    pub fn identifier_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], variable_def_flag: bool) -> ValueAndStmts {
        let name = ast.get(node).str_field("escapedText").unwrap_or("");
        let value = if name == "undefined" {
            arena.add_constant("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false))
        } else if variable_def_flag {
            match self.locals.get(name) {
                Some(&local) => local,
                None => self.add_new_local(arena, name, reg.unknown_type_id()),
            }
        } else {
            self.get_or_create_local(arena, reg, name, reg.unknown_type_id())
        };
        ValueAndStmts::new(value, vec![self.node_position(ast, node, text)])
    }
}
