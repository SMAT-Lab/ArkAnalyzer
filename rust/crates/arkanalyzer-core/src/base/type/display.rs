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

use super::model::LiteralValue;
use super::model::TypeData;
use super::model::can_participate_in_cycle;
use super::resolve::resolve_method_signature;
use crate::registry::Registry;

fn display_name_for_cycle(t: &TypeData, reg: &Registry) -> String {
    match t {
        TypeData::UnclearReference { name, .. } => name.clone(),
        TypeData::Generic { name, .. } => name.clone(),
        TypeData::AliasType { alias_name, .. } => alias_name.clone(),
        TypeData::Class { class_sig_id, .. } => {
            if *class_sig_id >= 0 {
                if let Some(sig) = reg.class_sig_canonicalizer.get(*class_sig_id as usize) {
                    return sig.to_string_repr(reg);
                }
            }
            crate::base::names::source::UNKNOWN_KEYWORD.to_string()
        }
        _ => crate::base::names::source::UNKNOWN_KEYWORD.to_string(),
    }
}

fn literal_to_string(l: &LiteralValue) -> String {
    match l {
        LiteralValue::Str(s) => s.clone(),
        LiteralValue::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        LiteralValue::Number(n) => format!("{n}"),
    }
}

pub fn type_to_string(reg: &Registry, type_id: u32) -> String {
    type_to_string_with_visited(reg, type_id, &mut Vec::new())
}

pub fn type_to_string_with_visited(reg: &Registry, type_id: u32, visited: &mut Vec<u32>) -> String {
    let t = reg.type_canonicalizer.get(type_id).unwrap_or(TypeData::Unknown);
    let cycle = can_participate_in_cycle(&t);
    if cycle && visited.contains(&type_id) {
        return display_name_for_cycle(&t, reg);
    }
    if cycle {
        visited.push(type_id);
    }
    let s = type_get_string(&t, reg, visited);
    if cycle {
        visited.pop();
    }
    s
}

fn child_str(reg: &Registry, id: u32, visited: &mut Vec<u32>) -> String {
    type_to_string_with_visited(reg, id, visited)
}

fn format_operand(reg: &Registry, id: u32, visited: &mut Vec<u32>) -> String {
    if let Some(TypeData::UnclearReference { name, .. }) = reg.type_canonicalizer.get(id) {
        if let Some(found) = class_string_by_name(reg, &name) {
            return found;
        }
    }
    paren_if_container(reg, id, visited)
}

pub(crate) fn class_string_by_name(reg: &Registry, name: &str) -> Option<String> {
    for id in 0..reg.class_sig_canonicalizer.size() {
        let Some(candidate) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if candidate.class_name == name && candidate.declaring_file_sig_id > 0 {
            return Some(candidate.to_string_repr(reg));
        }
    }
    None
}

fn paren_if_container(reg: &Registry, id: u32, visited: &mut Vec<u32>) -> String {
    let s = child_str(reg, id, visited);
    let t = reg.type_canonicalizer.get(id).unwrap_or(TypeData::Unknown);
    if matches!(t, TypeData::Union { .. } | TypeData::Intersection { .. }) {
        format!("({s})")
    } else {
        s
    }
}

fn generics_suffix(reg: &Registry, ids: &Option<Vec<u32>>, visited: &mut Vec<u32>, sep: &str) -> String {
    if let Some(ids) = ids {
        if !ids.is_empty() {
            let parts: Vec<String> = ids.iter().map(|&id| child_str(reg, id, visited)).collect();
            return format!("<{}>", parts.join(sep));
        }
    }
    String::new()
}

fn type_get_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    match t {
        TypeData::Any => "any".to_string(),
        TypeData::Unknown => "unknown".to_string(),
        TypeData::Boolean => "boolean".to_string(),
        TypeData::Number => "number".to_string(),
        TypeData::BigInt => "bigint".to_string(),
        TypeData::String => "string".to_string(),
        TypeData::Null => "null".to_string(),
        TypeData::Undefined => "undefined".to_string(),
        TypeData::Void => "void".to_string(),
        TypeData::Never => "never".to_string(),
        TypeData::Literal { literal } => literal_to_string(literal),
        TypeData::UnclearReference { .. } => unclear_reference_type_to_string(t, reg, visited),
        TypeData::Union { .. } => container_types_to_string(t, reg, visited, "|"),
        TypeData::Intersection { .. } => container_types_to_string(t, reg, visited, "&"),
        TypeData::Array { .. } => array_type_to_string(t, reg, visited),
        TypeData::Tuple { .. } => tuple_type_to_string(t, reg, visited),
        TypeData::Class { .. } => class_type_to_string(t, reg, visited),
        TypeData::Generic { .. } => generic_type_to_string(t, reg, visited),
        TypeData::Function { .. } => method_type_to_string(t, reg, visited, ""),
        TypeData::Closure { .. } => method_type_to_string(t, reg, visited, "closures: "),
        TypeData::Keyof { .. } => keyof_type_to_string(t, reg, visited),
        TypeData::TypeQuery { .. } => type_query_type_to_string(t, reg, visited),
        TypeData::AliasType { .. } => alias_type_to_string(t, reg, visited),
        TypeData::AnnotationNamespace { .. } => annotation_namespace_type_to_string(t, reg),
        TypeData::LexicalEnv { .. } => lexical_env_type_to_string(t),
        TypeData::EnumValue { .. } => enum_value_type_to_string(t, reg),
    }
}

fn unclear_reference_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::UnclearReference { name, real_generic_type_ids } = t else {
        return String::new();
    };
    format!("{}{}", name, generics_suffix(reg, real_generic_type_ids, visited, ","))
}

fn container_types_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>, separator: &str) -> String {
    let type_ids = match t {
        TypeData::Union { type_ids, .. } | TypeData::Intersection { type_ids } => type_ids,
        _ => return String::new(),
    };
    let parts: Vec<String> = type_ids.iter().map(|&id| paren_if_container(reg, id, visited)).collect();
    parts.join(separator)
}

fn array_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::Array {
        base_type_id,
        dimension,
        readonly_flag,
    } = t
    else {
        return String::new();
    };
    let mut s = String::new();
    if *readonly_flag == Some(true) {
        s.push_str("readonly ");
    }
    s.push_str(&paren_if_container(reg, *base_type_id, visited));
    for _ in 0..*dimension {
        s.push_str("[]");
    }
    s
}

fn tuple_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::Tuple { type_ids, readonly_flag } = t else {
        return String::new();
    };
    let parts: Vec<String> = type_ids.iter().map(|&id| child_str(reg, id, visited)).collect();
    let inner = format!("[{}]", parts.join(", "));
    if *readonly_flag == Some(true) { format!("readonly {inner}") } else { inner }
}

fn class_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::Class {
        class_sig_id,
        temp_sig_id,
        real_generic_type_ids,
        ..
    } = t
    else {
        return String::new();
    };
    let sig_str = class_signature_string(reg, *class_sig_id, *temp_sig_id);
    format!("{}{}", sig_str, generics_suffix(reg, real_generic_type_ids, visited, ","))
}

fn generic_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::Generic {
        name, default_type_id, constraint_id, ..
    } = t
    else {
        return String::new();
    };
    let mut s = name.clone();
    if let Some(cid) = constraint_id {
        s.push_str(" extends ");
        s.push_str(&child_str(reg, *cid, visited));
    }
    if let Some(did) = default_type_id {
        s.push_str(" = ");
        s.push_str(&child_str(reg, *did, visited));
    }
    s
}

fn method_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>, prefix: &str) -> String {
    let (method_sig_id, temp_sig_id) = match t {
        TypeData::Function { method_sig_id, temp_sig_id, .. } | TypeData::Closure { method_sig_id, temp_sig_id, .. } => (method_sig_id, temp_sig_id),
        _ => return String::new(),
    };
    let Some(sig) = resolve_method_signature(reg, *method_sig_id, *temp_sig_id) else {
        return String::new();
    };
    let sub = &sig.method_sub_signature;
    let param_strs: Vec<String> = sub.parameters.iter().map(|p| child_str(reg, p.type_id, visited)).collect();
    let method_part = format!("{}{}({})", if sub.static_flag { "[static]" } else { "" }, sub.method_name, param_strs.join(", "));
    format!("{}{}.{}", prefix, sig.declaring_class_string(reg), method_part)
}

fn keyof_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::Keyof { op_type_id } = t else {
        return String::new();
    };
    format!("keyof {}", format_operand(reg, *op_type_id, visited))
}

fn type_query_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::TypeQuery {
        op_is_local,
        op_name,
        generic_type_ids,
        ..
    } = t
    else {
        return String::new();
    };
    if *op_is_local && op_name.is_empty() {
        "typeof unknown".to_string()
    } else {
        let display_name = if op_name.contains(": ") {
            op_name.clone()
        } else {
            op_name.rsplit('.').next().unwrap_or(op_name).to_string()
        };
        format!("typeof {}{}", display_name, generics_suffix(reg, generic_type_ids, visited, ","))
    }
}

fn alias_type_to_string(t: &TypeData, reg: &Registry, visited: &mut Vec<u32>) -> String {
    let TypeData::AliasType {
        method_sig_id,
        alias_name,
        generic_type_ids,
        real_generic_type_ids,
        ..
    } = t
    else {
        return String::new();
    };
    let method_str = reg.method_sig_canonicalizer.get(*method_sig_id as usize).map(|s| s.to_string_repr(reg)).unwrap_or_default();
    let has_real = real_generic_type_ids.as_ref().map(|ids| !ids.is_empty()).unwrap_or(false);
    let suffix = if has_real {
        generics_suffix(reg, real_generic_type_ids, visited, ",")
    } else {
        generics_suffix(reg, generic_type_ids, visited, ",")
    };
    format!("{}#{}{}", method_str, alias_name, suffix)
}

fn annotation_namespace_type_to_string(t: &TypeData, reg: &Registry) -> String {
    let TypeData::AnnotationNamespace { namespace_sig_id } = t else {
        return String::new();
    };
    reg.namespace_sig_canonicalizer
        .get(*namespace_sig_id as usize)
        .map(|signature| signature.namespace_name.clone())
        .unwrap_or_default()
}

fn lexical_env_type_to_string(t: &TypeData) -> String {
    let TypeData::LexicalEnv { closures, .. } = t else {
        return String::new();
    };
    format!("[{}]", closures.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>().join(", "))
}

fn enum_value_type_to_string(t: &TypeData, reg: &Registry) -> String {
    let TypeData::EnumValue { field_sig_id, temp_field_sig_id } = t else {
        return String::new();
    };
    let signature = if *field_sig_id > 0 {
        reg.field_sig_canonicalizer.get(*field_sig_id as usize)
    } else {
        temp_field_sig_id.and_then(|id| reg.temp_field_sig_canonicalizer.get(id as usize))
    };
    signature.map(|sig| sig.to_string_repr(reg)).unwrap_or_default()
}

fn class_signature_string(reg: &Registry, class_sig_id: i32, temp_sig_id: Option<u32>) -> String {
    if class_sig_id >= 0 {
        if let Some(sig) = reg.class_sig_canonicalizer.get(class_sig_id as usize) {
            return sig.to_string_repr(reg);
        }
    }
    if let Some(temp_id) = temp_sig_id {
        if let Some(sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
            if sig.class_name.starts_with('%') {
                return sig.to_string_repr(reg);
            }
            return sig.to_string_repr(reg);
        }
        let formal_id = reg.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.class_sig_canonicalizer.get(formal_id as usize) {
                return sig.to_string_repr(reg);
            }
        }
    }
    String::new()
}
