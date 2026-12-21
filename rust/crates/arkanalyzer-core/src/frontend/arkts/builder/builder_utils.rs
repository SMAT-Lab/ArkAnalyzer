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

use crate::base::decorator::Decorator;
use crate::model::ark_base_model::modifier_kind2_enum;
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{
    can_have_modifiers, get_all_decorators, get_modifiers, get_text, is_arrow_function_kind, is_call_expression_kind, is_identifier_kind, is_property_access_expression_kind, is_qualified_name_kind,
    is_string_literal_kind,
};
use indexmap::IndexMap;

pub fn handle_qualified_name(arena: &Arena, node: NodeId) -> String {
    let n = arena.get(node);
    let right = n.node_field("right").and_then(|r| arena.get(r).str_field("escapedText")).unwrap_or("").to_string();
    let mut left = String::new();
    if let Some(l) = n.node_field("left") {
        let ln = arena.get(l);
        if is_identifier_kind(ln.kind) {
            left = ln.str_field("escapedText").unwrap_or("").to_string();
        } else if is_qualified_name_kind(ln.kind) {
            left = handle_qualified_name(arena, l);
        }
    }
    format!("{}.{}", left, right)
}

pub fn handle_property_access_expression(arena: &Arena, node: NodeId) -> String {
    let n = arena.get(node);
    let right = n.node_field("name").and_then(|r| arena.get(r).str_field("escapedText")).unwrap_or("").to_string();
    let mut left = String::new();
    if let Some(e) = n.node_field("expression") {
        let en = arena.get(e);
        if is_identifier_kind(en.kind) {
            left = en.str_field("escapedText").unwrap_or("").to_string();
        } else if is_string_literal_kind(en.kind) {
            left = en.str_field("text").unwrap_or("").to_string();
        } else if is_property_access_expression_kind(en.kind) {
            left = handle_property_access_expression(arena, e);
        }
    }
    format!("{}.{}", left, right)
}

fn heritage_token_name(token: i64) -> String {
    match token {
        95 => "ExtendsKeyword".to_string(),
        118 => "FirstFutureReservedWord".to_string(),
        _ => String::new(),
    }
}

fn heritage_type_name(arena: &Arena, t: NodeId, text: &[u16]) -> String {
    let tn = arena.get(t);
    if tn.field("typeArguments").is_some() {
        return get_text(arena, t, text);
    }
    let Some(e) = tn.node_field("expression") else {
        return get_text(arena, t, text);
    };
    let en = arena.get(e);
    if is_identifier_kind(en.kind) {
        en.str_field("escapedText").unwrap_or("").to_string()
    } else if is_property_access_expression_kind(en.kind) {
        handle_property_access_expression(arena, e)
    } else {
        get_text(arena, t, text)
    }
}

#[doc(alias = "buildHeritageClauses")]
pub fn build_heritage_clauses(arena: &Arena, heritage_clauses: &[NodeId], text: &[u16]) -> IndexMap<String, String> {
    let mut map = IndexMap::new();
    for &hc in heritage_clauses {
        let hcn = arena.get(hc);
        let token_name = heritage_token_name(hcn.int_field("token").unwrap_or(0));
        for t in hcn.nodes_field("types") {
            map.insert(heritage_type_name(arena, t, text), token_name.clone());
        }
    }
    map
}

#[doc(alias = "buildModifiers")]
pub fn build_modifiers(arena: &Arena, node: NodeId) -> u32 {
    let mut modifiers = 0u32;
    if can_have_modifiers(arena.get(node).kind) {
        for m in get_modifiers(arena, node) {
            modifiers |= modifier_kind2_enum(arena.get(m).kind);
        }
    }
    modifiers
}

pub fn parse_decorator(arena: &Arena, node: NodeId) -> Option<Decorator> {
    let expression = arena.get(node).node_field("expression")?;
    let expr_node = arena.get(expression);
    if is_identifier_kind(expr_node.kind) {
        return Some(Decorator::new(expr_node.str_field("escapedText").unwrap_or("")));
    }
    if !is_call_expression_kind(expr_node.kind) {
        return None;
    }
    let callee = expr_node.node_field("expression")?;
    if !is_identifier_kind(arena.get(callee).kind) {
        return None;
    }
    let mut decorator = Decorator::new(arena.get(callee).str_field("escapedText").unwrap_or(""));
    let args = expr_node.nodes_field("arguments");
    if !args.is_empty() {
        let arg_node = arena.get(args[0]);
        if is_arrow_function_kind(arg_node.kind)
            && let Some(body) = arg_node.node_field("body")
            && is_identifier_kind(arena.get(body).kind)
        {
            decorator.set_param(arena.get(body).str_field("escapedText").unwrap_or(""));
        }
    }
    Some(decorator)
}

#[doc(alias = "buildDecorators")]
pub fn build_decorators(arena: &Arena, node: NodeId, text: &[u16]) -> Vec<Decorator> {
    let mut decorators = Vec::new();
    for dec_node in get_all_decorators(arena, node) {
        if let Some(mut decorator) = parse_decorator(arena, dec_node) {
            if let Some(expr) = arena.get(dec_node).node_field("expression") {
                decorator.set_content(&get_text(arena, expr, text));
            }
            decorators.push(decorator);
        }
    }
    decorators
}

pub fn keyword_pre_str_to_post_str(pre_str: &str) -> &str {
    match pre_str {
        "BooleanKeyword" | "FalseKeyword" | "TrueKeyword" => "boolean",
        "NumberKeyword" | "NumericLiteral" | "FirstLiteralToken" => "number",
        "StringKeyword" | "StringLiteral" => "string",
        "UndefinedKeyword" => "undefined",
        "NullKeyword" => "null",
        "AnyKeyword" => "any",
        "VoidKeyword" => "void",
        "NeverKeyword" => "never",
        "BigIntKeyword" => "bigint",
        _ => pre_str,
    }
}

#[doc(alias = "buildTypeFromPreStr")]
pub fn build_type_from_pre_str(reg: &mut crate::registry::Registry, pre_str: &str) -> u32 {
    let post_str = keyword_pre_str_to_post_str(pre_str);
    crate::registry::type_ids::build_type_id_from_str(reg, post_str)
}
