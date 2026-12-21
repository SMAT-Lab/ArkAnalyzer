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

use crate::base::position::build_line_starts_shared;
use crate::frontend::arkts::builder::builder_utils::{build_decorators, build_modifiers, handle_property_access_expression};
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::frontend::arkts::builder::ts_node2_type::{TypeBuildContext, ts_node2_type};
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::{ArkField, field_category};
use crate::model::ark_signature::FieldSignature;
use crate::registry::Registry;
use crate::utils::canonicalizer::CanonKey;
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::get_text;

pub fn map_syntax_kind_to_field_origin_type(kind: u32) -> Option<u32> {
    match kind {
        171 => Some(field_category::PROPERTY_DECLARATION),
        305 => Some(field_category::PROPERTY_ASSIGNMENT),
        306 => Some(field_category::SHORT_HAND_PROPERTY_ASSIGNMENT),
        307 => Some(field_category::SPREAD_ASSIGNMENT),
        170 => Some(field_category::PROPERTY_SIGNATURE),
        308 => Some(field_category::ENUM_MEMBER),
        181 => Some(field_category::INDEX_SIGNATURE),
        177 => Some(field_category::GET_ACCESSOR),
        _ => None,
    }
}

#[doc(alias = "buildPropertyToArkField")]
pub fn build_property_to_ark_field(reg: &mut Registry, ast: &Arena, member: NodeId, text: &[u16], cls: &mut ArkClass) -> ArkField {
    let kind = ast.get(member).kind as u32;
    let mut field = ArkField::new(cls.get_class_sig_id());
    if let Some(cat) = map_syntax_kind_to_field_origin_type(kind) {
        field.set_category(cat);
    }
    let line_starts = build_line_starts_shared(text);
    let origin = full_position_from_node(ast, member, text, &line_starts);
    field.set_origin_full_position(origin);
    field.set_source_code(crate::base::position::slice_source_by_full_position(text, &line_starts, &origin));

    let mut field_name = get_text(ast, member, text);
    if let Some(name_node) = ast.get(member).node_field("name") {
        let name_kind = ast.get(name_node).kind;
        if name_kind == 166
            && let Some(expr) = ast.get(name_node).node_field("expression")
        {
            let expr_kind = ast.get(expr).kind;
            if expr_kind == 79 {
                field_name = ast.get(expr).str_field("escapedText").unwrap_or("").to_string();
            } else if expr_kind == 211 {
                field_name = handle_property_access_expression(ast, expr);
            }
        } else if name_kind == 79 {
            field_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
            if let Some(stripped) = field_name.strip_prefix('#') {
                field_name = stripped.to_string();
                field.add_modifier(modifier_type::PRIVATE);
            }
        } else if name_kind == 10 {
            field_name = ast.get(name_node).str_field("text").unwrap_or("").to_string();
        } else if name_kind == 8 {
            field_name = get_text(ast, name_node, text);
        } else if name_kind == 80 {
            let property_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
            field_name = property_name.chars().skip(1).collect();
            field.add_modifier(modifier_type::PRIVATE);
        }
    }

    let mut field_type_id = reg.unknown_type_id();
    if kind == 171 || kind == 170 {
        field.add_modifier(build_modifiers(ast, member));
        field.add_modifier(0);
        field.set_decorators(build_decorators(ast, member, text));
        field.set_question_token(ast.get(member).node_field("questionToken").is_some());
        if let Some(type_node) = ast.get(member).node_field("type") {
            let class_generics: Vec<u32> = cls.get_generic_type_ids().unwrap_or(&[]).to_vec();
            let ctx = TypeBuildContext::field(&class_generics)
                .with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id())
                .with_class_sig_id(cls.get_class_sig_id())
                .with_declaring_key(cls.get_signature(reg).get_hash_code());
            field_type_id = ts_node2_type(reg, ast, type_node, text, &ctx, None);
        }
    }

    if kind == 308 {
        field.add_modifier(modifier_type::STATIC);
        let initializer_kind = ast.get(member).node_field("initializer").map(|initializer| ast.get(initializer).kind);
        field_type_id = match initializer_kind {
            Some(10) => reg.string_type_id(),
            _ => reg.number_type_id(),
        };
    }
    if kind == 171 && ast.get(member).node_field("exclamationToken").is_some() {
        field.set_exclamation_token(true);
    }
    let is_static = field.is_static();
    let field_sig = FieldSignature::new_class(&field_name, cls.get_class_sig_id(), field_type_id, is_static, None);
    field.set_signature(reg, &field_sig);

    cls.add_field(&field);
    field
}

#[doc(alias = "buildIndexSignatureToArkField")]
pub fn build_index_signature_to_ark_field(reg: &mut Registry, ast: &Arena, member: NodeId, text: &[u16], cls: &mut ArkClass) {
    let mut field = ArkField::new(cls.get_class_sig_id());
    field.set_category(field_category::INDEX_SIGNATURE);
    let line_starts = build_line_starts_shared(text);
    field.set_origin_full_position(full_position_from_node(ast, member, text, &line_starts));
    field.add_modifier(build_modifiers(ast, member));
    let params = ast.get(member).nodes_field("parameters");
    if params.is_empty() {
        // TS's index-signature field builder reads parameters[0] unconditionally, so this
        // malformed signature aborts the whole file build there; mirror that abort.
        reg.abort_project_file = true;
        return;
    }
    let field_name = format!("[{}]", get_text(ast, params[0], text));
    let Some(type_node) = ast.get(member).node_field("type") else {
        reg.abort_project_file = true;
        return;
    };
    let class_generics: Vec<u32> = cls.get_generic_type_ids().unwrap_or(&[]).to_vec();
    let ctx = TypeBuildContext::field(&class_generics)
        .with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id())
        .with_class_sig_id(cls.get_class_sig_id())
        .with_declaring_key(cls.get_signature(reg).get_hash_code());
    let field_type_id = ts_node2_type(reg, ast, type_node, text, &ctx, None);
    let is_static = field.is_static();
    let field_sig = FieldSignature::new_class(&field_name, cls.get_class_sig_id(), field_type_id, is_static, None);
    field.set_signature(reg, &field_sig);
    cls.add_field(&field);
}
