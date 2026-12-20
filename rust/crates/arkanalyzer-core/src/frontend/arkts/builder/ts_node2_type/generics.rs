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
use super::context::TypeContextKind;
use super::ts_node2_type;
use crate::base::r#type::TypeData;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

fn lookup_generic_in(reg: &Registry, ids: &[u32], name: &str) -> Option<u32> {
    for &id in ids {
        if let Some(TypeData::Generic { name: n, .. }) = reg.type_canonicalizer.get(id) {
            if n == name {
                return Some(id);
            }
        }
    }
    None
}

pub(crate) fn lookup_generic_type_by_name(reg: &Registry, ctx: &TypeBuildContext, name: &str) -> Option<u32> {
    match ctx.kind {
        TypeContextKind::Method => {
            if let Some(mg) = ctx.method_generics {
                if let Some(id) = lookup_generic_in(reg, mg, name) {
                    return Some(id);
                }
            }
            lookup_generic_in(reg, ctx.class_generics, name)
        }
        TypeContextKind::Class | TypeContextKind::Field => lookup_generic_in(reg, ctx.class_generics, name),
    }
}

pub(super) fn build_type_from_type_parameter(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext, index: Option<u32>) -> u32 {
    let n = arena.get(node);
    let name_node = n.node_field("name").unwrap();
    let name = arena.get(name_node).str_field("escapedText").unwrap_or("").to_string();
    let default_type_id = n.node_field("default").map(|d| ts_node2_type(reg, arena, d, text, ctx, None));
    let constraint_id = n.node_field("constraint").map(|c| ts_node2_type(reg, arena, c, text, ctx, None));
    reg.generic_type_id(&name, default_type_id, constraint_id, index.unwrap_or(0))
}

#[doc(alias = "buildTypeParameters")]
pub fn build_type_parameters(reg: &mut Registry, arena: &Arena, type_params: &[NodeId], text: &[u16], ctx: &TypeBuildContext) -> Vec<u32> {
    let mut generic_types = Vec::new();
    let index = match ctx.kind {
        TypeContextKind::Method => ctx.class_generics.len() as u32,
        _ => 0,
    };
    for (offset, &tp) in type_params.iter().enumerate() {
        let id = ts_node2_type(reg, arena, tp, text, ctx, Some(index + offset as u32));
        if matches!(reg.type_canonicalizer.get(id), Some(TypeData::Generic { .. })) {
            generic_types.push(id);
        }
    }
    generic_types
}

fn replace_unclear_generic_type(reg: &mut Registry, type_id: u32, ctx: &TypeBuildContext) -> u32 {
    let t = match reg.type_canonicalizer.get(type_id) {
        Some(t) => t,
        None => return type_id,
    };
    if let TypeData::UnclearReference { name, real_generic_type_ids } = t {
        if let Some(gid) = lookup_generic_type_by_name(reg, ctx, &name) {
            return gid;
        }
        match real_generic_type_ids {
            None => type_id,
            Some(ids) => {
                let new_ids = replace_unclear_ids(reg, &ids, ctx);
                reg.unclear_reference_type_id(&name, Some(new_ids))
            }
        }
    } else {
        type_id
    }
}

fn replace_unclear_ids(reg: &mut Registry, ids: &[u32], ctx: &TypeBuildContext) -> Vec<u32> {
    ids.iter()
        .map(|&id| {
            if matches!(reg.type_canonicalizer.get(id), Some(TypeData::UnclearReference { .. })) {
                replace_unclear_generic_type(reg, id, ctx)
            } else {
                id
            }
        })
        .collect()
}

#[doc(alias = "buildGenericType")]
pub fn build_generic_type(reg: &mut Registry, type_id: u32, ctx: &TypeBuildContext) -> u32 {
    let t = reg.type_canonicalizer.get(type_id).unwrap_or(TypeData::Unknown);
    match t {
        TypeData::UnclearReference { .. } => replace_unclear_generic_type(reg, type_id, ctx),
        TypeData::Union { type_ids, curr_type_id } => {
            let member_ids = replace_unclear_ids(reg, &type_ids, ctx);
            reg.union_type_id(&member_ids, curr_type_id)
        }
        TypeData::Tuple { type_ids, readonly_flag } => {
            let member_ids = replace_unclear_ids(reg, &type_ids, ctx);
            reg.tuple_type_id(&member_ids, readonly_flag)
        }
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => {
            if matches!(reg.type_canonicalizer.get(base_type_id), Some(TypeData::UnclearReference { .. })) {
                let new_base = replace_unclear_generic_type(reg, base_type_id, ctx);
                reg.array_type_id(new_base, dimension, readonly_flag)
            } else {
                type_id
            }
        }
        TypeData::Function { method_sig_id, temp_sig_id, .. } => {
            update_function_return_type(reg, method_sig_id, temp_sig_id, ctx);
            type_id
        }
        _ => type_id,
    }
}

fn update_function_return_type(reg: &mut Registry, method_sig_id: i32, temp_sig_id: Option<u32>, ctx: &TypeBuildContext) {
    let formal_from_temp = temp_sig_id.map(|t| reg.temp_method_sig_canonicalizer.get_replacement(t as usize)).unwrap_or(-1);
    let ret_id = if method_sig_id >= 0 {
        reg.method_sig_canonicalizer.get(method_sig_id as usize).map(|s| s.method_sub_signature.return_type_id)
    } else if formal_from_temp >= 0 {
        reg.method_sig_canonicalizer.get(formal_from_temp as usize).map(|s| s.method_sub_signature.return_type_id)
    } else if let Some(t) = temp_sig_id {
        reg.temp_method_sig_canonicalizer.get(t as usize).map(|s| s.method_sub_signature.return_type_id)
    } else {
        None
    };
    let Some(ret_id) = ret_id else {
        return;
    };
    if !matches!(reg.type_canonicalizer.get(ret_id), Some(TypeData::UnclearReference { .. })) {
        return;
    }
    let new_ret = replace_unclear_generic_type(reg, ret_id, ctx);
    if method_sig_id >= 0 {
        if let Some(s) = reg.method_sig_canonicalizer.get_mut(method_sig_id as usize) {
            s.method_sub_signature.return_type_id = new_ret;
        }
    } else if formal_from_temp >= 0 {
        if let Some(s) = reg.method_sig_canonicalizer.get_mut(formal_from_temp as usize) {
            s.method_sub_signature.return_type_id = new_ret;
        }
    } else if let Some(t) = temp_sig_id {
        if let Some(s) = reg.temp_method_sig_canonicalizer.get_mut(t as usize) {
            s.method_sub_signature.return_type_id = new_ret;
        }
    }
}

pub(super) fn pad_class_type_arguments(reg: &mut Registry, signature: &crate::model::ark_signature::ClassSignature, real_generic_type_ids: Option<Vec<u32>>) -> Option<Vec<u32>> {
    let class_id = reg.class_sig_canonicalizer.get_existing_id(signature);
    let class = if class_id >= 0 { reg.class_sig_canonicalizer.get_model(class_id as usize).cloned() } else { None };
    let Some(generic_ids) = class.and_then(|class| class.get_generic_type_ids().map(|ids| ids.to_vec())) else {
        return real_generic_type_ids;
    };
    if generic_ids.is_empty() {
        return real_generic_type_ids;
    }
    let mut reals = real_generic_type_ids.unwrap_or_default();
    for &generic_id in generic_ids.get(reals.len()..).unwrap_or_default() {
        let default_type_id = match reg.type_canonicalizer.get(generic_id) {
            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or(generic_id),
            _ => generic_id,
        };
        reals.push(default_type_id);
    }
    Some(reals)
}
