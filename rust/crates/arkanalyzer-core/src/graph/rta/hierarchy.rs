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

use super::model::BaseRef;
use super::model::ClassInfo;
use super::model::ClassKey;
use super::model::ClassLookup;
use super::model::PendingDispatch;
use super::model::RtaEdge;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::r#type::TypeData;
use crate::graph::call_graph::CallEdgeKind;
use crate::graph::call_graph::CallGraph;
use crate::model::ark_class::class_category;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

pub(super) fn class_name_of_type(scene: &Scene, type_id: u32) -> Option<String> {
    let TypeData::Class { class_sig_id, temp_sig_id, .. } = scene.registry.type_canonicalizer.get(type_id)? else {
        return None;
    };
    if let Some(temp_id) = temp_sig_id {
        if let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize) {
            return Some(signature.class_name.clone());
        }
    }
    if class_sig_id > 0 {
        return scene.registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone());
    }
    None
}

pub(super) fn class_key_of_type(scene: &Scene, type_id: u32) -> Option<ClassKey> {
    let TypeData::Class { class_sig_id, temp_sig_id, .. } = scene.registry.type_canonicalizer.get(type_id)? else {
        return None;
    };
    if let Some(temp_id) = temp_sig_id {
        return Some(ClassKey::Temp(temp_id));
    }
    if class_sig_id > 0 {
        return Some(ClassKey::Real(class_sig_id));
    }
    None
}

fn class_key_of_class(class: &crate::model::ark_class::ArkClass) -> Option<ClassKey> {
    if class.class_sig_id > 0 {
        return Some(ClassKey::Real(class.class_sig_id));
    }
    None
}

fn base_name_of(heritage_name: &str) -> &str {
    match heritage_name.find('<') {
        Some(index) => &heritage_name[..index],
        None => heritage_name,
    }
}

pub(in crate::graph) fn is_sdk_method(scene: &Scene, method_id: i32) -> bool {
    let Some(method) = scene.get_method(method_id as u32) else {
        return false;
    };
    let Some(class) = scene.get_class(method.declaring_class_id) else {
        return false;
    };
    class.declaring_file_id < scene.registry.first_project_file_sig_id()
}

pub(super) fn normalize_key(info: &ClassInfo, key: ClassKey) -> ClassKey {
    match key {
        ClassKey::Temp(id) => *info.temp_to_real.get(&id).unwrap_or(&key),
        ClassKey::Real(_) => key,
    }
}

pub(in crate::graph) fn callee_identity(scene: &Scene, info: &ClassInfo, sig_id: i32) -> Option<(ClassKey, String, usize)> {
    let signature = scene.registry.method_sig_canonicalizer.get(sig_id as usize)?;
    let key = if let Some(temp_id) = signature.declaring_class_temp_sig_id {
        normalize_key(info, ClassKey::Temp(temp_id))
    } else if signature.declaring_class_sig_id > 0 {
        ClassKey::Real(signature.declaring_class_sig_id)
    } else {
        return None;
    };
    Some((key, signature.method_sub_signature.method_name.to_string(), signature.method_sub_signature.parameters.len()))
}

fn resolve_base(lookup: &ClassLookup<'_>, current_ns: Option<i32>, current_file: i32, ns_hint: Option<&str>, short_name: &str) -> Option<ClassKey> {
    let candidates = lookup.by_name.get(short_name)?;
    if candidates.len() == 1 {
        return Some(candidates[0]);
    }
    let mut filtered: Vec<ClassKey> = candidates.clone();
    if let Some(hint) = ns_hint {
        filtered.retain(|key| {
            lookup
                .ns_of
                .get(key)
                .and_then(|namespace| *namespace)
                .and_then(|namespace| lookup.ns_names.get(&namespace))
                .map(|name| name == hint)
                .unwrap_or(false)
        });
    }
    if filtered.len() > 1 {
        if let Some(namespace) = current_ns {
            let same_namespace: Vec<ClassKey> = filtered.iter().copied().filter(|key| lookup.ns_of.get(key) == Some(&Some(namespace))).collect();
            if same_namespace.len() == 1 {
                return Some(same_namespace[0]);
            }
            if !same_namespace.is_empty() {
                filtered = same_namespace;
            }
        }
    }
    if filtered.len() > 1 {
        let same_file: Vec<ClassKey> = filtered.iter().copied().filter(|key| lookup.file_of.get(key) == Some(&current_file)).collect();
        if same_file.len() == 1 {
            return Some(same_file[0]);
        }
    }
    if filtered.len() == 1 { Some(filtered[0]) } else { None }
}

pub(in crate::graph) fn build_class_info(scene: &Scene) -> ClassInfo {
    let mut info = ClassInfo::default();
    let mut ns_names: HashMap<i32, String> = HashMap::new();
    for namespace in scene.get_namespaces() {
        ns_names.insert(namespace.get_namespace_sig_id(), namespace.get_name(&scene.registry));
    }
    let mut classes = scene.get_all_classes();
    classes.extend(scene.get_archived_classes());
    for file in scene.get_sdk_files() {
        classes.extend(file.get_classes(&scene.registry));
    }
    let mut by_name: HashMap<String, Vec<ClassKey>> = HashMap::new();
    let mut ns_of: HashMap<ClassKey, Option<i32>> = HashMap::new();
    let mut file_of: HashMap<ClassKey, i32> = HashMap::new();
    let mut metas: Vec<(ClassKey, String, Option<i32>, i32)> = Vec::new();
    for class in &classes {
        let Some(key) = class_key_of_class(class) else {
            continue;
        };
        let name = class.get_name(&scene.registry);
        by_name.entry(name.clone()).or_default().push(key);
        info.names.insert(key, name.clone());
        info.categories.insert(key, class.get_category());
        ns_of.insert(key, class.declaring_namespace_sig_id);
        file_of.insert(key, class.declaring_file_id);
        metas.push((key, name, class.declaring_namespace_sig_id, class.declaring_file_id));
    }
    let (identity_by_qname, identity_by_short_file) = class_identity_maps(&metas, &ns_names);
    map_temp_classes(scene, &mut info, &identity_by_qname, &identity_by_short_file);
    collect_array_classes(scene, &mut info, &metas);
    populate_class_relations(scene, &mut info, &metas, &by_name, &ns_of, &file_of, &ns_names);
    info
}

fn class_identity_maps(metas: &[(ClassKey, String, Option<i32>, i32)], ns_names: &HashMap<i32, String>) -> (HashMap<String, ClassKey>, HashMap<(String, i32), ClassKey>) {
    let mut identity_by_qname: HashMap<String, ClassKey> = HashMap::new();
    let mut identity_by_short_file: HashMap<(String, i32), ClassKey> = HashMap::new();
    for (key, name, namespace, file) in metas {
        identity_by_short_file.entry((name.clone(), *file)).or_insert(*key);
        if let Some(namespace_id) = namespace {
            if let Some(namespace_name) = ns_names.get(namespace_id) {
                identity_by_qname.entry(format!("{}.{}", namespace_name, name)).or_insert(*key);
            }
        }
    }
    (identity_by_qname, identity_by_short_file)
}

fn map_temp_classes(scene: &Scene, info: &mut ClassInfo, identity_by_qname: &HashMap<String, ClassKey>, identity_by_short_file: &HashMap<(String, i32), ClassKey>) {
    for temp_id in 0..scene.registry.temp_class_sig_canonicalizer.len() {
        let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp_id) else {
            continue;
        };
        let short_name = match signature.class_name.rfind('.') {
            Some(dot) => &signature.class_name[dot + 1..],
            None => signature.class_name.as_str(),
        };
        let resolved = identity_by_qname
            .get(&signature.class_name)
            .copied()
            .or_else(|| identity_by_short_file.get(&(short_name.to_string(), signature.declaring_file_sig_id)).copied());
        if let Some(real) = resolved {
            info.temp_to_real.insert(temp_id as u32, real);
        }
    }
}

fn collect_array_classes(scene: &Scene, info: &mut ClassInfo, metas: &[(ClassKey, String, Option<i32>, i32)]) {
    let sdk_boundary = scene.registry.first_project_file_sig_id();
    for (key, name, _, file) in metas {
        if name == "Array" && *file < sdk_boundary {
            info.array_classes.push(*key);
        }
    }
    info.array_classes.sort();
    info.array_classes.dedup();
}

fn populate_class_relations(
    scene: &Scene,
    info: &mut ClassInfo,
    metas: &[(ClassKey, String, Option<i32>, i32)],
    by_name: &HashMap<String, Vec<ClassKey>>,
    ns_of: &HashMap<ClassKey, Option<i32>>,
    file_of: &HashMap<ClassKey, i32>,
    ns_names: &HashMap<i32, String>,
) {
    for (key, _, _, _) in metas {
        let Some(class) = scene.get_class(match key {
            ClassKey::Real(id) => *id,
            ClassKey::Temp(_) => continue,
        }) else {
            continue;
        };
        let current_ns = *ns_of.get(key).unwrap_or(&None);
        let current_file = *file_of.get(key).unwrap_or(&-1);
        for heritage_name in class.heritage_classes.keys() {
            let trimmed = base_name_of(heritage_name);
            if trimmed.is_empty() {
                continue;
            }
            let (ns_hint, short_name) = match trimmed.rfind('.') {
                Some(dot) => (Some(trimmed[..dot].to_string()), &trimmed[dot + 1..]),
                None => (None, trimmed),
            };
            let lookup = ClassLookup { by_name, ns_of, file_of, ns_names };
            let resolved = resolve_base(&lookup, current_ns, current_file, ns_hint.as_deref(), short_name);
            if let Some(base_key) = resolved {
                info.children_of.entry(base_key).or_default().push(*key);
            }
            info.bases_of.entry(*key).or_default().push(BaseRef {
                key: resolved,
                name: short_name.to_string(),
            });
        }
        populate_class_methods(scene, info, key, &class);
    }
}

fn populate_class_methods(scene: &Scene, info: &mut ClassInfo, key: &ClassKey, class: &crate::model::ark_class::ArkClass) {
    for method in class.get_methods(&scene.registry, true) {
        let Some(sig_id) = method.get_method_sig_id() else {
            continue;
        };
        let name = method.get_name(&scene.registry);
        let arity = scene
            .registry
            .method_sig_canonicalizer
            .get(sig_id as usize)
            .map(|signature| signature.method_sub_signature.parameters.len())
            .unwrap_or(0);
        if method.base.is_abstract() {
            info.abstract_methods.insert(sig_id as i32);
        }
        info.methods.entry(*key).or_default().entry(name.clone()).or_default().push((sig_id as i32, arity));
        // Overloads live in the method's declare signatures; include them as dispatch
        // candidates (e.g. PromiseConstructor.resolve(T) selected by arity).
        if let Some(declare_ids) = method.get_declare_sig_ids() {
            for (id, declare) in declare_ids
                .iter()
                .filter_map(|id| scene.registry.method_sig_canonicalizer.get_ref(*id as usize).map(|declare| (id, declare)))
            {
                info.methods
                    .entry(*key)
                    .or_default()
                    .entry(name.clone())
                    .or_default()
                    .push((*id as i32, declare.method_sub_signature.parameters.len()));
            }
        }
    }
}

fn extends_or_implements(candidate: ClassKey, base: ClassKey, info: &ClassInfo) -> bool {
    if candidate == base {
        return true;
    }
    let base_name = info.names.get(&base).cloned();
    let mut stack = vec![candidate];
    let mut visited: HashSet<ClassKey> = HashSet::new();
    while let Some(current) = stack.pop() {
        if !visited.insert(current) {
            continue;
        }
        let Some(bases) = info.bases_of.get(&current) else {
            continue;
        };
        for base_ref in bases {
            if match_base_ref(base_ref, base, base_name.as_deref(), &mut stack) {
                return true;
            }
        }
    }
    false
}

pub(in crate::graph) fn compute_descendants(base: ClassKey, info: &ClassInfo) -> Vec<ClassKey> {
    let mut out = vec![base];
    let mut seen: HashSet<ClassKey> = HashSet::new();
    seen.insert(base);
    let mut head = 0;
    while head < out.len() {
        let current = out[head];
        head += 1;
        let Some(children) = info.children_of.get(&current) else {
            continue;
        };
        for child in children {
            if seen.insert(*child) {
                out.push(*child);
            }
        }
    }
    for candidate in info.bases_of.keys() {
        if out.contains(candidate) {
            continue;
        }
        if extends_or_implements(*candidate, base, info) {
            out.push(*candidate);
        }
    }
    out.sort();
    out
}

pub(super) fn instantiations_in_method(scene: &Scene, info: &ClassInfo, method_id: i32) -> Vec<ClassKey> {
    let mut keys: Vec<ClassKey> = Vec::new();
    let Some(method) = scene.get_method(method_id as u32) else {
        return keys;
    };
    let Some(body) = method.get_body() else {
        return keys;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return keys;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return keys;
    };
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            collect_instantiation_keys(scene, info, stmt_id, &mut keys);
        }
    }
    keys
}

fn collect_instantiation_keys(scene: &Scene, info: &ClassInfo, stmt_id: crate::base::ir::StmtId, keys: &mut Vec<ClassKey>) {
    let StmtKind::Assign { right, .. } = scene.ir_arena.stmt(stmt_id).kind else {
        return;
    };
    match scene.ir_arena.value(right) {
        ValueData::NewExpr { class_type_id } => {
            if let Some(key) = class_key_of_type(scene, *class_type_id) {
                push_unique_key(keys, normalize_key(info, key));
            }
        }
        ValueData::NewArrayExpr { .. } => {
            for key in &info.array_classes {
                push_unique_key(keys, *key);
            }
        }
        _ => {}
    }
}

fn push_unique_key(keys: &mut Vec<ClassKey>, key: ClassKey) {
    if !keys.contains(&key) {
        keys.push(key);
    }
}

pub(super) fn entry_method_ids(scene: &Scene) -> Vec<i32> {
    let mut ids: Vec<i32> = Vec::new();
    for method in scene.get_all_methods() {
        if let Some(sig_id) = method.get_method_sig_id() {
            if !ids.contains(&(sig_id as i32)) {
                ids.push(sig_id as i32);
            }
        }
    }
    ids
}

pub fn pick_entries(scene: &Scene) -> Vec<i32> {
    let mut mains: Vec<i32> = Vec::new();
    for method in scene.get_all_methods() {
        if method.get_name(&scene.registry) != "main" {
            continue;
        }
        if let Some(sig_id) = method.get_method_sig_id() {
            mains.push(sig_id as i32);
        }
    }
    if !mains.is_empty() {
        mains.sort();
        mains.dedup();
        return mains;
    }
    let mut fallback: Vec<i32> = Vec::new();
    for method in scene.get_all_methods() {
        if method.get_body().and_then(|body| body.get_cfg()).is_none() {
            continue;
        }
        if let Some(sig_id) = method.get_method_sig_id() {
            fallback.push(sig_id as i32);
        }
    }
    fallback.sort();
    fallback.dedup();
    fallback
}

pub(super) fn edge_kind_for(info: &ClassInfo, class_key: ClassKey) -> CallEdgeKind {
    match info.categories.get(&class_key) {
        Some(&category) if category == class_category::INTERFACE => CallEdgeKind::Interface,
        _ => CallEdgeKind::Virtual,
    }
}

pub(super) fn emit_pending(info: &ClassInfo, graph: &mut CallGraph, virtual_edges: &mut Vec<RtaEdge>, pending: &PendingDispatch) {
    let kind = edge_kind_for(info, pending.target_class);
    graph.add_call_site(pending.caller, pending.target_sig, pending.stmt, kind);
    if pending.target_sig != pending.declared {
        virtual_edges.push(RtaEdge {
            caller: pending.caller,
            callee: pending.target_sig,
            stmt: pending.stmt,
        });
    }
}

fn match_base_ref(base_ref: &BaseRef, base: ClassKey, base_name: Option<&str>, stack: &mut Vec<ClassKey>) -> bool {
    match base_ref.key {
        Some(key) => {
            if key == base {
                return true;
            }
            stack.push(key);
            false
        }
        None => base_name == Some(base_ref.name.as_str()),
    }
}
