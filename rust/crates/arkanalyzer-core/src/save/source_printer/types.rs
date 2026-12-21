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

use crate::base::r#type::type_to_string;
use crate::model::ark_class::ArkClass;
use crate::registry::Registry;
use crate::scene::Scene;

pub(super) fn modifiers_to_string(modifiers: u32) -> String {
    crate::model::ark_base_model::modifiers2string_array(modifiers).join(" ")
}

fn qualified_class_name(reg: &Registry, class: &ArkClass) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut current = class.get_declaring_ark_namespace(reg);
    while let Some(namespace) = current {
        names.insert(0, namespace.get_name(reg));
        current = namespace
            .get_declaring_namespace_sig_id()
            .and_then(|id| reg.namespace_sig_canonicalizer.get_model(id as usize).cloned());
    }
    names.push(class.get_name(reg));
    names.join(".")
}

pub(super) fn type_to_source(reg: &Registry, type_id: u32) -> String {
    use crate::base::r#type::TypeData;
    match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        }) => class_type_to_source(reg, type_id, class_sig_id, temp_sig_id, real_generic_type_ids),
        Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) => function_type_to_source(reg, type_id, method_sig_id, temp_sig_id),
        Some(TypeData::Array { base_type_id, dimension, .. }) => array_type_to_source(reg, base_type_id, dimension),
        Some(TypeData::Generic { name, .. }) => name.clone(),
        Some(TypeData::Union { type_ids, .. }) => union_type_to_source(reg, &type_ids),
        Some(TypeData::Unknown) => "any".to_string(),
        _ => normalize_type_commas(&type_to_string(reg, type_id)),
    }
}

fn class_type_to_source(reg: &Registry, type_id: u32, class_sig_id: i32, temp_sig_id: Option<u32>, real_generic_type_ids: Option<Vec<u32>>) -> String {
    if let Some(class) = reg.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize) {
        if class.get_category() == crate::model::ark_class::class_category::TYPE_LITERAL {
            let fields: Vec<String> = class
                .get_fields(reg)
                .iter()
                .map(|field| format!("{}: {}", field.get_name(reg), type_to_source(reg, field.get_type_id(reg))))
                .collect();
            return format!("{{{}}}", fields.join(", "));
        }
        if class.get_name(reg).starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
            return "Object".to_string();
        }
    }
    let base = if let Some(temp_id) = temp_sig_id {
        reg.temp_class_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.class_name.clone())
    } else {
        reg.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize).map(|class| qualified_class_name(reg, class))
    };
    if let Some(base) = base {
        if let Some(ids) = real_generic_type_ids {
            if !ids.is_empty() {
                let args: Vec<String> = ids.iter().map(|&id| type_to_source(reg, id)).collect();
                return format!("{base}<{}>", args.join(", "));
            }
        }
        return base;
    }
    let fallback = normalize_type_commas(&type_to_string(reg, type_id));
    let last_segment = fallback.rsplit(['.', '/', ':']).find(|segment| !segment.trim().is_empty()).unwrap_or("").trim().to_string();
    if last_segment.is_empty() { String::new() } else { last_segment }
}

fn function_type_to_source(reg: &Registry, type_id: u32, method_sig_id: i32, temp_sig_id: Option<u32>) -> String {
    let signature = if method_sig_id >= 0 {
        reg.method_sig_canonicalizer.get(method_sig_id as usize)
    } else if let Some(temp_id) = temp_sig_id {
        let direct = reg.temp_method_sig_canonicalizer.get(temp_id as usize);
        direct.or_else(|| {
            let formal = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
            if formal >= 0 { reg.method_sig_canonicalizer.get(formal as usize) } else { None }
        })
    } else {
        None
    };
    if let Some(signature) = signature {
        if signature.method_sub_signature.method_name.starts_with(crate::base::names::synthetic::ANONYMOUS_METHOD_PREFIX) {
            return anonymous_function_type_to_source(reg, &signature);
        }
    }
    normalize_type_commas(&type_to_string(reg, type_id))
}

fn anonymous_function_type_to_source(reg: &Registry, signature: &crate::model::ark_signature::MethodSignature) -> String {
    let params: Vec<String> = signature
        .method_sub_signature
        .parameters
        .iter()
        .map(|parameter| {
            let mut text = parameter.name.clone();
            if parameter.optional {
                text.push('?');
            }
            let type_text = type_to_source(reg, parameter.type_id);
            if !type_text.is_empty() {
                text.push_str(&format!(": {type_text}"));
            }
            text
        })
        .collect();
    let return_text = type_to_source(reg, signature.method_sub_signature.return_type_id);
    format!("({}) => {return_text} ", params.join(", "))
}

fn array_type_to_source(reg: &Registry, base_type_id: u32, dimension: u32) -> String {
    let element = type_to_source(reg, base_type_id);
    if element.is_empty() {
        String::new()
    } else {
        let wrapped = match reg.type_canonicalizer.get(base_type_id) {
            Some(crate::base::r#type::TypeData::Union { .. }) | Some(crate::base::r#type::TypeData::Intersection { .. }) => format!("({element})"),
            _ => element,
        };
        format!("{wrapped}{}", "[]".repeat(dimension.max(1) as usize))
    }
}

fn union_type_to_source(reg: &Registry, type_ids: &[u32]) -> String {
    type_ids
        .iter()
        .map(|&id| {
            let text = type_to_source(reg, id);
            match reg.type_canonicalizer.get(id) {
                Some(crate::base::r#type::TypeData::Union { .. }) | Some(crate::base::r#type::TypeData::Intersection { .. }) if !text.is_empty() => format!("({text})"),
                _ => text,
            }
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<String>>()
        .join(" | ")
}

fn normalize_type_commas(text: &str) -> String {
    if !text.contains(',') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut quote: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(active) = quote {
            out.push(ch);
            if ch == active {
                quote = None;
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            out.push(ch);
            continue;
        }
        if ch == ',' {
            out.push(ch);
            if chars.peek() != Some(&' ') {
                out.push(' ');
            }
            continue;
        }
        out.push(ch);
    }
    out
}

pub(super) fn generic_name(reg: &Registry, type_id: u32) -> String {
    match reg.type_canonicalizer.get(type_id) {
        Some(crate::base::r#type::TypeData::Generic { name, .. }) => name.clone(),
        _ => type_to_source(reg, type_id),
    }
}

pub(super) fn local_type_is_anonymous(scene: &Scene, type_id: u32) -> bool {
    use crate::base::r#type::TypeData;
    let reg = &scene.registry;
    let Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) = reg.type_canonicalizer.get(type_id) else {
        return false;
    };
    if class_sig_id >= 0 {
        if let Some(class) = reg.class_sig_canonicalizer.get_model(class_sig_id as usize) {
            if class.get_category() == crate::model::ark_class::class_category::TYPE_LITERAL {
                return true;
            }
            if class.get_name(reg).starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
                return true;
            }
        }
    }
    if let Some(temp_id) = temp_sig_id {
        if let Some(signature) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
            if signature.class_name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
                return true;
            }
        }
    }
    false
}

pub(super) fn parse_declared_type_annotation(text: &str, name: &str) -> Option<String> {
    let mut rest = text.trim_start();
    if let Some(stripped) = rest.strip_prefix("export ") {
        rest = stripped.trim_start();
    }
    if let Some(stripped) = rest.strip_prefix("declare ") {
        rest = stripped.trim_start();
    }
    let rest = rest.strip_prefix("let ").or_else(|| rest.strip_prefix("const ")).or_else(|| rest.strip_prefix("var "))?;
    let rest = rest.trim_start().strip_prefix(name)?;
    let rest = rest.trim_start().strip_prefix(':')?;
    let chars: Vec<char> = rest.chars().collect();
    let mut depth = 0i32;
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            '<' | '(' | '[' | '{' => {
                depth += 1;
                out.push(ch);
            }
            '>' | ')' | ']' | '}' => {
                depth -= 1;
                out.push(ch);
            }
            '=' if depth == 0 && chars.get(index + 1) != Some(&'>') => break,
            ';' | ',' if depth == 0 => break,
            _ => out.push(ch),
        }
        index += 1;
    }
    let annotation = out.trim();
    if annotation.is_empty() { None } else { Some(annotation.to_string()) }
}

pub(super) fn parse_new_class_name(text: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(offset) = text[search_from..].find("new") {
        let start = search_from + offset;
        let before_ok = start == 0 || !matches!(text.as_bytes()[start - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'$');
        let after = &text[start + 3..];
        if before_ok && (after.starts_with(' ') || after.starts_with('\t')) {
            let tail = after.trim_start();
            let end = tail
                .char_indices()
                .find(|&(_, ch)| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || ch == '.'))
                .map_or(tail.len(), |(index, _)| index);
            let candidate = tail[..end].trim_end_matches('.');
            if !candidate.is_empty() {
                return Some(candidate.to_string());
            }
        }
        search_from = start + 3;
    }
    None
}
