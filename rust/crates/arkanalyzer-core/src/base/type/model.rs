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

use crate::base::names::synthetic::TEMP_TYPE_BASE;
use crate::registry::Registry;
use crate::utils::canonicalizer::CanonKey;
use crate::utils::hash_utils::{hash_combine_optional_u32, hash_combine_u32, hash_string32};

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
    AnnotationNamespace {
        namespace_sig_id: i32,
    },
    LexicalEnv {
        identity_sig_key: i32,
        method_sig_id: i32,
        temp_sig_id: Option<u32>,
        closures: Vec<(String, u32)>,
    },
    EnumValue {
        field_sig_id: i32,
        temp_field_sig_id: Option<u32>,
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

pub fn for_each_held_type_id(reg: &Registry, type_id: u32, f: &mut dyn FnMut(u32)) {
    f(type_id);
    if let Some(t) = reg.type_canonicalizer.get(type_id) {
        t.for_each_held_type_id(reg, f);
    }
}

pub(super) fn can_participate_in_cycle(t: &TypeData) -> bool {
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

fn for_each_optional_type_ids(reg: &Registry, ids: Option<&Vec<u32>>, f: &mut dyn FnMut(u32)) {
    if let Some(ids) = ids {
        for &id in ids {
            for_each_held_type_id(reg, id, f);
        }
    }
}

impl TypeData {
    #[allow(clippy::collapsible_match)]
    pub fn for_each_held_type_id(&self, reg: &Registry, f: &mut dyn FnMut(u32)) {
        match self {
            TypeData::UnclearReference { real_generic_type_ids, .. } | TypeData::Class { real_generic_type_ids, .. } => {
                for_each_optional_type_ids(reg, real_generic_type_ids.as_ref(), f);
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
                for_each_optional_type_ids(reg, generic_type_ids.as_ref(), f);
            }
            TypeData::AliasType {
                original_type_id,
                generic_type_ids,
                real_generic_type_ids,
                ..
            } => {
                for_each_held_type_id(reg, *original_type_id, f);
                for_each_optional_type_ids(reg, generic_type_ids.as_ref(), f);
                for_each_optional_type_ids(reg, real_generic_type_ids.as_ref(), f);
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
                for_each_optional_type_ids(reg, real_generic_type_ids.as_ref(), f);
            }
            TypeData::Closure {
                real_generic_type_ids,
                lexical_env_type_id,
                ..
            } => {
                for_each_optional_type_ids(reg, real_generic_type_ids.as_ref(), f);
                for_each_held_type_id(reg, *lexical_env_type_id, f);
            }
            _ => {}
        }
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
            TypeData::Literal { literal } => hash_literal_type(literal),
            TypeData::UnclearReference { name, real_generic_type_ids } => hash_unclear_reference_type(name, real_generic_type_ids.as_deref()),
            TypeData::Union { type_ids, curr_type_id } => hash_union_type(type_ids, *curr_type_id),
            TypeData::Intersection { type_ids } => hash_intersection_type(type_ids),
            TypeData::Array {
                base_type_id,
                dimension,
                readonly_flag,
            } => hash_array_type(*base_type_id, *dimension, *readonly_flag),
            TypeData::Tuple { type_ids, readonly_flag } => hash_tuple_type(type_ids, *readonly_flag),
            TypeData::Class {
                identity_sig_key,
                real_generic_type_ids,
                ..
            } => hash_class_type(*identity_sig_key, real_generic_type_ids.as_deref()),
            TypeData::Generic {
                name,
                default_type_id,
                constraint_id,
                index,
            } => hash_generic_type(name, *default_type_id, *constraint_id, *index),
            TypeData::Function {
                identity_sig_key,
                real_generic_type_ids,
                ..
            } => hash_function_type(*identity_sig_key, real_generic_type_ids.as_deref()),
            TypeData::Closure {
                identity_sig_key,
                real_generic_type_ids,
                lexical_env_type_id,
                ..
            } => hash_closure_type(*identity_sig_key, real_generic_type_ids.as_deref(), *lexical_env_type_id),
            TypeData::Keyof { op_type_id } => hash_combine_u32(hash_string32("KeyofTypeExpr"), *op_type_id),
            TypeData::TypeQuery {
                op_is_local,
                op_name,
                declaring_key,
                generic_type_ids,
            } => hash_type_query(*op_is_local, op_name, *declaring_key, generic_type_ids.as_deref()),
            TypeData::AliasType {
                method_sig_id,
                alias_name,
                original_type_id,
                real_generic_type_ids,
                ..
            } => hash_alias_type(*method_sig_id, alias_name, *original_type_id, real_generic_type_ids.as_deref()),
            TypeData::AnnotationNamespace { namespace_sig_id } => hash_combine_u32(hash_string32("AnnotationNamespaceType"), *namespace_sig_id as u32),
            TypeData::LexicalEnv { identity_sig_key, .. } => hash_combine_u32(hash_string32("LexicalEnvType"), *identity_sig_key as u32),
            TypeData::EnumValue { field_sig_id, temp_field_sig_id } => hash_enum_value_type(*field_sig_id, *temp_field_sig_id),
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
            (TypeData::Array { .. }, TypeData::Array { .. }) => equals_array_type(self, other),
            (TypeData::Tuple { type_ids: ai, readonly_flag: ar }, TypeData::Tuple { type_ids: bi, readonly_flag: br }) => (*ar == Some(true)) == (*br == Some(true)) && ai == bi,
            (TypeData::Class { .. }, TypeData::Class { .. }) => equals_class_type(self, other),
            (TypeData::Generic { .. }, TypeData::Generic { .. }) => equals_generic_type(self, other),
            (TypeData::Function { .. }, TypeData::Function { .. }) => equals_function_type(self, other),
            (TypeData::Closure { .. }, TypeData::Closure { .. }) => equals_closure_type(self, other),
            (TypeData::Keyof { op_type_id: a }, TypeData::Keyof { op_type_id: b }) => a == b,
            (TypeData::TypeQuery { .. }, TypeData::TypeQuery { .. }) => equals_type_query(self, other),
            (TypeData::AliasType { .. }, TypeData::AliasType { .. }) => equals_alias_type(self, other),
            (TypeData::AnnotationNamespace { namespace_sig_id: a }, TypeData::AnnotationNamespace { namespace_sig_id: b }) => a == b,
            (TypeData::LexicalEnv { identity_sig_key: a, .. }, TypeData::LexicalEnv { identity_sig_key: b, .. }) => a == b,
            (TypeData::EnumValue { .. }, TypeData::EnumValue { .. }) => equals_enum_value(self, other),
            _ => false,
        }
    }
}

fn equals_array_type(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    ab == bb && ad == bd && (*ar == Some(true)) == (*br == Some(true))
}

fn equals_class_type(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    ak == bk && type_id_array_equals(ai, bi)
}

fn equals_generic_type(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    an == bn && ai == bi && ad == bd && ac == bc
}

fn equals_function_type(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    ak == bk && type_id_array_equals(ai, bi)
}

fn equals_closure_type(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    ak == bk && al == bl && type_id_array_equals(ai, bi)
}

fn equals_type_query(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    al == bl && an == bn && ad == bd && type_id_array_equals(ai, bi)
}

fn equals_alias_type(a: &TypeData, b: &TypeData) -> bool {
    let (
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
    ) = (a, b)
    else {
        return false;
    };
    am == bm && an == bn && ao == bo && type_id_array_equals(ar, br)
}

fn equals_enum_value(a: &TypeData, b: &TypeData) -> bool {
    let (
        TypeData::EnumValue {
            field_sig_id: af,
            temp_field_sig_id: at,
        },
        TypeData::EnumValue {
            field_sig_id: bf,
            temp_field_sig_id: bt,
        },
    ) = (a, b)
    else {
        return false;
    };
    af == bf && at == bt
}

fn hash_literal_type(literal: &LiteralValue) -> u32 {
    let h = hash_string32("LiteralType");
    match literal {
        LiteralValue::Str(s) => hash_combine_u32(hash_combine_u32(h, 0), hash_string32(s)),
        LiteralValue::Number(n) => hash_combine_u32(hash_combine_u32(h, 1), js_to_u32(*n)),
        LiteralValue::Bool(b) => hash_combine_u32(hash_combine_u32(h, 2), if *b { 1 } else { 0 }),
    }
}

fn hash_combine_type_ids(mut h: u32, ids: &[u32]) -> u32 {
    h = hash_combine_u32(h, ids.len() as u32);
    for &id in ids {
        h = hash_combine_u32(h, id);
    }
    h
}

fn hash_unclear_reference_type(name: &str, real_generic_type_ids: Option<&[u32]>) -> u32 {
    let mut h = hash_combine_u32(hash_string32("UnclearReferenceType"), hash_string32(name));
    if let Some(ids) = real_generic_type_ids {
        h = hash_combine_type_ids(h, ids);
    }
    h
}

fn hash_union_type(type_ids: &[u32], curr_type_id: u32) -> u32 {
    let mut h = hash_combine_u32(hash_string32("UnionType"), type_ids.len() as u32);
    for &id in type_ids {
        h = hash_combine_u32(h, id);
    }
    hash_combine_u32(h, curr_type_id)
}

fn hash_intersection_type(type_ids: &[u32]) -> u32 {
    let mut h = hash_combine_u32(hash_string32("IntersectionType"), type_ids.len() as u32);
    for &id in type_ids {
        h = hash_combine_u32(h, id);
    }
    h
}

fn hash_array_type(base_type_id: u32, dimension: u32, readonly_flag: Option<bool>) -> u32 {
    let mut h = hash_combine_u32(hash_string32("ArrayType"), base_type_id);
    h = hash_combine_u32(h, dimension);
    if readonly_flag == Some(true) {
        h = hash_combine_u32(h, 1);
    }
    h
}

fn hash_tuple_type(type_ids: &[u32], readonly_flag: Option<bool>) -> u32 {
    let mut h = hash_combine_u32(hash_string32("TupleType"), type_ids.len() as u32);
    for &id in type_ids {
        h = hash_combine_u32(h, id);
    }
    if readonly_flag == Some(true) {
        h = hash_combine_u32(h, 1);
    }
    h
}

fn hash_class_type(identity_sig_key: i32, real_generic_type_ids: Option<&[u32]>) -> u32 {
    let mut h = hash_combine_u32(hash_string32("ClassType"), identity_sig_key as u32);
    if let Some(ids) = real_generic_type_ids {
        h = hash_combine_type_ids(h, ids);
    }
    h
}

fn hash_generic_type(name: &str, default_type_id: Option<u32>, constraint_id: Option<u32>, index: u32) -> u32 {
    let h = hash_combine_u32(hash_string32("GenericType"), hash_string32(name));
    let h = hash_combine_optional_u32(h, default_type_id);
    let h = hash_combine_optional_u32(h, constraint_id);
    hash_combine_u32(h, index)
}

fn hash_function_type(identity_sig_key: i32, real_generic_type_ids: Option<&[u32]>) -> u32 {
    let mut h = hash_combine_u32(hash_string32("FunctionType"), identity_sig_key as u32);
    if let Some(ids) = real_generic_type_ids {
        h = hash_combine_type_ids(h, ids);
    }
    h
}

fn hash_closure_type(identity_sig_key: i32, real_generic_type_ids: Option<&[u32]>, lexical_env_type_id: u32) -> u32 {
    let mut h = hash_combine_u32(hash_string32("FunctionType"), identity_sig_key as u32);
    if let Some(ids) = real_generic_type_ids {
        h = hash_combine_type_ids(h, ids);
    }
    hash_combine_u32(h, lexical_env_type_id)
}

fn hash_type_query(op_is_local: bool, op_name: &str, declaring_key: u32, generic_type_ids: Option<&[u32]>) -> u32 {
    let projection = if op_is_local {
        hash_combine_u32(hash_combine_u32(1, declaring_key), hash_string32(op_name))
    } else {
        hash_combine_u32(2, hash_string32(op_name))
    };
    let mut h = hash_combine_u32(hash_string32("TypeQueryExpr"), projection);
    if let Some(ids) = generic_type_ids {
        h = hash_combine_type_ids(h, ids);
    }
    h
}

fn hash_alias_type(method_sig_id: u32, alias_name: &str, original_type_id: u32, real_generic_type_ids: Option<&[u32]>) -> u32 {
    let mut h = hash_combine_u32(hash_string32("AliasTypeExpr"), method_sig_id);
    h = hash_combine_u32(h, hash_string32(alias_name));
    h = hash_combine_u32(h, original_type_id);
    if let Some(ids) = real_generic_type_ids {
        h = hash_combine_type_ids(h, ids);
    }
    h
}

fn hash_enum_value_type(field_sig_id: i32, temp_field_sig_id: Option<u32>) -> u32 {
    let identity = if field_sig_id > 0 { field_sig_id as i64 } else { -(temp_field_sig_id.unwrap_or(0) as i64) - 1 };
    hash_combine_u32(hash_string32("EnumValueType"), identity as u32)
}
