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

use crate::model::ark_class::ArkClass;
use crate::registry::Registry;

pub(super) fn class_is_library(reg: &Registry, cls: &ArkClass) -> bool {
    let file_id = cls.get_declaring_file_id();
    if file_id >= 0 {
        reg.file_sig_canonicalizer.get_model(file_id as usize).map(|f| !f.is_project_file()).unwrap_or(true)
    } else {
        true
    }
}

fn split_heritage_base_name(name: &str) -> String {
    if let Some(lt) = name.find('<') {
        if let Some(gt) = name.rfind('>') {
            if gt > lt {
                return format!("{}{}", &name[..lt], &name[gt + 1..]);
            }
        }
    }
    name.to_string()
}

pub(crate) fn find_class_in_file(reg: &Registry, file: &crate::model::ark_file::ArkFile, name: &str) -> Option<ArkClass> {
    for &id in file.get_top_class_sig_ids() {
        if let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) {
            if c.get_name(reg) == name {
                return Some(c.clone());
            }
        }
    }
    None
}

pub(crate) fn resolve_import_file(reg: &Registry, declaring_file: &crate::model::ark_file::ArkFile, from: &str) -> Option<crate::model::ark_file::ArkFile> {
    let id = resolve_import_file_id(reg, declaring_file.get_absolute_file_path(), from)?;
    reg.file_sig_canonicalizer.get_model(id).cloned()
}

pub(crate) fn resolve_import_file_id(reg: &Registry, declaring_path: &str, from: &str) -> Option<usize> {
    if let Some(cached) = cached_import_file_id(reg, declaring_path, from) {
        return cached;
    }
    let resolved = resolve_import_file_id_uncached(reg, declaring_path, from);
    store_import_file_id(reg, declaring_path, from, resolved);
    resolved
}

fn resolve_import_file_id_uncached(reg: &Registry, declaring_path: &str, from: &str) -> Option<usize> {
    let mut module_main: Option<std::path::PathBuf> = None;
    if from.starts_with('@') {
        let mut candidate = String::with_capacity(from.len() + 6);
        candidate.push_str(from);
        candidate.push_str(".d.ts");
        if let Some(id) = reg.file_name_suffix_index.get(&candidate) {
            return Some(*id as usize);
        }
        candidate.truncate(from.len());
        candidate.push_str(".d.ets");
        if let Some(id) = reg.file_name_suffix_index.get(&candidate) {
            return Some(*id as usize);
        }
    }
    let joined = if from.starts_with('.') {
        let parent = std::path::Path::new(declaring_path).parent()?;
        parent.join(from)
    } else {
        let mut best: Option<(usize, &String)> = None;
        for (name, path) in reg.module_name2path_map.iter() {
            let matches = from.strip_prefix(name.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
            if matches && best.map(|(len, _)| name.len() > len).unwrap_or(true) {
                best = Some((name.len(), path));
            }
        }
        let (len, dir) = best?;
        let rest = from[len..].strip_prefix('/').unwrap_or(&from[len..]);
        if rest.is_empty() {
            if let Some(main) = reg.module_name2main_map.get(&from[..len]) {
                module_main = Some(std::path::Path::new(dir).join(main));
            }
        }
        std::path::Path::new(dir).join(rest)
    };
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(m) = module_main {
        candidates.push(m);
    }
    let append = |suffix: &str| {
        let mut path = joined.as_os_str().to_os_string();
        path.push(suffix);
        std::path::PathBuf::from(path)
    };
    candidates.extend([
        append(".ts"),
        append(".ets"),
        append(".d.ts"),
        append(".d.ets"),
        joined.with_extension("ts"),
        joined.with_extension("ets"),
        joined.with_extension("d.ts"),
        joined.join("index.ts"),
        joined.join("index.ets"),
        joined.clone(),
    ]);
    remember_import_files(reg);
    for cand in &candidates {
        if let Some(id) = file_id_at_known_path(reg, cand.to_str()?) {
            return Some(id);
        }
        let Some(canon) = canonicalize_import(cand) else {
            continue;
        };
        let canon_str = canon.to_string_lossy();
        if let Some(id) = file_id_at_canonical_path(reg, canon_str.as_ref()) {
            return Some(id);
        }
    }
    None
}

struct ImportPathCache {
    token: u64,
    file_len: usize,
    // Advances on every lookup so negative-entry invalidation runs once per file-growth event;
    // file_len advances only in remember_import_files, which still needs the old watermark.
    resolved_file_len: usize,
    missing: std::collections::HashSet<std::path::PathBuf>,
    canonical: std::collections::HashMap<std::path::PathBuf, std::path::PathBuf>,
    by_path: std::collections::HashMap<String, usize>,
    resolved: std::collections::HashMap<String, std::collections::HashMap<String, Option<usize>>>,
}

thread_local! {
    static IMPORT_PATH_CACHE: std::cell::RefCell<ImportPathCache> = std::cell::RefCell::new(ImportPathCache {
        token: 0,
        file_len: 0,
        resolved_file_len: 0,
        missing: std::collections::HashSet::new(),
        canonical: std::collections::HashMap::new(),
        by_path: std::collections::HashMap::new(),
        resolved: std::collections::HashMap::new(),
    });
}

fn prepare_import_cache(reg: &Registry, cache: &mut ImportPathCache) {
    let token = reg.identity();
    let len = reg.file_sig_canonicalizer.size();
    if cache.token != token || len < cache.file_len || len < cache.resolved_file_len {
        cache.by_path.clear();
        cache.missing.clear();
        cache.canonical.clear();
        cache.resolved.clear();
        cache.token = token;
        cache.file_len = 0;
        cache.resolved_file_len = len;
        return;
    }
    if len > cache.resolved_file_len {
        cache.resolved.retain(|_, entries| {
            entries.retain(|_, id| id.is_some());
            !entries.is_empty()
        });
        cache.resolved_file_len = len;
    }
}

fn cached_import_file_id(reg: &Registry, declaring_path: &str, from: &str) -> Option<Option<usize>> {
    IMPORT_PATH_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_import_cache(reg, &mut cache);
        cache.resolved.get(declaring_path).and_then(|entries| entries.get(from)).copied()
    })
}

fn store_import_file_id(reg: &Registry, declaring_path: &str, from: &str, id: Option<usize>) {
    IMPORT_PATH_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_import_cache(reg, &mut cache);
        if let Some(entries) = cache.resolved.get_mut(declaring_path) {
            entries.insert(from.to_string(), id);
        } else {
            let mut entries = std::collections::HashMap::new();
            entries.insert(from.to_string(), id);
            cache.resolved.insert(declaring_path.to_string(), entries);
        }
    })
}

fn canonicalize_import(path: &std::path::Path) -> Option<std::path::PathBuf> {
    IMPORT_PATH_CACHE.with(|slot| {
        let cache = slot.borrow();
        if cache.missing.contains(path) {
            return None;
        }
        if let Some(canonical) = cache.canonical.get(path) {
            return Some(canonical.clone());
        }
        drop(cache);
        match std::fs::canonicalize(path) {
            Ok(canonical) => {
                slot.borrow_mut().canonical.insert(path.to_path_buf(), canonical.clone());
                Some(canonical)
            }
            Err(_) => {
                slot.borrow_mut().missing.insert(path.to_path_buf());
                None
            }
        }
    })
}

fn remember_import_files(reg: &Registry) {
    IMPORT_PATH_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_import_cache(reg, &mut cache);
        let len = reg.file_sig_canonicalizer.size();
        if cache.file_len == len {
            return;
        }
        for id in cache.file_len..len {
            let Some(file) = reg.file_sig_canonicalizer.get_model(id) else {
                continue;
            };
            let path = file.get_absolute_file_path().to_string();
            if let Ok(canonical) = std::fs::canonicalize(&path) {
                cache.by_path.insert(canonical.to_string_lossy().into_owned(), id);
            }
            cache.by_path.insert(path, id);
        }
        cache.file_len = len;
    });
}

fn file_id_at_known_path(reg: &Registry, path: &str) -> Option<usize> {
    let indexed = IMPORT_PATH_CACHE.with(|slot| slot.borrow().by_path.get(path).copied());
    let id = indexed?;
    let file = reg.file_sig_canonicalizer.get_model(id)?;
    (file.get_absolute_file_path() == path).then_some(id)
}

fn file_id_at_canonical_path(reg: &Registry, path: &str) -> Option<usize> {
    if let Some(id) = file_id_at_known_path(reg, path) {
        return Some(id);
    }
    for id in 0..reg.file_sig_canonicalizer.size() {
        if let Some(file) = reg.file_sig_canonicalizer.get_model(id) {
            if file.get_absolute_file_path() == path {
                return Some(id);
            }
        }
    }
    None
}

fn resolve_sdk_module_file(reg: &Registry, from: &str) -> Option<crate::model::ark_file::ArkFile> {
    let dts = format!("{}.d.ts", from);
    let ts = format!("{}.ts", from);
    let ets = format!("{}.ets", from);
    let size = reg.file_sig_canonicalizer.size();
    for id in 0..size {
        if let Some(f) = reg.file_sig_canonicalizer.get_model(id) {
            if f.is_project_file() {
                continue;
            }
            let basename = std::path::Path::new(f.get_absolute_file_path())
                .file_name()
                .map(|b| b.to_string_lossy().to_string())
                .unwrap_or_default();
            if basename == dts || basename == ts || basename == ets {
                return Some(f.clone());
            }
        }
    }
    None
}

fn find_class_in_file_namespaces(reg: &Registry, file: &crate::model::ark_file::ArkFile, name: &str) -> Option<ArkClass> {
    for ns in file.get_namespaces(reg) {
        for &id in ns.get_top_class_sig_ids() {
            let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) else {
                continue;
            };
            if c.get_name(reg) == name {
                return Some(c.clone());
            }
        }
    }
    None
}

struct SuperClassCache {
    token: u64,
    file_len: usize,
    class_len: usize,
    by_class: std::collections::HashMap<i32, Option<i32>>,
}

thread_local! {
    static SUPER_CLASS_CACHE: std::cell::RefCell<SuperClassCache> = std::cell::RefCell::new(SuperClassCache {
        token: 0,
        file_len: 0,
        class_len: 0,
        by_class: std::collections::HashMap::new(),
    });
}

fn prepare_super_cache(reg: &Registry, cache: &mut SuperClassCache) {
    let token = reg.identity();
    let file_len = reg.file_sig_canonicalizer.size();
    let class_len = reg.class_sig_canonicalizer.size();
    if cache.token != token || file_len < cache.file_len || class_len < cache.class_len {
        cache.by_class.clear();
        cache.token = token;
        cache.file_len = file_len;
        cache.class_len = class_len;
        return;
    }
    if file_len > cache.file_len || class_len > cache.class_len {
        cache.by_class.retain(|_, id| id.is_some());
        cache.file_len = file_len;
        cache.class_len = class_len;
    }
}

fn cached_super_class(reg: &Registry, class_id: i32) -> Option<Option<i32>> {
    SUPER_CLASS_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_super_cache(reg, &mut cache);
        cache.by_class.get(&class_id).copied()
    })
}

fn store_super_class(reg: &Registry, class_id: i32, super_id: Option<i32>) {
    SUPER_CLASS_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_super_cache(reg, &mut cache);
        cache.by_class.insert(class_id, super_id);
    })
}

pub(crate) fn resolve_super_class_ref<'a>(reg: &'a Registry, cls: &ArkClass) -> Option<&'a ArkClass> {
    let class_id = cls.get_class_sig_id();
    if cached_super_class(reg, class_id).is_none() {
        let resolved = resolve_super_class_uncached(reg, cls);
        store_super_class(reg, class_id, resolved.as_ref().map(|class| class.get_class_sig_id()).filter(|id| *id >= 0));
    }
    match cached_super_class(reg, class_id) {
        Some(Some(id)) => reg.class_sig_canonicalizer.get_model(id as usize),
        _ => None,
    }
}

pub(crate) fn resolve_super_class(reg: &Registry, cls: &ArkClass) -> Option<ArkClass> {
    let class_id = cls.get_class_sig_id();
    if let Some(cached) = cached_super_class(reg, class_id) {
        return cached.and_then(|id| reg.class_sig_canonicalizer.get_model(id as usize).cloned());
    }
    let resolved = resolve_super_class_uncached(reg, cls);
    store_super_class(reg, class_id, resolved.as_ref().map(|class| class.get_class_sig_id()).filter(|id| *id >= 0));
    resolved
}

fn resolve_super_class_uncached(reg: &Registry, cls: &ArkClass) -> Option<ArkClass> {
    let super_name = cls.get_super_class_name();
    if super_name.is_empty() {
        return None;
    }
    let base_name = split_heritage_base_name(&super_name);
    let file_id = cls.get_declaring_file_id();
    if file_id < 0 {
        return None;
    }
    let file = reg.file_sig_canonicalizer.get_model(file_id as usize)?;
    if let Some(c) = find_class_in_file(reg, file, &base_name) {
        return Some(c);
    }
    if let Some(ns_id) = cls.get_declaring_namespace_sig_id() {
        if let Some(c) = find_class_in_namespace(reg, ns_id, &base_name) {
            return Some(c);
        }
    }
    let imports: Vec<(String, bool, String)> = file
        .import_infos
        .values()
        .filter(|info| info.get_import_clause_name() == base_name)
        .filter_map(|info| {
            let from = info.get_from()?.to_string();
            Some((from, info.is_default(), info.get_origin_name()))
        })
        .collect();
    for (from, is_default, origin_name) in imports {
        let Some(target_file) = resolve_import_file(reg, file, &from) else {
            continue;
        };
        if is_default {
            if let Some(c) = find_default_export_class(reg, &target_file) {
                return Some(c);
            }
        }
        if let Some(c) = find_class_in_file(reg, &target_file, &origin_name) {
            return Some(c);
        }
    }
    if base_name.contains('.') {
        let mut parts = base_name.splitn(2, '.');
        let prefix = parts.next().unwrap_or("");
        let suffix = parts.next().unwrap_or("");
        let imports: Vec<String> = file
            .import_infos
            .values()
            .filter(|info| info.get_import_clause_name() == prefix)
            .filter_map(|info| info.get_from().map(|from| from.to_string()))
            .collect();
        for from in imports {
            let Some(target_file) = resolve_import_file(reg, file, &from).or_else(|| resolve_sdk_module_file(reg, &from)) else {
                continue;
            };
            if let Some(c) = find_class_in_file_namespaces(reg, &target_file, suffix).or_else(|| find_class_in_file(reg, &target_file, suffix)) {
                return Some(c);
            }
        }
    }
    None
}

pub(crate) fn find_default_export_class(reg: &Registry, file: &crate::model::ark_file::ArkFile) -> Option<ArkClass> {
    for info in file.get_export_infos() {
        if !info.is_default() {
            continue;
        }
        let Some(crate::model::ark_export::ExportRef::Class(cid)) = info.ark_export else {
            continue;
        };
        if let Some(c) = reg.class_sig_canonicalizer.get_model(cid as usize) {
            return Some(c.clone());
        }
    }
    None
}

fn find_class_in_namespace(reg: &Registry, ns_id: i32, name: &str) -> Option<ArkClass> {
    let ns = reg.namespace_sig_canonicalizer.get_model(ns_id as usize)?;
    for &id in ns.get_top_class_sig_ids() {
        let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) else {
            continue;
        };
        if c.get_name(reg) == name {
            return Some(c.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ark_file::{ArkFile, language};
    use crate::model::ark_signature::FileSignature;

    fn temp_project(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("arkan-import-cache-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::canonicalize(&root).unwrap()
    }

    fn write_project_file(root: &std::path::Path, relative: &str, text: &str) -> std::path::PathBuf {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, text).unwrap();
        path
    }

    fn register_file(reg: &mut Registry, root: &std::path::Path, relative: &str) -> usize {
        let path = root.join(relative);
        let mut file = ArkFile::new(language::TYPESCRIPT);
        file.set_file_path(&path.to_string_lossy());
        file.set_project_file(true);
        file.set_file_signature(reg, &FileSignature::new("project", relative));
        file.get_file_sig_id() as usize
    }

    fn main_path(root: &std::path::Path) -> String {
        root.join("main.ts").to_string_lossy().into_owned()
    }

    #[test]
    fn relative_imports_resolve_extensions_and_directory_indexes() {
        let root = temp_project("relative");
        write_project_file(&root, "main.ts", "");
        write_project_file(&root, "dep.ts", "");
        write_project_file(&root, "dir/index.ts", "");
        write_project_file(&root, "other.ets", "");
        let mut reg = Registry::new();
        register_file(&mut reg, &root, "main.ts");
        let dep = register_file(&mut reg, &root, "dep.ts");
        let dir_index = register_file(&mut reg, &root, "dir/index.ts");
        let other = register_file(&mut reg, &root, "other.ets");

        let path = main_path(&root);
        assert_eq!(resolve_import_file_id(&reg, &path, "./dep"), Some(dep));
        assert_eq!(resolve_import_file_id(&reg, &path, "./dep.ts"), Some(dep));
        assert_eq!(resolve_import_file_id(&reg, &path, "./dir"), Some(dir_index));
        assert_eq!(resolve_import_file_id(&reg, &path, "./other"), Some(other));
        assert_eq!(resolve_import_file_id(&reg, &path, "./missing"), None);
        assert_eq!(resolve_import_file_id(&reg, &path, "./missing"), None);
        assert_eq!(resolve_import_file_id(&reg, &path, "./dep"), Some(dep));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn package_imports_resolve_entry_and_subpaths() {
        let root = temp_project("package");
        write_project_file(&root, "main.ts", "");
        write_project_file(&root, "pkg/index.ts", "");
        write_project_file(&root, "pkg/sub.ts", "");
        let mut reg = Registry::new();
        register_file(&mut reg, &root, "main.ts");
        let index = register_file(&mut reg, &root, "pkg/index.ts");
        let sub = register_file(&mut reg, &root, "pkg/sub.ts");
        let pkg_dir = root.join("pkg").to_string_lossy().into_owned();
        reg.module_name2path_map.insert("my-pkg".to_string(), pkg_dir);
        reg.module_name2main_map.insert("my-pkg".to_string(), "index.ts".to_string());

        let path = main_path(&root);
        assert_eq!(resolve_import_file_id(&reg, &path, "my-pkg"), Some(index));
        assert_eq!(resolve_import_file_id(&reg, &path, "my-pkg/sub"), Some(sub));
        assert_eq!(resolve_import_file_id(&reg, &path, "my-pkg/absent"), None);
        assert_eq!(resolve_import_file_id(&reg, &path, "my-pkg-extra"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn suffix_imports_resolve_from_the_file_name_index() {
        let root = temp_project("suffix");
        write_project_file(&root, "main.ts", "");
        write_project_file(&root, "@ohos/foo.d.ts", "");
        let mut reg = Registry::new();
        register_file(&mut reg, &root, "main.ts");
        let foo = register_file(&mut reg, &root, "@ohos/foo.d.ts");

        let path = main_path(&root);
        assert_eq!(resolve_import_file_id(&reg, &path, "@ohos/foo"), Some(foo));
        assert_eq!(resolve_import_file_id(&reg, &path, "@ohos/absent"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn import_cache_invalidates_negatives_once_per_file_growth() {
        let root = temp_project("cache");
        write_project_file(&root, "main.ts", "");
        write_project_file(&root, "dep.ts", "");
        write_project_file(&root, "other.ts", "");
        write_project_file(&root, "extra.ts", "");
        let mut reg = Registry::new();
        register_file(&mut reg, &root, "main.ts");
        let path = main_path(&root);

        assert_eq!(resolve_import_file_id(&reg, &path, "./dep"), None);
        assert_eq!(cached_import_file_id(&reg, &path, "./dep"), Some(None));

        let dep = register_file(&mut reg, &root, "dep.ts");
        assert_eq!(resolve_import_file_id(&reg, &path, "./dep"), Some(dep));
        assert_eq!(cached_import_file_id(&reg, &path, "./dep"), Some(Some(dep)));

        let other = register_file(&mut reg, &root, "other.ts");
        assert_eq!(cached_import_file_id(&reg, &path, "./dep"), Some(Some(dep)));
        store_import_file_id(&reg, &path, "./missing", None);
        assert_eq!(cached_import_file_id(&reg, &path, "./missing"), Some(None));

        let extra = register_file(&mut reg, &root, "extra.ts");
        assert_eq!(cached_import_file_id(&reg, &path, "./missing"), None);
        assert_eq!(resolve_import_file_id(&reg, &path, "./missing"), None);
        assert_eq!(resolve_import_file_id(&reg, &path, "./other"), Some(other));
        assert_eq!(resolve_import_file_id(&reg, &path, "./extra"), Some(extra));

        let mut fresh = Registry::new();
        register_file(&mut fresh, &root, "main.ts");
        assert_eq!(cached_import_file_id(&fresh, &path, "./dep"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
