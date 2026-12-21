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

use super::model::TypeData;
use crate::registry::Registry;

pub(super) fn resolve_method_signature(reg: &Registry, method_sig_id: i32, temp_sig_id: Option<u32>) -> Option<crate::model::ark_signature::MethodSignature> {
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
        TypeData::Class { .. } => replace_class_type_with_real(reg, &t, real, visited, id),
        TypeData::Function { .. } => replace_function_type_with_real(reg, &t, real, visited, id),
        TypeData::Closure { .. } => replace_closure_type_with_real(reg, &t, real, visited, id),
        TypeData::AliasType { .. } => replace_alias_type_with_real(reg, &t, real, visited, id),
        TypeData::Union { .. } => replace_union_type_with_real(reg, &t, real, visited, id),
        TypeData::Intersection { .. } => replace_intersection_type_with_real(reg, &t, real, visited, id),
        TypeData::Array { .. } => replace_array_type_with_real(reg, &t, real, visited, id),
        TypeData::Tuple { .. } => replace_tuple_type_with_real(reg, &t, real, visited, id),
        _ => id,
    }
}

fn replace_generic_type_args(reg: &mut Registry, existing: &Option<Vec<u32>>, real: Option<&[u32]>, visited: &mut Vec<u32>) -> Option<Vec<u32>> {
    let replaced = match existing {
        Some(ids) => ids.iter().map(|&g| replace_type_with_real(reg, g, real, visited)).collect::<Vec<u32>>(),
        None => real?.to_vec(),
    };
    if replaced.is_empty() { None } else { Some(replaced) }
}

fn replace_class_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Class {
        class_sig_id,
        temp_sig_id,
        real_generic_type_ids,
        ..
    } = t
    else {
        return id;
    };
    let Some(replaced) = replace_generic_type_args(reg, real_generic_type_ids, real, visited) else {
        return id;
    };
    match resolve_class_signature(reg, *class_sig_id, *temp_sig_id) {
        Some(sig) => reg.class_type_id(&sig, Some(replaced)),
        None => id,
    }
}

fn replace_function_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Function {
        method_sig_id,
        temp_sig_id,
        real_generic_type_ids,
        ..
    } = t
    else {
        return id;
    };
    let Some(replaced) = replace_generic_type_args(reg, real_generic_type_ids, real, visited) else {
        return id;
    };
    match resolve_method_signature(reg, *method_sig_id, *temp_sig_id) {
        Some(sig) => reg.function_type_id(&sig, Some(replaced)),
        None => id,
    }
}

fn replace_closure_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Closure {
        method_sig_id,
        temp_sig_id,
        real_generic_type_ids,
        lexical_env_type_id,
        ..
    } = t
    else {
        return id;
    };
    let Some(replaced) = replace_generic_type_args(reg, real_generic_type_ids, real, visited) else {
        return id;
    };
    match resolve_method_signature(reg, *method_sig_id, *temp_sig_id) {
        Some(sig) => reg.closure_type_id(&sig, Some(replaced), *lexical_env_type_id),
        None => id,
    }
}

fn replace_alias_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::AliasType {
        method_sig_id,
        alias_name,
        original_type_id,
        generic_type_ids,
        real_generic_type_ids,
    } = t
    else {
        return id;
    };
    let Some(real) = real else {
        return id;
    };
    let new_original = replace_type_with_real(reg, *original_type_id, Some(real), visited);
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
    reg.alias_type_id(*method_sig_id, alias_name, new_original, generic_type_ids.clone(), Some(replaced_real))
}

fn replace_union_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Union { type_ids, curr_type_id } = t else {
        return id;
    };
    let Some(real) = real else {
        return id;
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
    for &m in type_ids {
        flatten(reg, m, &mut flat);
    }
    let replaced: Vec<u32> = flat.iter().map(|&m| replace_type_with_real(reg, m, Some(real), visited)).collect();
    let new_curr = replace_type_with_real(reg, *curr_type_id, Some(real), visited);
    reg.union_type_id(&replaced, new_curr)
}

fn replace_intersection_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Intersection { type_ids } = t else {
        return id;
    };
    let Some(real) = real else {
        return id;
    };
    let replaced: Vec<u32> = type_ids.iter().map(|&m| replace_type_with_real(reg, m, Some(real), visited)).collect();
    reg.intersection_type_id(&replaced)
}

fn replace_array_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Array { base_type_id, dimension, .. } = t else {
        return id;
    };
    let Some(real) = real else {
        return id;
    };
    let new_base = replace_type_with_real(reg, *base_type_id, Some(real), visited);
    reg.array_type_id(new_base, *dimension, None)
}

fn replace_tuple_type_with_real(reg: &mut Registry, t: &TypeData, real: Option<&[u32]>, visited: &mut Vec<u32>, id: u32) -> u32 {
    let TypeData::Tuple { type_ids, .. } = t else {
        return id;
    };
    let Some(real) = real else {
        return id;
    };
    let replaced: Vec<u32> = type_ids.iter().map(|&m| replace_type_with_real(reg, m, Some(real), visited)).collect();
    reg.tuple_type_id(&replaced, None)
}
