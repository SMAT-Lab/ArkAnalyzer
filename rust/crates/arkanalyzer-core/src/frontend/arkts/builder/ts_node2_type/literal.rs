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

use super::context::TypeBuildContext;
use crate::base::r#type::LiteralValue;
use crate::base::r#type::TypeData;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

pub fn js_parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let (sign, rest) = if let Some(r) = t.strip_prefix('-') {
        (-1.0, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (1.0, r)
    } else {
        (1.0, t)
    };
    if rest.starts_with("Infinity") {
        return sign * f64::INFINITY;
    }
    let bytes = rest.as_bytes();
    let mut end = 0usize;
    let mut seen_digit = false;
    let mut seen_dot = false;
    let mut seen_exp = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_digit() {
            seen_digit = true;
            i += 1;
            end = i;
        } else if c == b'.' && !seen_dot && !seen_exp {
            seen_dot = true;
            i += 1;
        } else if (c == b'e' || c == b'E') && seen_digit && !seen_exp {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                j += 1;
            }
            let mut exp_digit = false;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                exp_digit = true;
                j += 1;
            }
            if exp_digit {
                seen_exp = true;
                i = j;
                end = j;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if !seen_digit {
        return f64::NAN;
    }
    match rest[..end].parse::<f64>() {
        Ok(v) => sign * v,
        Err(_) => f64::NAN,
    }
}

pub fn resolve_literal_type_node(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16]) -> u32 {
    let literal = arena.get(node).node_field("literal").unwrap();
    let ln = arena.get(literal);
    match ln.kind {
        105 => reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false),
        111 => reg.literal_type_id(LiteralValue::Bool(true)),
        96 => reg.literal_type_id(LiteralValue::Bool(false)),
        8 => {
            let txt = ln.str_field("text").unwrap_or("");
            reg.literal_type_id(LiteralValue::Number(js_parse_float(txt)))
        }
        225 => {
            let txt = get_text(arena, literal, text);
            reg.literal_type_id(LiteralValue::Number(js_parse_float(&txt)))
        }
        _ => {
            let txt = get_text(arena, literal, text);
            reg.literal_type_id(LiteralValue::Str(txt))
        }
    }
}

pub(super) fn syntax_kind_name(kind: u16) -> &'static str {
    match kind {
        132 => "AnyKeyword",
        149 => "NumberKeyword",
        153 => "StringKeyword",
        135 => "BooleanKeyword",
        115 => "VoidKeyword",
        145 => "NeverKeyword",
        162 => "BigIntKeyword",
        157 => "UndefinedKeyword",
        105 => "NullKeyword",
        159 => "UnknownKeyword",
        154 => "SymbolKeyword",
        197 => "ThisType",
        150 => "ObjectKeyword",
        109 => "ThisKeyword",
        182 => "FirstTypeNode",
        205 => "LastTypeNode",
        190 => "OptionalType",
        191 => "RestType",
        194 => "ConditionalType",
        195 => "InferType",
        199 => "IndexedAccessType",
        200 => "MappedType",
        _ => "Unknown",
    }
}

pub(super) fn build_type_from_type_literal(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let file_id = ctx.declaring_file_id;
    let ns = ctx.declaring_namespace_sig_id;
    let num = reg.next_anonymous_class_number(file_id, ns);
    let name = format!("{}{}", crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX, num);
    let mut cls = crate::model::ark_class::ArkClass::new(file_id, ns);
    crate::frontend::arkts::builder::ark_class_builder::build_type_literal_to_ark_class(reg, arena, node, text, &mut cls, &name, ctx.type_literal_generics);
    if reg.abort_project_file {
        // TS throws out of the type-literal class build before the class is attached to its file.
        return reg.unknown_type_id();
    }
    let line_starts = crate::base::position::build_line_starts(text);
    let origin = if arena.get(node).pos == 0 && arena.get(node).end == 0 {
        crate::base::position::FullPosition::build_from_offsets(&line_starts, 0, 0)
    } else {
        crate::frontend::arkts::builder::method_builder::full_position_from_node(arena, node, text, &line_starts)
    };
    cls.set_origin_full_position(origin);
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    let mut wired = false;
    if let Some(ns_id) = ns {
        if ns_id >= 0 {
            if let Some(mut ns_model) = reg.namespace_sig_canonicalizer.get_model(ns_id as usize).cloned() {
                ns_model.add_ark_class(&cls);
                reg.register_namespace(ns_id, ns_model);
            } else if cls.get_class_sig_id() >= 0 {
                reg.pending_ns_class_ids.entry(ns_id).or_default().push(cls.get_class_sig_id() as u32);
            }
            wired = true;
        }
    }
    if !wired && file_id > 0 {
        if let Some(mut file) = reg.file_sig_canonicalizer.get_model(file_id as usize).cloned() {
            file.add_ark_class(&cls);
            reg.register_file(file_id, file);
            reg.record_file_class_add(file_id, cls.get_class_sig_id());
        }
    }
    let sig = cls.get_signature(reg).clone();
    reg.class_type_id(&sig, None)
}
