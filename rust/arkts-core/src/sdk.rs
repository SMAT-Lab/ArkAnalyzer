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
    for ns in ark_file.get_namespaces(reg) {
        let name = ns.get_name(reg);
        load_api(reg, &name, crate::common::registry::SdkGlobal::Namespace(ns.get_namespace_sig_id()), false);
    }
}

fn load_api(reg: &mut crate::common::registry::Registry, name: &str, entry: crate::common::registry::SdkGlobal, override_first: bool) {
    let list = reg.sdk_global_map.entry(name.to_string()).or_insert_with(Vec::new);
    if list.is_empty() {
        list.push(entry);
    } else if override_first {
        list.retain(|e| e != &entry);
        list.insert(0, entry);
    } else if !list.contains(&entry) {
        list.push(entry);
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
