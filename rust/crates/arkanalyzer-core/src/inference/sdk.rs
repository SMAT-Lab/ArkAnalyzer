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

use std::collections::HashMap;

use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::frontend::arkts::builder::ark_method_builder::{find_class_in_file, resolve_import_file};
use crate::registry::type_ids::BUILTIN_ARRAY;
use crate::registry::{Registry, SdkGlobal};

#[doc(alias = "inferSdkSignatureParameters")]
pub fn infer_sdk_signature_parameters(reg: &mut Registry) {
    let qualified_aliases = collect_qualified_aliases(reg);
    let file_count = reg.file_sig_canonicalizer.size();
    for fid in 0..file_count {
        let class_ids = {
            let file = match reg.file_sig_canonicalizer.get_model(fid) {
                Some(f) => f,
                None => continue,
            };
            if file.is_project_file() {
                continue;
            }
            let mut ids: Vec<u32> = file.get_top_class_sig_ids().iter().copied().collect();
            let dflt = file.get_default_class_id();
            if dflt >= 0 && !ids.contains(&(dflt as u32)) {
                ids.push(dflt as u32);
            }
            ids
        };
        for &cid in &class_ids {
            infer_sdk_class_parameters(reg, cid, fid, &qualified_aliases);
        }
    }
}

fn infer_sdk_class_parameters(reg: &mut Registry, class_id: u32, file_id: usize, qualified_aliases: &HashMap<String, u32>) {
    for method_id in collect_method_ids(reg, class_id) {
        for signature_id in collect_signature_ids(reg, method_id) {
            infer_signature_parameters(reg, signature_id, class_id, file_id, qualified_aliases);
        }
    }
}

// `NS.Alias` resolves through the default-class alias maps of the same-name namespace entities.
fn collect_qualified_aliases(reg: &Registry) -> HashMap<String, u32> {
    let mut aliases_by_namespace: HashMap<i32, Vec<(String, u32)>> = HashMap::new();
    let formal_count = reg.type_canonicalizer.formal_size() as u32;
    let temp_count = reg.type_canonicalizer.temp_size() as u32;
    let type_ids = (1..=formal_count).chain(crate::base::names::synthetic::TEMP_TYPE_BASE + 1..crate::base::names::synthetic::TEMP_TYPE_BASE + temp_count);
    for id in type_ids {
        let Some(TypeData::AliasType { alias_name, method_sig_id, .. }) = reg.type_canonicalizer.get(id) else {
            continue;
        };
        let Some(signature) = reg.method_sig_canonicalizer.get_ref(method_sig_id as usize) else {
            continue;
        };
        if signature.method_sub_signature.method_name != crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME {
            continue;
        }
        let Some(class) = reg.class_sig_canonicalizer.get_ref(signature.declaring_class_sig_id.max(0) as usize) else {
            continue;
        };
        if class.class_name != crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
            continue;
        }
        let Some(namespace_id) = class.declaring_namespace_sig_id else {
            continue;
        };
        aliases_by_namespace.entry(namespace_id).or_default().push((alias_name, id));
    }
    let mut qualified = HashMap::new();
    for namespace_id in 0..reg.namespace_sig_canonicalizer.size() as i32 {
        let Some(entries) = aliases_by_namespace.get(&namespace_id) else {
            continue;
        };
        let Some(path) = namespace_path(reg, namespace_id) else {
            continue;
        };
        for (alias_name, alias_id) in entries {
            qualified.entry(format!("{path}.{alias_name}")).or_insert(*alias_id);
        }
    }
    qualified
}

fn namespace_path(reg: &Registry, namespace_id: i32) -> Option<String> {
    let mut parts = Vec::new();
    let mut current = Some(namespace_id);
    while let Some(id) = current {
        let namespace = reg.namespace_sig_canonicalizer.get_ref(id as usize)?;
        parts.push(namespace.namespace_name.clone());
        current = namespace.declaring_namespace_sig_id;
    }
    parts.reverse();
    Some(parts.join("."))
}

fn collect_method_ids(reg: &Registry, class_id: u32) -> Vec<u32> {
    let cls = match reg.class_sig_canonicalizer.get_model(class_id as usize) {
        Some(c) => c,
        None => return Vec::new(),
    };
    let mut ids: indexmap::IndexSet<crate::base::ids::MethodId> = indexmap::IndexSet::new();
    for entry in cls.method_name_index.values() {
        for &id in entry {
            ids.insert(id);
        }
    }
    for entry in cls.static_method_name_index.values() {
        for &id in entry {
            ids.insert(id);
        }
    }
    for id in [cls.default_method_sig_id, cls.instance_init_method_sig_id, cls.static_init_method_sig_id].into_iter().flatten() {
        ids.insert(crate::base::ids::MethodId::new(id).expect("method id is valid"));
    }
    ids.into_iter().map(|id| id.get()).collect()
}

fn collect_signature_ids(reg: &Registry, method_id: u32) -> Vec<u32> {
    let m = match reg.method_sig_canonicalizer.get_model(method_id as usize) {
        Some(m) => m,
        None => return Vec::new(),
    };
    let mut ids = Vec::new();
    if let Some(declares) = m.get_declare_sig_ids() {
        ids.extend_from_slice(declares);
    }
    if let Some(id) = m.implement_sig_id {
        ids.push(id);
    }
    ids
}

fn infer_signature_parameters(reg: &mut Registry, sig_id: u32, class_id: u32, file_id: usize, qualified_aliases: &HashMap<String, u32>) {
    let param_types: Vec<u32> = match reg.method_sig_canonicalizer.get_ref(sig_id as usize) {
        Some(sig) => sig.method_sub_signature.parameters.iter().map(|p| p.type_id).collect(),
        None => return,
    };
    let mut resolved = Vec::with_capacity(param_types.len());
    let mut changed = false;
    for &tid in &param_types {
        let nid = infer_type_id(reg, tid, class_id, file_id, qualified_aliases);
        if nid != tid {
            changed = true;
        }
        resolved.push(nid);
    }
    if !changed {
        return;
    }
    if let Some(sig) = reg.method_sig_canonicalizer.get_mut(sig_id as usize) {
        for (p, &nid) in sig.method_sub_signature.parameters.iter_mut().zip(resolved.iter()) {
            p.type_id = nid;
        }
    }
}

fn infer_type_id(reg: &mut Registry, type_id: u32, class_id: u32, file_id: usize, qualified_aliases: &HashMap<String, u32>) -> u32 {
    if !is_unclear(type_id) {
        return type_id;
    }
    let t = match reg.type_canonicalizer.get(type_id) {
        Some(t) => t,
        None => return type_id,
    };
    match t {
        TypeData::UnclearReference { name, real_generic_type_ids } => infer_unclear_reference(reg, &name, real_generic_type_ids, class_id, file_id, type_id, qualified_aliases),
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => {
            let new_base = infer_type_id(reg, base_type_id, class_id, file_id, qualified_aliases);
            if new_base != base_type_id {
                reg.array_type_id(new_base, dimension, readonly_flag)
            } else {
                type_id
            }
        }
        TypeData::Union { type_ids, curr_type_id } => {
            let (ids, changed) = infer_members(reg, &type_ids, class_id, file_id, qualified_aliases);
            if changed { reg.union_type_id(&ids, curr_type_id) } else { type_id }
        }
        TypeData::Intersection { type_ids } => {
            let (ids, changed) = infer_members(reg, &type_ids, class_id, file_id, qualified_aliases);
            if changed { reg.intersection_type_id(&ids) } else { type_id }
        }
        TypeData::Tuple { type_ids, readonly_flag } => {
            let (ids, changed) = infer_members(reg, &type_ids, class_id, file_id, qualified_aliases);
            if changed { reg.tuple_type_id(&ids, readonly_flag) } else { type_id }
        }
        _ => type_id,
    }
}

fn infer_members(reg: &mut Registry, type_ids: &[u32], class_id: u32, file_id: usize, qualified_aliases: &HashMap<String, u32>) -> (Vec<u32>, bool) {
    let mut ids = Vec::with_capacity(type_ids.len());
    let mut changed = false;
    for &id in type_ids {
        let nid = infer_type_id(reg, id, class_id, file_id, qualified_aliases);
        if nid != id {
            changed = true;
        }
        ids.push(nid);
    }
    (ids, changed)
}

fn infer_unclear_reference(reg: &mut Registry, name: &str, generics: Option<Vec<u32>>, class_id: u32, file_id: usize, original: u32, qualified_aliases: &HashMap<String, u32>) -> u32 {
    if name == BUILTIN_ARRAY {
        if let Some(&first) = generics.as_ref().and_then(|g| g.first()) {
            // TS evolves `Array<T>`'s generic arguments before turning the reference into T[].
            let resolved_first = infer_type_id(reg, first, class_id, file_id, qualified_aliases);
            return reg.array_type_id(resolved_first, 1, None);
        }
    }
    if generics.is_none() {
        if let Some(&alias_id) = qualified_aliases.get(name) {
            return alias_id;
        }
    }
    if name.contains('.') || name.contains(':') || name.contains('-') || name.contains('<') {
        return original;
    }
    let resolved = match infer_type_id_by_name(reg, name, class_id, file_id) {
        Some(id) => id,
        // TS's SDK inference resolves type aliases (`PropertyKey`) like classes.
        None => match reg.type_alias_defs.get(name) {
            Some(id) => id.get(),
            None => return original,
        },
    };
    if generics.is_none() {
        return resolved;
    }
    if let Some(TypeData::Class { class_sig_id, .. }) = reg.type_canonicalizer.get(resolved) {
        if class_sig_id >= 0 {
            if let Some(sig) = reg.class_sig_canonicalizer.get(class_sig_id as usize) {
                return reg.class_type_id(&sig, generics);
            }
        }
    }
    resolved
}

fn infer_type_id_by_name(reg: &mut Registry, name: &str, class_id: u32, file_id: usize) -> Option<u32> {
    let (has_import, import_from, import_origin) = {
        let file = reg.file_sig_canonicalizer.get_model(file_id)?;
        let info = file.import_infos.get(name);
        (info.is_some(), info.and_then(|i| i.get_from().map(|s| s.to_string())), info.map(|i| i.get_origin_name()))
    };
    let mut found: Option<i32> = None;
    if let Some(file) = reg.file_sig_canonicalizer.get_model(file_id) {
        if let Some(c) = find_class_in_file(reg, file, name) {
            found = Some(c.get_class_sig_id());
        }
    }
    if found.is_none()
        && let (Some(from), Some(origin)) = (import_from, import_origin)
    {
        let target = {
            let file = reg.file_sig_canonicalizer.get_model(file_id)?;
            resolve_import_file(reg, file, &from)
        };
        if let Some(tf) = target
            && let Some(c) = find_class_in_file(reg, &tf, &origin)
        {
            found = Some(c.get_class_sig_id());
        }
    }
    if found.is_none() && !has_import {
        if let Some(SdkGlobal::Class(cid)) = crate::sdk::get_sdk_global(reg, name) {
            found = Some(cid);
        }
    }
    if let Some(cid) = found {
        if cid >= 0 {
            let sig = reg.class_sig_canonicalizer.get(cid as usize)?;
            let generics = reg.class_sig_canonicalizer.get_model(cid as usize).and_then(|c| c.get_generic_type_ids().map(|g| g.to_vec()));
            return Some(reg.class_type_id(&sig, generics));
        }
    }
    lookup_class_generic(reg, class_id, name)
}

fn lookup_class_generic(reg: &Registry, class_id: u32, name: &str) -> Option<u32> {
    let cls = reg.class_sig_canonicalizer.get_model(class_id as usize)?;
    let ids = cls.get_generic_type_ids()?;
    for &id in ids {
        if let Some(TypeData::Generic { name: n, .. }) = reg.type_canonicalizer.get(id) {
            if n == name {
                return Some(id);
            }
        }
    }
    None
}
