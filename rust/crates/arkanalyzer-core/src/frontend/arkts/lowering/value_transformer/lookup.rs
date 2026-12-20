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

use super::ValueTransformer;
use crate::base::ir::FieldRefData;
use crate::base::ir::IrArena;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::ts_node2_type::TypeBuildContext;
use crate::frontend::arkts::builder::ts_node2_type::ts_node2_type;
use crate::model::ark_class::ArkClass;
use crate::model::ark_class::class_category;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::MethodSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

pub(super) fn function_method_id_of_type(reg: &Registry, mut type_id: u32) -> Option<i32> {
    for _ in 0..4 {
        match reg.type_canonicalizer.get(type_id)? {
            TypeData::AliasType { original_type_id, .. } => type_id = original_type_id,
            TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } if method_sig_id >= 0 => return Some(method_sig_id),
            _ => return None,
        }
    }
    None
}

pub(super) fn declaring_class_from_method_signature(reg: &mut Registry, sig: &MethodSignature) -> Option<ArkClass> {
    if sig.declaring_class_sig_id > 0 {
        let class_id = sig.declaring_class_sig_id as usize;
        if let Some(cls) = reg.class_sig_canonicalizer.get_model(class_id).cloned() {
            return Some(cls);
        }
        if let Some(class_sig) = reg.class_sig_canonicalizer.get(class_id) {
            return Some(class_from_signature(reg, &class_sig));
        }
    }
    let temp_id = sig.declaring_class_temp_sig_id?;
    let replacement = reg.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
    if replacement > 0 {
        if let Some(cls) = reg.class_sig_canonicalizer.get_model(replacement as usize).cloned() {
            return Some(cls);
        }
        if let Some(class_sig) = reg.class_sig_canonicalizer.get(replacement as usize) {
            return Some(class_from_signature(reg, &class_sig));
        }
    }
    let class_sig = reg.temp_class_sig_canonicalizer.get(temp_id as usize)?;
    Some(class_from_signature(reg, &class_sig))
}

pub(super) fn declaring_class_from_this(arena: &IrArena, reg: &mut Registry, this_local: ValueId) -> Option<ArkClass> {
    let mut type_id = match arena.value(this_local) {
        ValueData::Local(local) => local.type_id,
        _ => return None,
    };
    for _ in 0..4 {
        let (class_sig_id, temp_sig_id) = match reg.type_canonicalizer.get(type_id) {
            Some(TypeData::AliasType { original_type_id, .. }) => {
                type_id = original_type_id;
                continue;
            }
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => (class_sig_id, temp_sig_id),
            _ => return None,
        };
        if class_sig_id > 0 {
            if let Some(cls) = reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
                return Some(cls);
            }
            if let Some(class_sig) = reg.class_sig_canonicalizer.get(class_sig_id as usize) {
                return Some(class_from_signature(reg, &class_sig));
            }
        }
        if let Some(temp_id) = temp_sig_id {
            if let Some(class_sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                return Some(class_from_signature(reg, &class_sig));
            }
        }
        return None;
    }
    None
}

fn class_from_signature(reg: &mut Registry, class_sig: &ClassSignature) -> ArkClass {
    let mut cls = ArkClass::new(class_sig.declaring_file_sig_id, class_sig.declaring_namespace_sig_id);
    cls.set_signature(reg, class_sig);
    cls.set_category(class_category::CLASS);
    cls
}

pub(super) fn unknown_declaring_class(reg: &mut Registry) -> ArkClass {
    let class_sig = ClassSignature::new(crate::base::names::synthetic::UNKNOWN_CLASS_NAME, 0, None);
    class_from_signature(reg, &class_sig)
}

pub(super) fn unify_declared_type_with_initializer(reg: &mut Registry, declared_id: u32, initializer_id: u32) -> u32 {
    unify_declared_type_with_initializer_inner(reg, declared_id, initializer_id, true)
}

pub(super) fn unify_field_type_with_initializer(reg: &mut Registry, declared_id: u32, initializer_id: u32) -> u32 {
    unify_declared_type_with_initializer_inner(reg, declared_id, initializer_id, false)
}

fn unify_declared_type_with_initializer_inner(reg: &mut Registry, declared_id: u32, initializer_id: u32, prefer_abstract_initializer: bool) -> u32 {
    let declared = reg.type_canonicalizer.get(declared_id);
    let initializer = reg.type_canonicalizer.get(initializer_id);
    match (declared, initializer) {
        (
            Some(TypeData::Array {
                base_type_id: db,
                dimension: dd,
                readonly_flag: dr,
            }),
            Some(TypeData::Array { base_type_id: ib, dimension: id, .. }),
        ) if dd == id => {
            let unified = unify_declared_type_with_initializer_inner(reg, db, ib, prefer_abstract_initializer);
            if unified != db { reg.array_type_id(unified, dd, dr) } else { declared_id }
        }
        (Some(TypeData::UnclearReference { name, real_generic_type_ids }), Some(TypeData::Class { class_sig_id, temp_sig_id, .. })) => {
            let no_generics = real_generic_type_ids.map(|v| v.is_empty()).unwrap_or(true);
            let class_name = if class_sig_id >= 0 {
                reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|s| s.class_name.clone())
            } else if let Some(temp_id) = temp_sig_id {
                reg.temp_class_sig_canonicalizer.get(temp_id as usize).map(|s| s.class_name.clone())
            } else {
                None
            };
            if no_generics && class_name.as_deref() == Some(name.as_str()) {
                initializer_id
            } else {
                declared_id
            }
        }
        (
            Some(TypeData::Function { method_sig_id: declared_id_, .. }) | Some(TypeData::Closure { method_sig_id: declared_id_, .. }),
            Some(TypeData::Function { method_sig_id: initializer_id_, .. }) | Some(TypeData::Closure { method_sig_id: initializer_id_, .. }),
        ) => {
            if declared_id_ != initializer_id_ {
                initializer_id
            } else {
                declared_id
            }
        }
        (Some(TypeData::Class { class_sig_id, .. }), Some(TypeData::Class { .. }))
            if prefer_abstract_initializer
                && reg
                    .class_sig_canonicalizer
                    .get_model(class_sig_id.max(0) as usize)
                    .map(|class| class.get_modifiers() & crate::model::ark_base_model::modifier_type::ABSTRACT != 0)
                    .unwrap_or(false) =>
        {
            initializer_id
        }
        _ => declared_id,
    }
}

pub(super) fn find_class_signature_by_prefix(reg: &Registry, prefix: &str) -> Option<ClassSignature> {
    if !reg.anonymous_class_prefix_index.is_empty() {
        return reg.anonymous_class_prefix_index.get(prefix).and_then(|id| reg.class_sig_canonicalizer.get(*id as usize));
    }
    let size = reg.class_sig_canonicalizer.size();
    for id in 0..size {
        let Some(signature) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.class_name.starts_with(prefix) {
            return Some(signature);
        }
    }
    None
}

pub(super) fn find_method_with_arity_in_class(reg: &Registry, class: &ArkClass, method_name: &str, arg_count: usize) -> Option<MethodSignature> {
    let mut fallback = None;
    for method in class.get_methods(reg, true) {
        if method.get_name(reg) != method_name {
            continue;
        }
        let main = method.get_signature(reg).cloned();
        if let Some(declare_ids) = method.get_declare_sig_ids() {
            if let Some(chosen) = declared_method_with_arity(reg, declare_ids, arg_count, main.as_ref()) {
                return Some(chosen);
            }
        }
        let Some(signature) = main else {
            continue;
        };
        if signature.method_sub_signature.parameters.len() == arg_count {
            return Some(signature);
        }
        if fallback.is_none() {
            fallback = Some(signature);
        }
    }
    fallback
}

fn declared_method_with_arity(reg: &Registry, declare_ids: &[u32], arg_count: usize, main: Option<&MethodSignature>) -> Option<MethodSignature> {
    for &id in declare_ids {
        let Some(declare) = reg.method_sig_canonicalizer.get_ref(id as usize) else {
            continue;
        };
        if declare.method_sub_signature.parameters.len() != arg_count {
            continue;
        }
        let mut chosen = declare.clone();
        if let Some(main) = main {
            chosen.declaring_class_sig_id = main.declaring_class_sig_id;
            chosen.declaring_class_temp_sig_id = main.declaring_class_temp_sig_id;
        }
        return Some(chosen);
    }
    None
}

pub(super) fn find_method_across_named_classes_with_args(reg: &Registry, class_name: &str, method_name: &str, arg_count: usize, sdk_only: bool) -> Option<MethodSignature> {
    if sdk_only {
        // Candidate classes for a clear receiver are the SDK declarations under that global name
        // (TS's getSdkGlobalMemberClasses), not other project classes sharing the simple name.
        return find_method_with_arity_in_sdk_classes(reg, class_name, method_name, arg_count);
    }
    if let Some(ids) = reg.class_sig_name_index.get(class_name) {
        for &id in ids {
            let Some(class) = reg.class_sig_canonicalizer.get_model(id.max(0) as usize) else {
                continue;
            };
            if let Some(signature) = find_method_with_arity_in_class(reg, class, method_name, arg_count) {
                return Some(signature);
            }
        }
    }
    find_method_across_named_classes(reg, class_name, method_name)
}

fn find_method_with_arity_in_sdk_classes(reg: &Registry, class_name: &str, method_name: &str, arg_count: usize) -> Option<MethodSignature> {
    let entries = reg.sdk_global_map.get(class_name)?;
    for entry in entries {
        let crate::registry::SdkGlobal::Class(class_id) = entry else {
            continue;
        };
        let Some(class) = reg.class_sig_canonicalizer.get_model(*class_id as usize) else {
            continue;
        };
        if let Some(signature) = find_method_with_arity_in_class(reg, class, method_name, arg_count) {
            return Some(signature);
        }
    }
    None
}

fn find_method_across_named_classes(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    let cached = METHOD_LOOKUP_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        sync_method_lookup_index(reg, &mut cache);
        cache.entries.get(class_name).and_then(|methods| methods.get(method_name)).cloned()
    });
    if let Some(found) = cached {
        return found;
    }
    let found = find_method_across_named_classes_scan(reg, class_name, method_name);
    METHOD_LOOKUP_CACHE.with(|slot| {
        slot.borrow_mut().entries.entry(class_name.to_string()).or_default().insert(method_name.to_string(), found.clone());
    });
    found
}

fn find_method_across_named_classes_scan(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    if let Some(entries) = reg.sdk_global_map.get(class_name)
        && let Some(signature) = find_method_in_sdk_classes(reg, entries, method_name)
    {
        return Some(signature);
    }
    let ids = METHOD_LOOKUP_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        sync_method_lookup_index(reg, &mut cache);
        cache.by_name.get(class_name).cloned().unwrap_or_default()
    });
    for id in ids {
        let Some(class) = reg.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let method = class.get_method_with_name(reg, method_name).or_else(|| class.get_static_method_with_name(reg, method_name));
        if let Some(signature) = method.and_then(|method| method.get_signature(reg).cloned()) {
            return Some(signature);
        }
    }
    None
}

fn find_method_in_sdk_classes(reg: &Registry, entries: &[crate::registry::SdkGlobal], method_name: &str) -> Option<MethodSignature> {
    for entry in entries {
        let crate::registry::SdkGlobal::Class(class_id) = entry else {
            continue;
        };
        let Some(class) = reg.class_sig_canonicalizer.get_model(*class_id as usize) else {
            continue;
        };
        let method = class.get_method_with_name(reg, method_name).or_else(|| class.get_static_method_with_name(reg, method_name));
        if let Some(signature) = method.and_then(|method| method.get_signature(reg).cloned()) {
            return Some(signature);
        }
    }
    None
}

fn retain_lookup_hits(entries: &mut std::collections::HashMap<String, std::collections::HashMap<String, Option<MethodSignature>>>) {
    entries.retain(|_, methods| {
        methods.retain(|_, found| found.is_some());
        !methods.is_empty()
    });
}

fn object_class_name(reg: &Registry, type_id: u32) -> Option<&str> {
    match reg.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
            if let Some(class) = reg.class_sig_canonicalizer.get_ref((*class_sig_id).max(0) as usize) {
                Some(class.class_name.as_str())
            } else {
                temp_sig_id
                    .as_ref()
                    .and_then(|id| reg.temp_class_sig_canonicalizer.get_ref(*id as usize))
                    .map(|class| class.class_name.as_str())
            }
        }
        _ => None,
    }
}

fn object_param_is_anonymous(reg: &Registry, type_id: u32) -> bool {
    object_class_name(reg, type_id)
        .map(|name| name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX))
        .unwrap_or(false)
}

fn object_arg_is_object_or_anonymous(reg: &Registry, type_id: u32) -> bool {
    object_class_name(reg, type_id)
        .map(|name| name == crate::registry::type_ids::BUILTIN_OBJECT || name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX))
        .unwrap_or(false)
}

/// TS's ModelUtils.matchType: an anonymous object-literal parameter (`{}`) matches an
/// `Object`/anonymous class argument (used to pick ObjectConstructor.keys(o: {}) from
/// es2015.core over es5's keys(o: object)).
fn object_signature_matches(reg: &Registry, signature: &MethodSignature, arg_types: &[u32]) -> bool {
    let parameters = &signature.method_sub_signature.parameters;
    if arg_types.len() > parameters.len() {
        return false;
    }
    for (index, &arg_type) in arg_types.iter().enumerate() {
        if crate::base::r#type::predicates::is_unclear(arg_type) {
            continue;
        }
        let param_type = parameters[index].type_id;
        if param_type == arg_type {
            continue;
        }
        let matched = match reg.type_canonicalizer.get_ref(param_type) {
            Some(TypeData::Union { type_ids, .. }) => type_ids
                .iter()
                .any(|member| *member == arg_type || (object_param_is_anonymous(reg, *member) && object_arg_is_object_or_anonymous(reg, arg_type))),
            _ => object_param_is_anonymous(reg, param_type) && object_arg_is_object_or_anonymous(reg, arg_type),
        };
        if !matched {
            return false;
        }
    }
    true
}

pub(super) fn find_object_constructor_signature(reg: &Registry, arena: &IrArena, method_name: &str, args: &[ValueId]) -> Option<MethodSignature> {
    let mut candidates: Vec<MethodSignature> = Vec::new();
    if let Some(entries) = reg.sdk_global_map.get("ObjectConstructor") {
        for entry in entries {
            let crate::registry::SdkGlobal::Class(class_id) = entry else {
                continue;
            };
            let Some(class) = reg.class_sig_canonicalizer.get_model((*class_id).max(0) as usize) else {
                continue;
            };
            let Some(method) = class.get_method_with_name(reg, method_name).or_else(|| class.get_static_method_with_name(reg, method_name)) else {
                continue;
            };
            if let Some(declares) = method.get_declare_signatures(reg) {
                candidates.extend(declares);
            } else if let Some(signature) = method.get_signature(reg).cloned() {
                candidates.push(signature);
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    let arg_types: Vec<u32> = args.iter().map(|&value| value_type_id_with_reg(arena, reg, value)).collect();
    candidates
        .iter()
        .find(|signature| object_signature_matches(reg, signature, &arg_types))
        .or_else(|| candidates.first())
        .cloned()
}

fn sync_method_lookup_index(reg: &Registry, cache: &mut MethodLookupCache) {
    let token = reg.identity();
    let class_len = reg.class_sig_canonicalizer.size();
    let method_len = reg.method_sig_canonicalizer.size();
    let sdk_len = reg.sdk_global_map.len();
    if cache.token != token || sdk_len != cache.sdk_len || class_len < cache.class_len || method_len < cache.method_len {
        cache.entries.clear();
        cache.signature_entries.clear();
        cache.by_name.clear();
        cache.method_by_name.clear();
        cache.token = token;
        cache.sdk_len = sdk_len;
        cache.class_len = 0;
        cache.method_len = 0;
    }
    if cache.class_len != class_len {
        for id in cache.class_len..class_len {
            if let Some(class) = reg.class_sig_canonicalizer.get_model(id) {
                let name = class.get_signature(reg).class_name.clone();
                cache.by_name.entry(name).or_default().push(id);
            }
        }
        retain_lookup_hits(&mut cache.entries);
        retain_lookup_hits(&mut cache.signature_entries);
        cache.class_len = class_len;
    }
    if cache.method_len != method_len {
        for id in cache.method_len..method_len {
            if let Some(signature) = reg.method_sig_canonicalizer.get_ref(id) {
                let name = signature.method_sub_signature.method_name.as_str();
                cache.method_by_name.entry(name.to_string()).or_default().push(id as u32);
            }
        }
        retain_lookup_hits(&mut cache.entries);
        retain_lookup_hits(&mut cache.signature_entries);
        cache.method_len = method_len;
    }
}

struct MethodLookupCache {
    pub(super) token: u64,
    pub(super) class_len: usize,
    pub(super) method_len: usize,
    pub(super) sdk_len: usize,
    pub(super) by_name: std::collections::HashMap<String, Vec<usize>>,
    pub(super) method_by_name: std::collections::HashMap<String, Vec<u32>>,
    pub(super) entries: std::collections::HashMap<String, std::collections::HashMap<String, Option<MethodSignature>>>,
    pub(super) signature_entries: std::collections::HashMap<String, std::collections::HashMap<String, Option<MethodSignature>>>,
}

pub(super) fn find_method_signature_by_class_and_name(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    let started = crate::dfx::build_counters::is_enabled().then(std::time::Instant::now);
    crate::dfx::build_counters::add("build.super_lookup_calls", 1);
    let cached = METHOD_LOOKUP_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        sync_method_lookup_index(reg, &mut cache);
        cache.signature_entries.get(class_name).and_then(|methods| methods.get(method_name)).cloned()
    });
    if let Some(found) = cached {
        if let Some(started) = started {
            crate::dfx::build_counters::add("build.super_lookup_ns", started.elapsed().as_nanos() as u64);
        }
        return found;
    }
    let result = find_method_signature_by_class_and_name_inner(reg, class_name, method_name);
    METHOD_LOOKUP_CACHE.with(|slot| {
        slot.borrow_mut()
            .signature_entries
            .entry(class_name.to_string())
            .or_default()
            .insert(method_name.to_string(), result.clone());
    });
    if let Some(started) = started {
        crate::dfx::build_counters::add("build.super_lookup_ns", started.elapsed().as_nanos() as u64);
    }
    result
}

fn find_method_signature_by_class_and_name_inner(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    if let Some(entries) = reg.sdk_global_map.get(class_name)
        && let Some(signature) = find_method_in_sdk_classes(reg, entries, method_name)
    {
        return Some(signature);
    }
    let ids = METHOD_LOOKUP_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        sync_method_lookup_index(reg, &mut cache);
        cache.method_by_name.get(method_name).cloned().unwrap_or_default()
    });
    for id in ids {
        let Some(signature) = reg.method_sig_canonicalizer.get_ref(id as usize) else {
            continue;
        };
        if signature.method_sub_signature.method_name != method_name {
            continue;
        }
        let class_name_of = reg
            .class_sig_canonicalizer
            .get_ref(signature.declaring_class_sig_id.max(0) as usize)
            .map(|class| class.class_name.as_str());
        if class_name_of == Some(class_name) {
            return Some(signature.clone());
        }
    }
    None
}

fn indexed_class_ids(reg: &Registry, name: &str) -> Vec<i32> {
    match reg.class_sig_name_index.get(name) {
        Some(ids) if !ids.is_empty() => {
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            sorted
        }
        _ => Vec::new(),
    }
}

pub(super) fn namespace_candidate_ids(reg: &Registry, name: &str) -> Vec<i32> {
    if !reg.namespace_name_index.is_empty() {
        return reg.namespace_name_index.get(name).cloned().unwrap_or_default();
    }
    let mut ids = Vec::new();
    for id in 0..reg.namespace_sig_canonicalizer.size() {
        if let Some(signature) = reg.namespace_sig_canonicalizer.get(id) {
            if signature.namespace_name == name {
                ids.push(id as i32);
            }
        }
    }
    ids
}

pub(super) fn import_file_exists_on_disk(reg: &Registry, declaring_path: &str, from: &str) -> bool {
    let joined = if from.starts_with('.') {
        let Some(parent) = std::path::Path::new(declaring_path).parent() else {
            return false;
        };
        parent.join(from)
    } else {
        let mut best: Option<(usize, &String)> = None;
        for (name, path) in reg.module_name2path_map.iter() {
            if (from == name.as_str() || from.starts_with(&format!("{}/", name))) && best.map(|(len, _)| name.len() > len).unwrap_or(true) {
                best = Some((name.len(), path));
            }
        }
        let Some((len, dir)) = best else {
            return false;
        };
        let rest = from[len..].strip_prefix('/').unwrap_or(&from[len..]);
        std::path::Path::new(dir).join(rest)
    };
    let candidates = [
        std::path::PathBuf::from(format!("{}.ts", joined.display())),
        std::path::PathBuf::from(format!("{}.ets", joined.display())),
        std::path::PathBuf::from(format!("{}.d.ts", joined.display())),
        joined.with_extension("ts"),
        joined.with_extension("ets"),
        joined.with_extension("d.ts"),
        joined.join("index.ts"),
        joined.join("index.ets"),
        joined.clone(),
    ];
    candidates.iter().any(|candidate| std::fs::canonicalize(candidate).is_ok())
}

pub(super) fn find_class_signature_scoped(reg: &Registry, name: &str, file_id: i32, namespace_id: Option<i32>) -> Option<ClassSignature> {
    let indexed = indexed_class_ids(reg, name);
    let scan_all = reg.class_sig_name_index.is_empty();
    let candidates: Vec<i32> = if scan_all { (0..reg.class_sig_canonicalizer.size() as i32).collect() } else { indexed };
    let mut same_file: Option<ClassSignature> = None;
    for id in candidates {
        let Some(signature) = reg.class_sig_canonicalizer.get(id as usize) else {
            continue;
        };
        if signature.class_name != name {
            continue;
        }
        if file_id > 0 && signature.declaring_file_sig_id == file_id && signature.declaring_namespace_sig_id == namespace_id {
            return Some(signature);
        }
        if file_id > 0 && signature.declaring_file_sig_id == file_id && same_file.is_none() {
            same_file = Some(signature.clone());
        }
    }
    same_file
}

pub(super) fn find_class_signature_by_name(reg: &Registry, name: &str) -> Option<ClassSignature> {
    let indexed = indexed_class_ids(reg, name);
    if reg.class_sig_name_index.is_empty() {
        for id in 0..reg.class_sig_canonicalizer.size() {
            let Some(signature) = reg.class_sig_canonicalizer.get(id) else {
                continue;
            };
            if signature.class_name == name {
                return Some(signature);
            }
        }
        return None;
    }
    for id in indexed {
        let Some(signature) = reg.class_sig_canonicalizer.get(id as usize) else {
            continue;
        };
        if signature.class_name == name {
            return Some(signature);
        }
    }
    None
}

pub(super) fn class_exists_in_file(reg: &Registry, file_id: i32, name: &str) -> bool {
    let indexed = indexed_class_ids(reg, name);
    let candidates: Vec<i32> = if reg.class_sig_name_index.is_empty() {
        (0..reg.class_sig_canonicalizer.size() as i32).collect()
    } else {
        indexed
    };
    for id in candidates {
        let Some(class) = reg.class_sig_canonicalizer.get_model(id as usize) else {
            continue;
        };
        if class.get_name(reg) == name && (file_id <= 0 || class.get_declaring_file_id() == file_id) {
            return true;
        }
    }
    false
}

pub(super) fn class_type_name(reg: &Registry, type_id: u32) -> Option<String> {
    match reg.type_canonicalizer.get(type_id)? {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => {
            if class_sig_id > 0 {
                reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone())
            } else {
                temp_sig_id
                    .and_then(|id| reg.temp_class_sig_canonicalizer.get(id as usize))
                    .map(|signature| signature.class_name.clone())
            }
        }
        _ => None,
    }
}

pub(super) fn class_field_type_by_name(reg: &Registry, field: &FieldRefData) -> Option<u32> {
    let signature = if field.get_field_sig_id() >= 0 {
        reg.field_sig_canonicalizer.get(field.get_field_sig_id() as usize)
    } else {
        field.temp_sig().and_then(|id| reg.temp_field_sig_canonicalizer.get(id.get() as usize))
    }?;
    let class_id = signature.declaring_class_sig_id.filter(|id| *id > 0)?;
    let class = reg.class_sig_canonicalizer.get_model(class_id as usize)?;
    class
        .get_fields(reg)
        .into_iter()
        .find(|candidate| candidate.get_name(reg) == signature.field_name)
        .map(|candidate| candidate.get_type_id(reg))
}

pub(crate) fn value_type_id(arena: &IrArena, value: ValueId) -> u32 {
    match arena.value(value) {
        ValueData::Local(l) => l.type_id,
        ValueData::Constant(c) => c.get_type_id(),
        ValueData::ParameterRef { param_type_id, .. } => *param_type_id,
        ValueData::ThisRef { type_id } | ValueData::CaughtExceptionRef { type_id } => *type_id,
        ValueData::NormalBinopExpr { binop } | ValueData::ConditionExpr { binop } => binop.type_id,
        ValueData::UnopExpr { type_id, .. } => *type_id,
        ValueData::CastExpr { type_id, .. } => *type_id,
        ValueData::NewExpr { class_type_id } => *class_type_id,
        ValueData::YieldExpr { yield_value } => value_type_id(arena, *yield_value),
        _ => 0,
    }
}

pub(crate) fn value_type_id_with_reg(arena: &IrArena, reg: &Registry, value: ValueId) -> u32 {
    match arena.value(value) {
        ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => field_ref_type_id_with_reg(reg, field),
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => {
            if let Some(tid) = invoke.instantiated_type_id {
                return tid.get();
            }
            if invoke.method_sig_id >= 0 {
                if let Some(sig) = reg.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize) {
                    return sig.method_sub_signature.return_type_id;
                }
            }
            if let Some(temp_id) = invoke.temp_method_sig_id {
                if let Some(sig) = reg.temp_method_sig_canonicalizer.get_ref(temp_id as usize) {
                    return sig.method_sub_signature.return_type_id;
                }
            }
            0
        }
        ValueData::AwaitExpr { promise } => {
            let promise_type_id = value_type_id_with_reg(arena, reg, *promise);
            unwrap_promise_type_id(reg, promise_type_id)
        }
        // TS `ArkYieldExpr.getType()` is the yielded value's type.
        ValueData::YieldExpr { yield_value } => value_type_id_with_reg(arena, reg, *yield_value),
        // TS `ArkDeleteExpr.getType()` is BooleanType. `value_type_id_with_reg` only has a
        // shared registry, so locate the already-interned Boolean type.
        ValueData::DeleteExpr { .. } => (0..reg.type_canonicalizer.size())
            .find(|&id| matches!(reg.type_canonicalizer.get_ref(id as u32), Some(TypeData::Boolean)))
            .map(|id| id as u32)
            .unwrap_or(0),
        ValueData::ArrayRef { base, .. } => {
            let bt = value_type_id_with_reg(arena, reg, *base);
            match reg.type_canonicalizer.get_ref(bt) {
                Some(TypeData::Array { base_type_id, .. }) => *base_type_id,
                Some(TypeData::String) => bt,
                _ => 0,
            }
        }
        _ => value_type_id(arena, value),
    }
}

fn field_ref_type_id_with_reg(reg: &Registry, field: &FieldRefData) -> u32 {
    if let Some(tid) = field.instantiated_type() {
        return tid.get();
    }
    if field.get_field_sig_id() >= 0
        && let Some(sig) = reg.field_sig_canonicalizer.get_ref(field.get_field_sig_id() as usize)
    {
        if sig.type_id != 0 {
            return sig.type_id;
        }
        if let Some(class_sig_id) = sig.declaring_class_sig_id.filter(|id| *id >= 0)
            && let Some(class) = reg.class_sig_canonicalizer.get_model(class_sig_id as usize)
            && let Some(class_field) = class.get_field_ref_with_name(reg, &sig.field_name)
        {
            return class_field.get_type_id(reg);
        }
        return sig.type_id;
    }
    if let Some(temp_id) = field.temp_sig()
        && let Some(sig) = reg.temp_field_sig_canonicalizer.get_ref(temp_id.get() as usize)
    {
        return sig.type_id;
    }
    0
}

fn unwrap_promise_type_id(reg: &Registry, type_id: u32) -> u32 {
    match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        }) => {
            let class_name = if class_sig_id >= 0 {
                reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|s| s.class_name.clone())
            } else if let Some(temp_id) = temp_sig_id {
                reg.temp_class_sig_canonicalizer.get(temp_id as usize).map(|s| s.class_name.clone())
            } else {
                None
            };
            if class_name.as_deref() == Some(crate::base::names::source::PROMISE) {
                if let Some(&inner) = real_generic_type_ids.as_ref().and_then(|g| g.first()) {
                    return unwrap_promise_type_id(reg, inner);
                }
            }
            type_id
        }
        Some(TypeData::UnclearReference { name, real_generic_type_ids }) => {
            if name == crate::base::names::source::PROMISE {
                if let Some(&inner) = real_generic_type_ids.as_ref().and_then(|g| g.first()) {
                    return unwrap_promise_type_id(reg, inner);
                }
            }
            type_id
        }
        _ => type_id,
    }
}

pub(crate) fn binop_type_id(reg: &mut Registry, arena: &IrArena, op1: ValueId, op2: ValueId, operator: &str) -> u32 {
    let string_id = reg.string_type_id();
    let number_id = reg.number_type_id();
    let boolean_id = reg.boolean_type_id();
    let bigint_id = reg.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false);
    let null_id = reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false);
    let undefined_id = reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false);
    let unknown_id = reg.unknown_type_id();
    let parse = |v: ValueId| -> u32 {
        let tid = value_type_id_with_reg(arena, reg, v);
        match reg.type_canonicalizer.get_ref(tid) {
            Some(TypeData::Union { curr_type_id, .. }) => *curr_type_id,
            Some(TypeData::EnumValue { field_sig_id, .. }) => reg.enum_field_declared_types.get(field_sig_id).copied().filter(|declared| *declared != 0).unwrap_or(tid),
            _ => tid,
        }
    };
    let t1 = parse(op1);
    let t2 = parse(op2);
    match operator {
        "+" => {
            if t1 == string_id || t2 == string_id {
                string_id
            } else if t1 == number_id && t2 == number_id {
                number_id
            } else if t1 == bigint_id && t2 == bigint_id {
                bigint_id
            } else {
                unknown_id
            }
        }
        "-" | "*" | "/" | "%" | "**" => {
            if t1 == bigint_id || t2 == bigint_id {
                bigint_id
            } else {
                number_id
            }
        }
        "!=" | "!==" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "==" | "===" | "in" => boolean_id,
        "&" | "|" | "^" | "<<" | ">>" => {
            if t1 == number_id && t2 == number_id {
                number_id
            } else if t1 == bigint_id && t2 == bigint_id {
                bigint_id
            } else {
                unknown_id
            }
        }
        ">>>" => {
            if t1 == number_id && t2 == number_id {
                number_id
            } else {
                unknown_id
            }
        }
        "??" => {
            if t1 == unknown_id || t1 == undefined_id || t1 == null_id {
                t2
            } else {
                t1
            }
        }
        _ => unknown_id,
    }
}

pub(super) fn cook_template_literal(raw: &str, is_head: bool, is_tail: bool) -> String {
    let mut value = raw;
    if is_head {
        value = value.strip_prefix('`').unwrap_or(value);
    } else {
        value = value.strip_prefix('}').unwrap_or(value);
    }
    if is_tail {
        value = value.strip_suffix('`').unwrap_or(value);
    } else {
        value = value.strip_suffix("${").unwrap_or(value);
    }
    value.to_string()
}

impl ValueTransformer {
    pub fn resolve_type_node(&self, arena: &IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> u32 {
        if ast.get(node).kind == 150 {
            return reg.unknown_type_id();
        }
        // TS's ArkValueTransformer.resolveTypeNode has no ConstructorType arm, so a value/alias
        // annotation `new () => T` degrades to Unknown there; `tsNode2Type` keeps the kind name
        // for parameter/field annotations instead.
        if ast.get(node).kind == 185 {
            return reg.unknown_type_id();
        }
        if ast.get(node).kind == 183
            && let Some(type_name) = ast.get(node).node_field("typeName")
            && ast.get(type_name).kind == 79
        {
            let tn = ast.get(type_name);
            let name = tn.str_field("escapedText").unwrap_or("");
            if name != crate::registry::type_ids::BUILTIN_OBJECT
                && !self.alias_map.contains_key(name)
                && let Some(&local) = self.locals.get(name)
            {
                return value_type_id(arena, local);
            }
        }
        let mut ctx = TypeBuildContext::method(&[], &[]).with_alias_map(&self.alias_map).with_object_as_unknown(true);
        if let Some(cls) = self.declaring_class.as_ref() {
            ctx = ctx
                .with_class_sig_id(cls.get_class_sig_id())
                .with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
        }
        ts_node2_type(reg, ast, node, text, &ctx, None)
    }
}

thread_local! {
    static METHOD_LOOKUP_CACHE: std::cell::RefCell<MethodLookupCache> = std::cell::RefCell::new(MethodLookupCache {
        token: 0,
        class_len: 0,
        method_len: 0,
        sdk_len: 0,
        by_name: std::collections::HashMap::new(),
        method_by_name: std::collections::HashMap::new(),
        entries: std::collections::HashMap::new(),
        signature_entries: std::collections::HashMap::new(),
    });
}
