use crate::sdk_assets::get_lib_file;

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

pub fn is_global_path(file_path: &str, folders: &[String]) -> bool {
    folders.iter().any(|x| {
        if std::path::Path::new(x).is_absolute() {
            file_path.starts_with(x.as_str())
        } else {
            file_path.contains(&format!("/{}/", x))
        }
    })
}

pub fn load_global_api(reg: &mut crate::common::registry::Registry, ark_file: &crate::model::ark_file::ArkFile) {
    for &cid in ark_file.get_top_class_sig_ids() {
        let cls = match reg.class_sig_canonicalizer.get_model(cid as usize).cloned() {
            Some(c) => c,
            None => continue,
        };
        let name = cls.get_name(reg);
        if name.starts_with(crate::common::consts::ANONYMOUS_CLASS_PREFIX) {
            continue;
        }
        if cls.is_default_ark_class(reg) {
            for m in cls.get_methods(reg, true) {
                let mname = m.get_name(reg);
                if mname == crate::common::consts::DEFAULT_ARK_METHOD_NAME || mname.starts_with("%AM") {
                    continue;
                }
                if let Some(mid) = m.get_method_sig_id() {
                    load_api(reg, &mname, crate::common::registry::SdkGlobal::Method(mid), false);
                }
            }
        } else {
            load_api(reg, &name, crate::common::registry::SdkGlobal::Class(cid as i32), false);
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
        load_api(reg, &name, crate::common::registry::SdkGlobal::Namespace(ns.get_namespace_sig_id()), false);
        load_namespace_classes(reg, &ns);
    }
}

fn load_namespace_classes(reg: &mut crate::common::registry::Registry, ns: &crate::model::ark_namespace::ArkNamespace) {
    for &cid in ns.get_top_class_sig_ids() {
        let Some(cls) = reg.class_sig_canonicalizer.get_model(cid as usize).cloned() else {
            continue;
        };
        let name = cls.get_name(reg);
        if name.starts_with(crate::common::consts::ANONYMOUS_CLASS_PREFIX) {
            continue;
        }
        load_api(reg, &name, crate::common::registry::SdkGlobal::Class(cid as i32), false);
    }
    for child in ns.get_namespaces(reg) {
        let name = child.get_name(reg);
        load_api(reg, &name, crate::common::registry::SdkGlobal::Namespace(child.get_namespace_sig_id()), false);
        load_namespace_classes(reg, &child);
    }
}

fn entry_lib_rank(reg: &crate::common::registry::Registry, entry: &crate::common::registry::SdkGlobal) -> Option<u32> {
    let class_id = match entry {
        crate::common::registry::SdkGlobal::Class(id) => *id,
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

fn load_api(reg: &mut crate::common::registry::Registry, name: &str, entry: crate::common::registry::SdkGlobal, override_first: bool) {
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

pub fn get_sdk_global(reg: &crate::common::registry::Registry, name: &str) -> Option<crate::common::registry::SdkGlobal> {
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
