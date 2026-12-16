use crate::common::consts::TEMP_TYPE_BASE;
use crate::common::registry::Registry;
use crate::common::ts_const::PROMISE;
use crate::utils::canonicalizer::CanonKey;
use crate::utils::hash_utils::{hash_combine_optional_u32, hash_combine_u32, hash_string32};
use crate::utils::type_utils::is_unclear as id_is_unclear;

#[derive(Clone, Debug, PartialEq)]
pub enum LiteralValue {
    Str(String),
    Number(f64),
    Bool(bool),
}

fn js_to_u32(n: f64) -> u32 {
    if !n.is_finite() || n == 0.0 {
        return 0;
    }
    let t = n.trunc();
    let m = t.rem_euclid(4294967296.0);
    m as u32
}

#[derive(Clone, Debug)]
pub enum TypeData {
    Any,
    Unknown,
    Boolean,
    Number,
    BigInt,
    String,
    Null,
    Undefined,
    Void,
    Never,
    Literal {
        literal: LiteralValue,
    },
    UnclearReference {
        name: String,
        real_generic_type_ids: Option<Vec<u32>>,
    },
    Union {
        type_ids: Vec<u32>,
        curr_type_id: u32,
    },
    Intersection {
        type_ids: Vec<u32>,
    },
    Array {
        base_type_id: u32,
        dimension: u32,
        readonly_flag: Option<bool>,
    },
    Tuple {
        type_ids: Vec<u32>,
        readonly_flag: Option<bool>,
    },
    Class {
        identity_sig_key: i32,
        class_sig_id: i32,
        temp_sig_id: Option<u32>,
        real_generic_type_ids: Option<Vec<u32>>,
    },
    Generic {
        name: String,
        default_type_id: Option<u32>,
        constraint_id: Option<u32>,
        index: u32,
    },
    Function {
        identity_sig_key: i32,
        method_sig_id: i32,
        temp_sig_id: Option<u32>,
        real_generic_type_ids: Option<Vec<u32>>,
    },
    Closure {
        identity_sig_key: i32,
        method_sig_id: i32,
        temp_sig_id: Option<u32>,
        real_generic_type_ids: Option<Vec<u32>>,
        lexical_env_type_id: u32,
    },
    Keyof {
        op_type_id: u32,
    },
    TypeQuery {
        op_is_local: bool,
        op_name: String,
        declaring_key: u32,
        generic_type_ids: Option<Vec<u32>>,
    },
    AliasType {
        method_sig_id: u32,
        alias_name: String,
        original_type_id: u32,
        generic_type_ids: Option<Vec<u32>>,
        real_generic_type_ids: Option<Vec<u32>>,
    },
    LexicalEnv {
        identity_sig_key: i32,
        method_sig_id: i32,
        temp_sig_id: Option<u32>,
        closures: Vec<(String, u32)>,
    },
}

pub fn container_sort_key(id: u32) -> i64 {
    if id < TEMP_TYPE_BASE { id as i64 } else { -((id - TEMP_TYPE_BASE) as i64) }
}

pub fn sorted_container_ids(ids: &[u32]) -> Vec<u32> {
    let mut v = ids.to_vec();
    v.sort_by_key(|&id| container_sort_key(id));
    v
}

fn type_id_array_equals(a: &Option<Vec<u32>>, b: &Option<Vec<u32>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

impl TypeData {
    pub fn is_unclear(&self, reg: &Registry) -> bool {
        match self {
            TypeData::Unknown | TypeData::UnclearReference { .. } | TypeData::Generic { .. } => true,
            TypeData::Union { type_ids, .. } | TypeData::Intersection { type_ids } | TypeData::Tuple { type_ids, .. } => type_ids.iter().any(|&id| id_is_unclear(id)),
            TypeData::Array { base_type_id, .. } => id_is_unclear(*base_type_id),
            TypeData::Keyof { op_type_id } => id_is_unclear(*op_type_id),
            TypeData::TypeQuery { .. } => true,
            TypeData::AliasType { original_type_id, .. } => id_is_unclear(*original_type_id),
            TypeData::Class {
                class_sig_id,
                temp_sig_id,
                real_generic_type_ids,
                ..
            } => {
                if temp_sig_id.is_some() || *class_sig_id == 0 {
                    return true;
                }
                if *class_sig_id > 0 {
                    if let Some(sig) = reg.class_sig_canonicalizer.get(*class_sig_id as usize) {
                        return sig.get_class_name() == PROMISE && real_generic_type_ids.is_none();
                    }
                }
                false
            }
            _ => false,
        }
    }

    #[allow(clippy::collapsible_match)]
    pub fn for_each_held_type_id(&self, reg: &Registry, f: &mut dyn FnMut(u32)) {
        match self {
            TypeData::UnclearReference { real_generic_type_ids, .. } | TypeData::Class { real_generic_type_ids, .. } => {
                if let Some(ids) = real_generic_type_ids {
                    for &id in ids {
                        for_each_held_type_id(reg, id, f);
                    }
                }
            }
            TypeData::Union { type_ids, curr_type_id } => {
                for &id in type_ids {
                    for_each_held_type_id(reg, id, f);
                }
                for_each_held_type_id(reg, *curr_type_id, f);
            }
            TypeData::Intersection { type_ids } | TypeData::Tuple { type_ids, .. } => {
                for &id in type_ids {
                    for_each_held_type_id(reg, id, f);
                }
            }
            TypeData::Array { base_type_id, .. } => for_each_held_type_id(reg, *base_type_id, f),
            TypeData::Keyof { op_type_id } => for_each_held_type_id(reg, *op_type_id, f),
            TypeData::TypeQuery { generic_type_ids, .. } => {
                if let Some(ids) = generic_type_ids {
                    for &id in ids {
                        for_each_held_type_id(reg, id, f);
                    }
                }
            }
            TypeData::AliasType {
                original_type_id,
                generic_type_ids,
                real_generic_type_ids,
                ..
            } => {
                for_each_held_type_id(reg, *original_type_id, f);
                if let Some(ids) = generic_type_ids {
                    for &id in ids {
                        for_each_held_type_id(reg, id, f);
                    }
                }
                if let Some(ids) = real_generic_type_ids {
                    for &id in ids {
                        for_each_held_type_id(reg, id, f);
                    }
                }
            }
            TypeData::Generic { default_type_id, constraint_id, .. } => {
                if let Some(id) = default_type_id {
                    for_each_held_type_id(reg, *id, f);
                }
                if let Some(id) = constraint_id {
                    for_each_held_type_id(reg, *id, f);
                }
            }
            TypeData::Function { real_generic_type_ids, .. } => {
                if let Some(ids) = real_generic_type_ids {
                    for &id in ids {
                        for_each_held_type_id(reg, id, f);
                    }
                }
            }
            TypeData::Closure {
                real_generic_type_ids,
                lexical_env_type_id,
                ..
            } => {
                if let Some(ids) = real_generic_type_ids {
                    for &id in ids {
                        for_each_held_type_id(reg, id, f);
                    }
                }
                for_each_held_type_id(reg, *lexical_env_type_id, f);
            }
            _ => {}
        }
    }
}

pub fn for_each_held_type_id(reg: &Registry, type_id: u32, f: &mut dyn FnMut(u32)) {
    f(type_id);
    if let Some(t) = reg.type_canonicalizer.get(type_id) {
        t.for_each_held_type_id(reg, f);
    }
}

fn can_participate_in_cycle(t: &TypeData) -> bool {
    matches!(
        t,
        TypeData::UnclearReference { .. }
            | TypeData::Union { .. }
            | TypeData::Intersection { .. }
            | TypeData::Array { .. }
            | TypeData::Tuple { .. }
            | TypeData::Class { .. }
            | TypeData::Generic { .. }
            | TypeData::Function { .. }
            | TypeData::Closure { .. }
            | TypeData::Keyof { .. }
            | TypeData::TypeQuery { .. }
            | TypeData::AliasType { .. }
    )
}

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
            crate::common::ts_const::UNKNOWN_KEYWORD.to_string()
        }
        _ => crate::common::ts_const::UNKNOWN_KEYWORD.to_string(),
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
        TypeData::UnclearReference { name, real_generic_type_ids } => {
            format!("{}{}", name, generics_suffix(reg, real_generic_type_ids, visited, ","))
        }
        TypeData::Union { type_ids, .. } => {
            let parts: Vec<String> = type_ids.iter().map(|&id| paren_if_container(reg, id, visited)).collect();
            parts.join("|")
        }
        TypeData::Intersection { type_ids } => {
            let parts: Vec<String> = type_ids.iter().map(|&id| paren_if_container(reg, id, visited)).collect();
            parts.join("&")
        }
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => {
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
        TypeData::Tuple { type_ids, readonly_flag } => {
            let parts: Vec<String> = type_ids.iter().map(|&id| child_str(reg, id, visited)).collect();
            let inner = format!("[{}]", parts.join(", "));
            if *readonly_flag == Some(true) { format!("readonly {inner}") } else { inner }
        }
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => {
            let sig_str = class_signature_string(reg, *class_sig_id, *temp_sig_id);
            format!("{}{}", sig_str, generics_suffix(reg, real_generic_type_ids, visited, ","))
        }
        TypeData::Generic {
            name, default_type_id, constraint_id, ..
        } => {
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
        TypeData::Function { method_sig_id, temp_sig_id, .. } => match resolve_method_signature(reg, *method_sig_id, *temp_sig_id) {
            Some(sig) => {
                let sub = &sig.method_sub_signature;
                let param_strs: Vec<String> = sub.parameters.iter().map(|p| child_str(reg, p.type_id, visited)).collect();
                let method_part = format!("{}{}({})", if sub.static_flag { "[static]" } else { "" }, sub.method_name, param_strs.join(", "));
                format!("{}.{}", sig.declaring_class_string(reg), method_part)
            }
            None => String::new(),
        },
        TypeData::Closure { method_sig_id, temp_sig_id, .. } => match resolve_method_signature(reg, *method_sig_id, *temp_sig_id) {
            Some(sig) => {
                let sub = &sig.method_sub_signature;
                let param_strs: Vec<String> = sub.parameters.iter().map(|p| child_str(reg, p.type_id, visited)).collect();
                let method_part = format!("{}{}({})", if sub.static_flag { "[static]" } else { "" }, sub.method_name, param_strs.join(", "));
                format!("closures: {}.{}", sig.declaring_class_string(reg), method_part)
            }
            None => String::new(),
        },
        TypeData::Keyof { op_type_id } => {
            format!("keyof {}", format_operand(reg, *op_type_id, visited))
        }
        TypeData::TypeQuery {
            op_is_local,
            op_name,
            generic_type_ids,
            ..
        } => {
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
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            generic_type_ids,
            real_generic_type_ids,
            ..
        } => {
            let method_str = reg.method_sig_canonicalizer.get(*method_sig_id as usize).map(|s| s.to_string_repr(reg)).unwrap_or_default();
            let has_real = real_generic_type_ids.as_ref().map(|ids| !ids.is_empty()).unwrap_or(false);
            let suffix = if has_real {
                generics_suffix(reg, real_generic_type_ids, visited, ",")
            } else {
                generics_suffix(reg, generic_type_ids, visited, ",")
            };
            format!("{}#{}{}", method_str, alias_name, suffix)
        }
        TypeData::LexicalEnv { closures, .. } => {
            format!("[{}]", closures.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>().join(", "))
        }
    }
}

fn resolve_method_signature(reg: &Registry, method_sig_id: i32, temp_sig_id: Option<u32>) -> Option<crate::model::ark_signature::MethodSignature> {
    if method_sig_id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(method_sig_id as usize) {
            return Some(sig);
        }
    }
    if let Some(temp_id) = temp_sig_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return Some(sig);
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                return Some(sig);
            }
        }
    }
    None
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
            for id in 0..reg.class_sig_canonicalizer.size() {
                if let Some(candidate) = reg.class_sig_canonicalizer.get(id) {
                    if candidate.class_name == sig.class_name && candidate.declaring_file_sig_id > 0 {
                        return candidate.to_string_repr(reg);
                    }
                }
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

fn resolve_class_signature(reg: &Registry, class_sig_id: i32, temp_sig_id: Option<u32>) -> Option<crate::model::ark_signature::ClassSignature> {
    if class_sig_id >= 0 {
        if let Some(sig) = reg.class_sig_canonicalizer.get(class_sig_id as usize) {
            return Some(sig);
        }
    }
    if let Some(temp_id) = temp_sig_id {
        if let Some(sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
            return Some(sig);
        }
        let formal_id = reg.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.class_sig_canonicalizer.get(formal_id as usize) {
                return Some(sig);
            }
        }
    }
    None
}

pub fn replace_type_with_real(reg: &mut Registry, id: u32, real: Option<&[u32]>, visited: &mut Vec<u32>) -> u32 {
    if visited.contains(&id) {
        return id;
    }
    visited.push(id);
    let t = match reg.type_canonicalizer.get(id) {
        Some(t) => t.clone(),
        None => return id,
    };
    match t {
        TypeData::Generic {
            index,
            default_type_id,
            constraint_id,
            ..
        } => real.and_then(|r| r.get(index as usize).copied()).or(default_type_id).or(constraint_id).unwrap_or(id),
        TypeData::Any => real.and_then(|r| r.first().copied()).unwrap_or(id),
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => {
            let replaced = match real_generic_type_ids {
                Some(ids) => ids.iter().map(|&g| replace_type_with_real(reg, g, real, visited)).collect::<Vec<u32>>(),
                None => match real {
                    Some(r) => r.to_vec(),
                    None => return id,
                },
            };
            if replaced.is_empty() {
                return id;
            }
            match resolve_class_signature(reg, class_sig_id, temp_sig_id) {
                Some(sig) => reg.class_type_id(&sig, Some(replaced)),
                None => id,
            }
        }
        TypeData::Function {
            method_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => {
            let replaced = match real_generic_type_ids {
                Some(ids) => ids.iter().map(|&g| replace_type_with_real(reg, g, real, visited)).collect::<Vec<u32>>(),
                None => match real {
                    Some(r) => r.to_vec(),
                    None => return id,
                },
            };
            if replaced.is_empty() {
                return id;
            }
            match resolve_method_signature(reg, method_sig_id, temp_sig_id) {
                Some(sig) => reg.function_type_id(&sig, Some(replaced)),
                None => id,
            }
        }
        TypeData::Closure {
            method_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            lexical_env_type_id,
            ..
        } => {
            let replaced = match real_generic_type_ids {
                Some(ids) => ids.iter().map(|&g| replace_type_with_real(reg, g, real, visited)).collect::<Vec<u32>>(),
                None => match real {
                    Some(r) => r.to_vec(),
                    None => return id,
                },
            };
            if replaced.is_empty() {
                return id;
            }
            match resolve_method_signature(reg, method_sig_id, temp_sig_id) {
                Some(sig) => reg.closure_type_id(&sig, Some(replaced), lexical_env_type_id),
                None => id,
            }
        }
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            real_generic_type_ids,
        } => {
            let real = match real {
                Some(r) => r,
                None => return id,
            };
            let new_original = replace_type_with_real(reg, original_type_id, Some(real), visited);
            let replaced_real = match real_generic_type_ids {
                Some(ids) => ids
                    .iter()
                    .map(|&g| {
                        let mut fresh = Vec::new();
                        replace_type_with_real(reg, g, Some(real), &mut fresh)
                    })
                    .collect::<Vec<u32>>(),
                None => real.to_vec(),
            };
            if replaced_real.is_empty() {
                return id;
            }
            reg.alias_type_id(method_sig_id, &alias_name, new_original, generic_type_ids, Some(replaced_real))
        }
        TypeData::Union { type_ids, curr_type_id } => {
            let real = match real {
                Some(r) => r,
                None => return id,
            };
            fn flatten(reg: &Registry, id: u32, acc: &mut Vec<u32>) {
                match reg.type_canonicalizer.get(id) {
                    Some(TypeData::Union { type_ids, .. }) => {
                        for m in type_ids {
                            flatten(reg, m, acc);
                        }
                    }
                    _ => acc.push(id),
                }
            }
            let mut flat = Vec::new();
            for &m in &type_ids {
                flatten(reg, m, &mut flat);
            }
            let replaced: Vec<u32> = flat.iter().map(|&m| replace_type_with_real(reg, m, Some(real), visited)).collect();
            let new_curr = replace_type_with_real(reg, curr_type_id, Some(real), visited);
            reg.union_type_id(&replaced, new_curr)
        }
        TypeData::Intersection { type_ids } => {
            let real = match real {
                Some(r) => r,
                None => return id,
            };
            let replaced: Vec<u32> = type_ids.iter().map(|&m| replace_type_with_real(reg, m, Some(real), visited)).collect();
            reg.intersection_type_id(&replaced)
        }
        TypeData::Array { base_type_id, dimension, .. } => {
            let real = match real {
                Some(r) => r,
                None => return id,
            };
            let new_base = replace_type_with_real(reg, base_type_id, Some(real), visited);
            reg.array_type_id(new_base, dimension, None)
        }
        TypeData::Tuple { type_ids, .. } => {
            let real = match real {
                Some(r) => r,
                None => return id,
            };
            let replaced: Vec<u32> = type_ids.iter().map(|&m| replace_type_with_real(reg, m, Some(real), visited)).collect();
            reg.tuple_type_id(&replaced, None)
        }
        _ => id,
    }
}

impl CanonKey for TypeData {
    fn get_hash_code(&self) -> u32 {
        match self {
            TypeData::Any => hash_string32("AnyType"),
            TypeData::Unknown => hash_string32("UnknownType"),
            TypeData::Boolean => hash_string32("BooleanType"),
            TypeData::Number => hash_string32("NumberType"),
            TypeData::BigInt => hash_string32("BigIntType"),
            TypeData::String => hash_string32("StringType"),
            TypeData::Null => hash_string32("NullType"),
            TypeData::Undefined => hash_string32("UndefinedType"),
            TypeData::Void => hash_string32("VoidType"),
            TypeData::Never => hash_string32("NeverType"),
            TypeData::Literal { literal } => {
                let h = hash_string32("LiteralType");
                match literal {
                    LiteralValue::Str(s) => hash_combine_u32(hash_combine_u32(h, 0), hash_string32(s)),
                    LiteralValue::Number(n) => hash_combine_u32(hash_combine_u32(h, 1), js_to_u32(*n)),
                    LiteralValue::Bool(b) => hash_combine_u32(hash_combine_u32(h, 2), if *b { 1 } else { 0 }),
                }
            }
            TypeData::UnclearReference { name, real_generic_type_ids } => {
                let mut h = hash_combine_u32(hash_string32("UnclearReferenceType"), hash_string32(name));
                if let Some(ids) = real_generic_type_ids {
                    h = hash_combine_u32(h, ids.len() as u32);
                    for &id in ids {
                        h = hash_combine_u32(h, id);
                    }
                }
                h
            }
            TypeData::Union { type_ids, curr_type_id } => {
                let mut h = hash_combine_u32(hash_string32("UnionType"), type_ids.len() as u32);
                for &id in type_ids {
                    h = hash_combine_u32(h, id);
                }
                hash_combine_u32(h, *curr_type_id)
            }
            TypeData::Intersection { type_ids } => {
                let mut h = hash_combine_u32(hash_string32("IntersectionType"), type_ids.len() as u32);
                for &id in type_ids {
                    h = hash_combine_u32(h, id);
                }
                h
            }
            TypeData::Array {
                base_type_id,
                dimension,
                readonly_flag,
            } => {
                let mut h = hash_combine_u32(hash_string32("ArrayType"), *base_type_id);
                h = hash_combine_u32(h, *dimension);
                if *readonly_flag == Some(true) {
                    h = hash_combine_u32(h, 1);
                }
                h
            }
            TypeData::Tuple { type_ids, readonly_flag } => {
                let mut h = hash_combine_u32(hash_string32("TupleType"), type_ids.len() as u32);
                for &id in type_ids {
                    h = hash_combine_u32(h, id);
                }
                if *readonly_flag == Some(true) {
                    h = hash_combine_u32(h, 1);
                }
                h
            }
            TypeData::Class {
                identity_sig_key,
                real_generic_type_ids,
                ..
            } => {
                let mut h = hash_combine_u32(hash_string32("ClassType"), *identity_sig_key as u32);
                if let Some(ids) = real_generic_type_ids {
                    h = hash_combine_u32(h, ids.len() as u32);
                    for &id in ids {
                        h = hash_combine_u32(h, id);
                    }
                }
                h
            }
            TypeData::Generic {
                name,
                default_type_id,
                constraint_id,
                index,
            } => {
                let h = hash_combine_u32(hash_string32("GenericType"), hash_string32(name));
                let h = hash_combine_optional_u32(h, *default_type_id);
                let h = hash_combine_optional_u32(h, *constraint_id);
                hash_combine_u32(h, *index)
            }
            TypeData::Function {
                identity_sig_key,
                real_generic_type_ids,
                ..
            } => {
                let mut h = hash_combine_u32(hash_string32("FunctionType"), *identity_sig_key as u32);
                if let Some(ids) = real_generic_type_ids {
                    h = hash_combine_u32(h, ids.len() as u32);
                    for &id in ids {
                        h = hash_combine_u32(h, id);
                    }
                }
                h
            }
            TypeData::Closure {
                identity_sig_key,
                real_generic_type_ids,
                lexical_env_type_id,
                ..
            } => {
                let mut h = hash_combine_u32(hash_string32("FunctionType"), *identity_sig_key as u32);
                if let Some(ids) = real_generic_type_ids {
                    h = hash_combine_u32(h, ids.len() as u32);
                    for &id in ids {
                        h = hash_combine_u32(h, id);
                    }
                }
                hash_combine_u32(h, *lexical_env_type_id)
            }
            TypeData::Keyof { op_type_id } => hash_combine_u32(hash_string32("KeyofTypeExpr"), *op_type_id),
            TypeData::TypeQuery {
                op_is_local,
                op_name,
                declaring_key,
                generic_type_ids,
            } => {
                let projection = if *op_is_local {
                    hash_combine_u32(hash_combine_u32(1, *declaring_key), hash_string32(op_name))
                } else {
                    hash_combine_u32(2, hash_string32(op_name))
                };
                let mut h = hash_combine_u32(hash_string32("TypeQueryExpr"), projection);
                if let Some(ids) = generic_type_ids {
                    h = hash_combine_u32(h, ids.len() as u32);
                    for &id in ids {
                        h = hash_combine_u32(h, id);
                    }
                }
                h
            }
            TypeData::AliasType {
                method_sig_id,
                alias_name,
                original_type_id,
                real_generic_type_ids,
                ..
            } => {
                let mut h = hash_combine_u32(hash_string32("AliasTypeExpr"), *method_sig_id);
                h = hash_combine_u32(h, hash_string32(alias_name));
                h = hash_combine_u32(h, *original_type_id);
                if let Some(ids) = real_generic_type_ids {
                    h = hash_combine_u32(h, ids.len() as u32);
                    for &id in ids {
                        h = hash_combine_u32(h, id);
                    }
                }
                h
            }
            TypeData::LexicalEnv { identity_sig_key, .. } => hash_combine_u32(hash_string32("LexicalEnvType"), *identity_sig_key as u32),
        }
    }

    fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (TypeData::Any, TypeData::Any)
            | (TypeData::Unknown, TypeData::Unknown)
            | (TypeData::Boolean, TypeData::Boolean)
            | (TypeData::Number, TypeData::Number)
            | (TypeData::BigInt, TypeData::BigInt)
            | (TypeData::String, TypeData::String)
            | (TypeData::Null, TypeData::Null)
            | (TypeData::Undefined, TypeData::Undefined)
            | (TypeData::Void, TypeData::Void)
            | (TypeData::Never, TypeData::Never) => true,
            (TypeData::Literal { literal: a }, TypeData::Literal { literal: b }) => a == b,
            (TypeData::UnclearReference { name: an, real_generic_type_ids: ai }, TypeData::UnclearReference { name: bn, real_generic_type_ids: bi }) => an == bn && type_id_array_equals(ai, bi),
            (TypeData::Union { type_ids: ai, curr_type_id: ac }, TypeData::Union { type_ids: bi, curr_type_id: bc }) => ac == bc && ai == bi,
            (TypeData::Intersection { type_ids: ai }, TypeData::Intersection { type_ids: bi }) => ai == bi,
            (
                TypeData::Array {
                    base_type_id: ab,
                    dimension: ad,
                    readonly_flag: ar,
                },
                TypeData::Array {
                    base_type_id: bb,
                    dimension: bd,
                    readonly_flag: br,
                },
            ) => ab == bb && ad == bd && (*ar == Some(true)) == (*br == Some(true)),
            (TypeData::Tuple { type_ids: ai, readonly_flag: ar }, TypeData::Tuple { type_ids: bi, readonly_flag: br }) => (*ar == Some(true)) == (*br == Some(true)) && ai == bi,
            (
                TypeData::Class {
                    identity_sig_key: ak,
                    real_generic_type_ids: ai,
                    ..
                },
                TypeData::Class {
                    identity_sig_key: bk,
                    real_generic_type_ids: bi,
                    ..
                },
            ) => ak == bk && type_id_array_equals(ai, bi),
            (
                TypeData::Generic {
                    name: an,
                    default_type_id: ad,
                    constraint_id: ac,
                    index: ai,
                },
                TypeData::Generic {
                    name: bn,
                    default_type_id: bd,
                    constraint_id: bc,
                    index: bi,
                },
            ) => an == bn && ai == bi && ad == bd && ac == bc,
            (
                TypeData::Function {
                    identity_sig_key: ak,
                    real_generic_type_ids: ai,
                    ..
                },
                TypeData::Function {
                    identity_sig_key: bk,
                    real_generic_type_ids: bi,
                    ..
                },
            ) => ak == bk && type_id_array_equals(ai, bi),
            (
                TypeData::Closure {
                    identity_sig_key: ak,
                    real_generic_type_ids: ai,
                    lexical_env_type_id: al,
                    ..
                },
                TypeData::Closure {
                    identity_sig_key: bk,
                    real_generic_type_ids: bi,
                    lexical_env_type_id: bl,
                    ..
                },
            ) => ak == bk && al == bl && type_id_array_equals(ai, bi),
            (TypeData::Keyof { op_type_id: a }, TypeData::Keyof { op_type_id: b }) => a == b,
            (
                TypeData::TypeQuery {
                    op_is_local: al,
                    op_name: an,
                    declaring_key: ad,
                    generic_type_ids: ai,
                },
                TypeData::TypeQuery {
                    op_is_local: bl,
                    op_name: bn,
                    declaring_key: bd,
                    generic_type_ids: bi,
                },
            ) => al == bl && an == bn && ad == bd && type_id_array_equals(ai, bi),
            (
                TypeData::AliasType {
                    method_sig_id: am,
                    alias_name: an,
                    original_type_id: ao,
                    real_generic_type_ids: ar,
                    ..
                },
                TypeData::AliasType {
                    method_sig_id: bm,
                    alias_name: bn,
                    original_type_id: bo,
                    real_generic_type_ids: br,
                    ..
                },
            ) => am == bm && an == bn && ao == bo && type_id_array_equals(ar, br),
            (TypeData::LexicalEnv { identity_sig_key: a, .. }, TypeData::LexicalEnv { identity_sig_key: b, .. }) => a == b,
            _ => false,
        }
    }
}
