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

use super::super::types::local_type_is_anonymous;
use super::super::types::parse_declared_type_annotation;
use super::super::types::parse_new_class_name;
use super::super::types::type_to_source;
use super::super::values::display_invoke_method_name;
use super::super::values::field_name_source;
use super::super::values::render_value_source_at;
use super::BodyEmitter;
use super::LiteralObject;

fn is_identifier_text(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(ch) if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$')
}

fn literal_object_text(literal: &LiteralObject) -> String {
    let mut parts: Vec<String> = Vec::new();
    for field in &literal.fields {
        let identifier = is_identifier_text(field);
        let key = if identifier { field.clone() } else { format!("'{field}'") };
        if let Some(value) = literal.props.get(field) {
            parts.push(format!("{key}: {value}"));
        } else if !identifier {
            parts.push(format!("{key}: {field}"));
        } else {
            parts.push(field.clone());
        }
    }
    format!("{{{}}}", parts.join(", "))
}

impl<'a> BodyEmitter<'a> {
    pub(super) fn emit_new_with_constructor(&mut self, stmts: &[crate::base::ir::StmtId], index: usize, depth: usize) -> bool {
        use crate::base::ir::{StmtKind, ValueData};
        if index + 1 >= stmts.len() {
            return false;
        }
        let current = self.scene.ir_arena.stmt(stmts[index]);
        let next = self.scene.ir_arena.stmt(stmts[index + 1]);
        let StmtKind::Assign { left: new_left, right: new_right } = &current.kind else {
            return false;
        };
        let ValueData::Local(new_local) = self.scene.ir_arena.value(*new_left) else {
            return false;
        };
        let new_name = crate::base::ir::local_str(&self.scene.ir_arena.strings, new_local).to_string();
        if !new_name.starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
            return false;
        }
        let ValueData::NewExpr { class_type_id } = self.scene.ir_arena.value(*new_right) else {
            return false;
        };
        let StmtKind::Assign { right: invoke_right, .. } = &next.kind else {
            return false;
        };
        let ValueData::InstanceInvokeExpr { base, invoke } = self.scene.ir_arena.value(*invoke_right) else {
            return false;
        };
        let ValueData::Local(base_local) = self.scene.ir_arena.value(*base) else {
            return false;
        };
        if crate::base::ir::local_str(&self.scene.ir_arena.strings, base_local) != new_name {
            return false;
        }
        let method_name = display_invoke_method_name(self.scene, invoke);
        if method_name != crate::base::names::source::CONSTRUCTOR_NAME && method_name != crate::base::names::synthetic::CONSTRUCT_SIGNATURE_NAME {
            return false;
        }
        let class_type = *class_type_id;
        let is_literal = matches!(
            self.scene.registry.type_canonicalizer.get(class_type),
            Some(crate::base::r#type::TypeData::Class { class_sig_id, .. })
                if self
                    .scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(class_sig_id.max(0) as usize)
                    .map(|class| {
                        matches!(
                            class.get_category(),
                            crate::model::ark_class::class_category::TYPE_LITERAL | crate::model::ark_class::class_category::OBJECT
                        )
                    })
                    .unwrap_or(false)
        );
        if is_literal {
            return false;
        }
        let args: Vec<String> = self
            .scene
            .ir_arena
            .invoke_args_of(invoke)
            .iter()
            .map(|&arg| render_value_source_at(self.scene, arg.into(), &self.temps, self.base_depth + depth))
            .collect();
        let mut class_text = type_to_source(&self.scene.registry, class_type);
        if !self.scene.types_inferred {
            if let Some(new_name) = self.source_slice(Some(stmts[index])).and_then(|slice| parse_new_class_name(&slice)) {
                class_text = new_name;
            }
        }
        let text = format!("new {}({})", class_text, args.join(", "));
        self.temps.insert((*new_left).into(), text);
        self.begin_statement(stmts[index]);
        true
    }

    pub(super) fn is_redeclaration_site(&self, stmt_id: crate::base::ir::StmtId, left: crate::base::ir::ValueId, right: crate::base::ir::ValueId) -> bool {
        use crate::base::ir::ValueData;
        let ValueData::Local(local) = self.scene.ir_arena.value(left) else {
            return false;
        };
        let name = crate::base::ir::local_str(&self.scene.ir_arena.strings, local);
        if name.starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) || name == "this" {
            return false;
        }
        let Some(position) = self.scene.ir_arena.stmt(stmt_id).get_origin_full_position() else {
            return false;
        };
        let first_line = position.get_first_line();
        let last_line = position.get_last_line();
        if first_line <= 0 {
            return false;
        }
        let first_col = position.get_first_col();
        let last_col = position.get_last_col();
        let width = if first_line == last_line && last_col >= first_col {
            (last_col - first_col) as usize
        } else {
            usize::MAX
        };
        let narrow_identifier = width >= 1 && width <= name.chars().count();
        let loop_cast = matches!(self.scene.ir_arena.value(right), ValueData::CastExpr { .. }) && last_line > first_line;
        narrow_identifier || loop_cast
    }

    fn source_slice(&self, stmt_id: Option<crate::base::ir::StmtId>) -> Option<String> {
        let file = self.source_file.as_ref()?;
        let position = self.scene.ir_arena.stmt(stmt_id?).get_origin_full_position()?;
        crate::model::ark_file::slice_file_source(file, &position)
    }

    pub(super) fn emit_local_assignment(&mut self, left: crate::base::ir::ValueId, right_text: String, depth: usize, redeclare: bool, hide_type: bool, stmt_id: Option<crate::base::ir::StmtId>) {
        match self.scene.ir_arena.value(left) {
            crate::base::ir::ValueData::Local(local) if crate::base::ir::local_str(&self.scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) => {
                let name = crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string();
                self.temps.insert(left.into(), right_text);
                if self.used_temps.contains(&name) && !self.force_print_temps {
                    return;
                }
                let text = self.temps.get(&left.into()).cloned().unwrap_or_default();
                if !text.is_empty() {
                    self.push(depth, format!("{text};"));
                }
            }
            crate::base::ir::ValueData::Local(local) => {
                let name = crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string();
                let is_declared_local = self.local_names.contains(&name) && !name.starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) && name != "this";
                if !is_declared_local || (self.defined_locals.contains(&name) && !redeclare) {
                    self.push(depth, format!("{name} = {right_text};"));
                    return;
                }
                let const_flag = local.get_const_flag();
                let type_id = local.type_id;
                let flag = if const_flag { "const" } else { "let" };
                if self.is_default_method && self.exported_locals.contains(&name) {
                    self.push(depth, format!("export {flag} {name} = {right_text};"));
                    self.defined_locals.insert(name);
                    return;
                }
                let mut type_text = type_to_source(&self.scene.registry, type_id);
                if !self.scene.types_inferred && !hide_type {
                    self.apply_source_type_annotation(&mut type_text, &name, stmt_id, &right_text);
                }
                if matches!(type_text.as_str(), "any" | "Map" | "Set") || type_text.starts_with('%') {
                    type_text.clear();
                }
                if hide_type {
                    type_text.clear();
                }
                if local_type_is_anonymous(self.scene, type_id) {
                    type_text.clear();
                }
                if type_text.is_empty() {
                    self.push(depth, format!("{flag} {name} = {right_text};"));
                } else {
                    self.push(depth, format!("{flag} {name}: {type_text} = {right_text};"));
                }
                self.defined_locals.insert(name);
            }
            _ => {
                let left_text = render_value_source_at(self.scene, left.into(), &self.temps, self.base_depth + depth);
                if !left_text.is_empty() {
                    self.push(depth, format!("{left_text} = {right_text};"));
                }
            }
        }
    }

    fn apply_source_type_annotation(&mut self, type_text: &mut String, name: &str, stmt_id: Option<crate::base::ir::StmtId>, right_text: &str) {
        if let Some(slice) = self.source_slice(stmt_id) {
            if let Some(annotation) = parse_declared_type_annotation(&slice, name) {
                *type_text = annotation;
            } else if let Some(new_name) = parse_new_class_name(&slice) {
                *type_text = new_name;
            }
        }
        if right_text.starts_with("new ") {
            if let Some(new_name) = parse_new_class_name(right_text) {
                *type_text = new_name;
            }
        }
    }

    pub(super) fn try_emit_object_literal(&mut self, left: crate::base::ir::ValueId, right: crate::base::ir::ValueId, depth: usize) -> bool {
        use crate::base::ir::ValueData;
        use crate::base::r#type::TypeData;
        if let ValueData::InstanceFieldRef { base, field, .. } = self.scene.ir_arena.value(left) {
            let base_id: u32 = (*base).into();
            if let Some(literal) = self.object_literals.get_mut(&base_id) {
                let field_name = field_name_source(self.scene, field);
                let value_text = render_value_source_at(self.scene, right.into(), &self.temps, self.base_depth + depth);
                literal.props.insert(field_name, value_text);
                let text = literal_object_text(literal);
                self.temps.insert(base_id, text);
                return true;
            }
        }
        match self.scene.ir_arena.value(right) {
            ValueData::NewExpr { class_type_id } => {
                let class_type_id = *class_type_id;
                let Some(TypeData::Class { class_sig_id, .. }) = self.scene.registry.type_canonicalizer.get(class_type_id) else {
                    return false;
                };
                let Some(class) = self.scene.registry.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize) else {
                    return false;
                };
                if !matches!(
                    class.get_category(),
                    crate::model::ark_class::class_category::TYPE_LITERAL | crate::model::ark_class::class_category::OBJECT
                ) {
                    return false;
                }
                let fields: Vec<String> = class.get_fields(&self.scene.registry).iter().map(|field| field.get_name(&self.scene.registry)).collect();
                let literal = LiteralObject {
                    fields,
                    props: std::collections::HashMap::new(),
                };
                let text = literal_object_text(&literal);
                let left_id: u32 = left.into();
                self.object_literals.insert(left_id, literal);
                let ValueData::Local(local) = self.scene.ir_arena.value(left) else {
                    return true;
                };
                if crate::base::ir::local_str(&self.scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
                    self.temps.insert(left_id, text);
                }
                true
            }
            ValueData::InstanceInvokeExpr { base, invoke } => {
                let base_id: u32 = (*base).into();
                if !self.object_literals.contains_key(&base_id) {
                    return false;
                }
                display_invoke_method_name(self.scene, invoke) == crate::base::names::source::CONSTRUCTOR_NAME && self.scene.ir_arena.invoke_args_of(invoke).is_empty()
            }
            _ => false,
        }
    }

    pub(super) fn emit_new_array_with_elements(&mut self, stmts: &[crate::base::ir::StmtId], index: usize, depth: usize) -> Option<usize> {
        use crate::base::ir::{StmtKind, ValueData};
        let first = self.scene.ir_arena.stmt(stmts[index]);
        let StmtKind::Assign { left: array_left, right: array_right } = &first.kind else {
            return None;
        };
        if !matches!(self.scene.ir_arena.value(*array_right), ValueData::NewArrayExpr { .. }) {
            return None;
        }
        let ValueData::Local(array_local) = self.scene.ir_arena.value(*array_left) else {
            return None;
        };
        let array_name = crate::base::ir::local_str(&self.scene.ir_arena.strings, array_local).to_string();
        let mut values: Vec<String> = Vec::new();
        let mut next = index + 1;
        while next < stmts.len() {
            let stmt = self.scene.ir_arena.stmt(stmts[next]);
            let StmtKind::Assign { left, right } = &stmt.kind else {
                break;
            };
            let ValueData::ArrayRef { base, .. } = self.scene.ir_arena.value(*left) else {
                break;
            };
            let ValueData::Local(base_local) = self.scene.ir_arena.value(*base) else {
                break;
            };
            if crate::base::ir::local_str(&self.scene.ir_arena.strings, base_local) != array_name {
                break;
            }
            values.push(render_value_source_at(self.scene, (*right).into(), &self.temps, self.base_depth + depth));
            next += 1;
        }
        let text = format!("[{}]", values.join(", "));
        self.begin_statement(stmts[index]);
        let redeclare = self.is_redeclaration_site(stmts[index], *array_left, *array_right);
        self.emit_local_assignment(*array_left, text, depth, redeclare, false, Some(stmts[index]));
        Some(next)
    }
}
