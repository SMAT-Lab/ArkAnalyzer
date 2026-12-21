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

pub mod assets;

use crate::sdk::assets::get_lib_file;

pub const BUILT_IN_NAME: &str = "built-in";
const DEFAULT_ES_VERSION_ENTRY: &str = "lib.es2021.d.ts";

pub fn es_version_entry(version: &str) -> &'static str {
    match version {
        "ES2017" => "lib.es2020.d.ts",
        _ => "lib.es2021.d.ts",
    }
}

pub fn extract_lib_references(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("///") {
            continue;
        }
        let mut search = trimmed;
        while let Some(pos) = search.find("reference lib=\"") {
            let rest = &search[pos + 15..];
            if let Some(end) = rest.find('"') {
                refs.push(rest[..end].to_string());
            }
            search = &search[pos + 15..];
        }
    }
    refs
}

pub fn fetch_built_in_files() -> Vec<(String, &'static str)> {
    fetch_built_in_files_with_entry(DEFAULT_ES_VERSION_ENTRY)
}

pub fn fetch_built_in_files_with_entry(entry: &str) -> Vec<(String, &'static str)> {
    let mut result: Vec<(String, &'static str)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    dfs(entry, &mut result, &mut seen);
    result
}

#[doc(alias = "isGlobalPath")]
pub fn is_global_path(file_path: &str, folders: &[String]) -> bool {
    folders.iter().any(|x| {
        if std::path::Path::new(x).is_absolute() {
            file_path.starts_with(x.as_str())
        } else {
            file_path.contains(&format!("/{}/", x))
        }
    })
}

pub fn load_global_api(reg: &mut crate::registry::Registry, ark_file: &crate::model::ark_file::ArkFile) {
    for &cid in ark_file.get_top_class_sig_ids() {
        let cls = match reg.class_sig_canonicalizer.get_model(cid as usize).cloned() {
            Some(c) => c,
            None => continue,
        };
        let name = cls.get_name(reg);
        if name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
            continue;
        }
        if cls.is_default_ark_class(reg) {
            load_default_class_methods(reg, &cls);
        } else {
            load_api(reg, &name, crate::registry::SdkGlobal::Class(cid as i32), false);
        }
    }
    let file_id = ark_file.get_file_sig_id();
    let namespace_count = reg.namespace_sig_canonicalizer.size();
    for id in 0..namespace_count {
        let Some(ns) = reg.namespace_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        if ns.get_declaring_file_id() != file_id {
            continue;
        }
        let name = ns.get_name(reg);
        load_api(reg, &name, crate::registry::SdkGlobal::Namespace(ns.get_namespace_sig_id()), false);
        load_namespace_classes(reg, &ns);
    }
    // Type aliases are loaded per file, like SdkUtils.loadGlobalAPI's aliasTypeMapIDs pass. Loading the
    // whole registry here would make sdkGlobalMap order depend on HashMap iteration order.
    let file_id = ark_file.get_file_sig_id();
    let mut aliases: Vec<(String, u32)> = Vec::new();
    for (name, id) in &reg.type_alias_defs {
        let alias_id = id.get();
        let Some(crate::base::r#type::TypeData::AliasType { method_sig_id, .. }) = reg.type_canonicalizer.get(alias_id) else {
            continue;
        };
        let Some(signature) = reg.method_sig_canonicalizer.get_ref(method_sig_id as usize) else {
            continue;
        };
        let Some(class) = reg.class_sig_canonicalizer.get_ref(signature.declaring_class_sig_id.max(0) as usize) else {
            continue;
        };
        if class.declaring_file_sig_id == file_id {
            aliases.push((name.clone(), alias_id));
        }
    }
    aliases.sort();
    for (name, alias_id) in aliases {
        load_api(reg, &name, crate::registry::SdkGlobal::TypeAlias(alias_id), true);
    }
}

fn load_default_class_methods(reg: &mut crate::registry::Registry, cls: &crate::model::ark_class::ArkClass) {
    for m in cls.get_methods(reg, true) {
        let mname = m.get_name(reg);
        if mname == crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME || mname.starts_with("%AM") {
            continue;
        }
        let Some(mid) = m.get_method_sig_id() else {
            continue;
        };
        load_api(reg, &mname, crate::registry::SdkGlobal::Method(mid), false);
    }
}

fn load_namespace_classes(reg: &mut crate::registry::Registry, ns: &crate::model::ark_namespace::ArkNamespace) {
    // TS's SdkUtils.loadGlobalAPI registers only file-level classes and the namespace entities
    // themselves; classes declared inside a namespace are reached through the namespace, not
    // as bare globals. Registering them globally made `new Point()` resolve an SDK namespace
    // member (`visionBase.Point`) where TS leaves `%unk Point`.
    for child in ns.get_namespaces(reg) {
        let name = child.get_name(reg);
        load_api(reg, &name, crate::registry::SdkGlobal::Namespace(child.get_namespace_sig_id()), false);
        load_namespace_classes(reg, &child);
    }
}

fn entry_lib_rank(reg: &crate::registry::Registry, entry: &crate::registry::SdkGlobal) -> Option<u32> {
    let class_id = match entry {
        crate::registry::SdkGlobal::Class(id) => *id,
        _ => return None,
    };
    if class_id < 0 {
        return None;
    }
    let signature = reg.class_sig_canonicalizer.get(class_id as usize)?;
    let file = reg.file_sig_canonicalizer.get(signature.declaring_file_sig_id.max(0) as usize)?;
    let base = file.file_name.clone();
    let digits: String = base
        .strip_prefix("lib.es")
        .and_then(|rest| rest.split('.').next())
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return Some(0);
    }
    digits.parse::<u32>().ok()
}

fn load_api(reg: &mut crate::registry::Registry, name: &str, entry: crate::registry::SdkGlobal, override_first: bool) {
    let incoming_rank = entry_lib_rank(reg, &entry);
    let existing_rank = reg.sdk_global_map.get(name).and_then(|list| list.first()).and_then(|first| entry_lib_rank(reg, first));
    let list = reg.sdk_global_map.entry(name.to_string()).or_default();
    if list.is_empty() {
        list.push(entry);
    } else if override_first {
        list.retain(|e| e != &entry);
        list.insert(0, entry);
    } else if !list.contains(&entry) {
        match (incoming_rank, existing_rank) {
            (Some(rank), Some(current)) if rank < current => list.insert(0, entry),
            _ => list.push(entry),
        }
    }
}

#[doc(alias = "getSdkGlobal")]
pub fn get_sdk_global(reg: &crate::registry::Registry, name: &str) -> Option<crate::registry::SdkGlobal> {
    reg.sdk_global_map.get(name).and_then(|l| l.first()).cloned()
}

fn dfs(name: &str, result: &mut Vec<(String, &'static str)>, seen: &mut std::collections::HashSet<String>) {
    if seen.contains(name) {
        return;
    }
    let content = match get_lib_file(name) {
        Some(c) => c,
        None => return,
    };
    for ref_name in extract_lib_references(content) {
        let child = format!("lib.{}.d.ts", ref_name);
        dfs(&child, result, seen);
    }
    if seen.insert(name.to_string()) {
        result.push((name.to_string(), content));
    }
}
