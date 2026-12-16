use crate::base::r#type::TypeData;
use crate::common::registry::{Registry, SdkGlobal};
use crate::common::type_inference::BUILTIN_ARRAY;
use crate::model::builder::ark_method_builder::{find_class_in_file, resolve_import_file};
use crate::utils::type_utils::is_unclear;

pub fn infer_sdk_signature_parameters(reg: &mut Registry) {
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
            for mid in collect_method_ids(reg, cid) {
                for sid in collect_signature_ids(reg, mid) {
                    infer_signature_parameters(reg, sid, cid, fid);
                }
            }
        }
        clear_anonymous_signature_parameter_names(reg, &class_ids);
    }
}

fn clear_anonymous_signature_parameter_names(reg: &mut Registry, class_ids: &[u32]) {
    for &cid in class_ids {
        let class_name = match reg.class_sig_canonicalizer.get(cid as usize) {
            Some(signature) => signature.class_name.clone(),
            None => continue,
        };
        for mid in collect_method_ids(reg, cid) {
            let is_anonymous = match reg.method_sig_canonicalizer.get(mid as usize) {
                Some(signature) => signature.method_sub_signature.method_name.starts_with("%AM"),
                None => continue,
            };
            if !is_anonymous {
                continue;
            }
            let _ = &class_name;
            for sid in collect_signature_ids(reg, mid) {
                if let Some(signature) = reg.method_sig_canonicalizer.get_mut(sid as usize) {
                    for parameter in &mut signature.method_sub_signature.parameters {
                        parameter.name = String::new();
                    }
                }
            }
        }
    }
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
        ids.insert(crate::base::ids::MethodId::new(id));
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

fn infer_signature_parameters(reg: &mut Registry, sig_id: u32, class_id: u32, file_id: usize) {
    let param_types: Vec<u32> = match reg.method_sig_canonicalizer.get_ref(sig_id as usize) {
        Some(sig) => sig.method_sub_signature.parameters.iter().map(|p| p.type_id).collect(),
        None => return,
    };
    let mut resolved = Vec::with_capacity(param_types.len());
    let mut changed = false;
    for &tid in &param_types {
        let nid = infer_type_id(reg, tid, class_id, file_id);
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

fn infer_type_id(reg: &mut Registry, type_id: u32, class_id: u32, file_id: usize) -> u32 {
    if !is_unclear(type_id) {
        return type_id;
    }
    let t = match reg.type_canonicalizer.get(type_id) {
        Some(t) => t,
        None => return type_id,
    };
    match t {
        TypeData::UnclearReference { name, real_generic_type_ids } => infer_unclear_reference(reg, &name, real_generic_type_ids, class_id, file_id, type_id),
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => {
            let new_base = infer_type_id(reg, base_type_id, class_id, file_id);
            if new_base != base_type_id {
                reg.array_type_id(new_base, dimension, readonly_flag)
            } else {
                type_id
            }
        }
        TypeData::Union { type_ids, curr_type_id } => {
            let (ids, changed) = infer_members(reg, &type_ids, class_id, file_id);
            if changed { reg.union_type_id(&ids, curr_type_id) } else { type_id }
        }
        TypeData::Intersection { type_ids } => {
            let (ids, changed) = infer_members(reg, &type_ids, class_id, file_id);
            if changed { reg.intersection_type_id(&ids) } else { type_id }
        }
        TypeData::Tuple { type_ids, readonly_flag } => {
            let (ids, changed) = infer_members(reg, &type_ids, class_id, file_id);
            if changed { reg.tuple_type_id(&ids, readonly_flag) } else { type_id }
        }
        _ => type_id,
    }
}

fn infer_members(reg: &mut Registry, type_ids: &[u32], class_id: u32, file_id: usize) -> (Vec<u32>, bool) {
    let mut ids = Vec::with_capacity(type_ids.len());
    let mut changed = false;
    for &id in type_ids {
        let nid = infer_type_id(reg, id, class_id, file_id);
        if nid != id {
            changed = true;
        }
        ids.push(nid);
    }
    (ids, changed)
}

fn infer_unclear_reference(reg: &mut Registry, name: &str, generics: Option<Vec<u32>>, class_id: u32, file_id: usize, original: u32) -> u32 {
    if name == BUILTIN_ARRAY {
        if let Some(g) = &generics {
            if let Some(&first) = g.first() {
                return reg.array_type_id(first, 1, None);
            }
        }
    }
    if name.contains('.') || name.contains(':') || name.contains('-') || name.contains('<') {
        return original;
    }
    let resolved = match infer_type_id_by_name(reg, name, class_id, file_id) {
        Some(id) => id,
        None => return original,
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
    if found.is_none() {
        if let (Some(from), Some(origin)) = (import_from, import_origin) {
            let target = {
                let file = reg.file_sig_canonicalizer.get_model(file_id)?;
                resolve_import_file(reg, file, &from)
            };
            if let Some(tf) = target {
                if let Some(c) = find_class_in_file(reg, &tf, &origin) {
                    found = Some(c.get_class_sig_id());
                }
            }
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
