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

use super::resolve::resolve_unclear_type;
use super::resolve::resolve_unclear_type_at;
use super::resolve::resolve_unclear_type_at_visited;
use super::resolve::resolve_unclear_type_in_file;
use crate::base::ir::StmtKind;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::scene::Scene;

fn collect_alias_type_ids(scene: &Scene) -> std::collections::HashMap<String, u32> {
    let mut aliases = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::AliasTypeDefine(index) = &stmt.kind {
            let alias_type_id = scene.ir_arena.alias_type_defines[*index as usize].alias_type_id;
            if let Some(TypeData::AliasType { alias_name, .. }) = scene.registry.type_canonicalizer.get(alias_type_id) {
                aliases.insert(alias_name, alias_type_id);
            }
        }
    }
    // SDK/built-in files do not get their default bodies built, so their type aliases never
    // appear as AliasTypeDefine statements; the alias registry still has them.
    for (name, id) in &scene.registry.type_alias_defs {
        if aliases.contains_key(name) {
            continue;
        }
        let alias_id = id.get();
        let Some(TypeData::AliasType { method_sig_id, .. }) = scene.registry.type_canonicalizer.get(alias_id) else {
            continue;
        };
        let declaring_file = scene
            .registry
            .method_sig_canonicalizer
            .get_ref(method_sig_id as usize)
            .and_then(|signature| scene.registry.class_sig_canonicalizer.get_ref(signature.declaring_class_sig_id.max(0) as usize))
            .map(|class| class.declaring_file_sig_id);
        let is_sdk = declaring_file
            .and_then(|file_id| scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize))
            .map(|file| !file.is_project_file())
            .unwrap_or(false);
        if is_sdk {
            aliases.insert(name.clone(), alias_id);
        }
    }
    aliases
}

fn alias_lookup(scene: &Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, name: &str) -> Option<u32> {
    if let Some(file_id) = scope_file {
        if let Some(alias_id) = scene.file_type_alias_index.get(&file_id).and_then(|map| map.get(name)) {
            return Some(*alias_id);
        }
        if let Some(alias_id) = imported_alias(scene, file_id, name) {
            return Some(alias_id);
        }
    }
    aliases.get(name).copied().filter(|alias_id| {
        alias_declaring_file(scene, *alias_id)
            .map(|file_id| {
                !scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(file_id.max(0) as usize)
                    .map(|file| file.is_project_file())
                    .unwrap_or(false)
            })
            .unwrap_or(true)
    })
}

pub(in crate::inference) fn alias_declaring_file(scene: &Scene, alias_id: u32) -> Option<i32> {
    match scene.registry.type_canonicalizer.get_ref(alias_id) {
        Some(TypeData::AliasType { method_sig_id, .. }) => scene
            .registry
            .method_sig_canonicalizer
            .get_ref(*method_sig_id as usize)
            .map(|signature| signature.declaring_class_sig_id)
            .and_then(|class_id| class_file_of(scene, class_id)),
        _ => None,
    }
}

fn resolve_alias_through_exports(scene: &Scene, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut std::collections::HashSet<i32>) -> Option<u32> {
    if !visited.insert(file.get_file_sig_id()) {
        return None;
    }
    if let Some(alias_id) = scene.file_type_alias_index.get(&file.get_file_sig_id()).and_then(|map| map.get(name)) {
        return Some(*alias_id);
    }
    if let Some(info) = file.get_export_info(name) {
        let alias_id = info
            .get_from()
            .and_then(|from| crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from))
            .and_then(|target| resolve_alias_through_exports(scene, &target, &info.get_origin_name(), visited));
        if let Some(alias_id) = alias_id {
            return Some(alias_id);
        }
    }
    if let Some(info) = file.get_import_info(name) {
        let alias_id = info
            .get_from()
            .and_then(|from| crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from))
            .and_then(|target| resolve_alias_through_exports(scene, &target, &info.get_origin_name(), visited));
        if let Some(alias_id) = alias_id {
            return Some(alias_id);
        }
    }
    None
}

pub(in crate::inference) fn imported_alias(scene: &Scene, file_id: i32, name: &str) -> Option<u32> {
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id as usize)?;
    let info = file.get_import_info(name)?;
    let from = info.get_from()?.to_string();
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, &from)?;
    let mut visited = std::collections::HashSet::new();
    resolve_alias_through_exports(scene, &target, &info.get_origin_name(), &mut visited)
}

pub(in crate::inference) fn class_file_of(scene: &Scene, class_sig_id: i32) -> Option<i32> {
    if class_sig_id <= 0 {
        return None;
    }
    scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize).map(|class| class.declaring_file_sig_id)
}

fn field_scope_file(scene: &Scene, signature: &crate::model::ark_signature::FieldSignature) -> Option<i32> {
    signature.declaring_class_sig_id.and_then(|id| class_file_of(scene, id)).or_else(|| {
        signature
            .declaring_namespace_sig_id
            .and_then(|id| scene.registry.namespace_sig_canonicalizer.get_ref(id as usize))
            .map(|namespace| namespace.declaring_file_sig_id)
    })
}

pub(in crate::inference) fn alias_original_is_tuple(scene: &Scene, alias_id: u32) -> bool {
    let Some(TypeData::AliasType { original_type_id, .. }) = scene.registry.type_canonicalizer.get(alias_id) else {
        return false;
    };
    matches!(scene.registry.type_canonicalizer.get_ref(original_type_id), Some(TypeData::Tuple { .. }))
}

/// Alias replacement plus resolution of non-alias unclear names (e.g. a class reference
/// inside a generic argument) through resolve_unclear_type_at.
fn alias_replacement_resolving(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    alias_replacement(scene, aliases, scope_file, type_id).or_else(|| if is_unclear(type_id) { resolve_unclear_type_at(scene, type_id, 0, scope_file) } else { None })
}

pub(in crate::inference) fn alias_replacement(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Union { .. })) {
        return alias_replacement_union(scene, aliases, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Array { .. })) {
        return alias_replacement_array(scene, aliases, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Tuple { .. })) {
        return alias_replacement_tuple(scene, aliases, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Intersection { .. })) {
        return alias_replacement_intersection(scene, aliases, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Class { .. })) {
        return alias_replacement_class(scene, aliases, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::AliasType { .. })) {
        return alias_replacement_alias_type(scene, aliases, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::TypeQuery { .. })) {
        return alias_replacement_type_query(scene, scope_file, type_id);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Keyof { .. })) {
        return alias_replacement_keyof(scene, aliases, scope_file, type_id);
    }
    alias_replacement_unclear(scene, aliases, scope_file, type_id)
}

fn alias_replacement_union(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let Some(TypeData::Union { type_ids, curr_type_id }) = scene.registry.type_canonicalizer.get(type_id) else {
        return None;
    };
    let members = type_ids.clone();
    let curr = curr_type_id;
    let mut changed = false;
    let mut rebuilt = Vec::with_capacity(members.len());
    for member in members {
        let keep_unresolved = matches!(scene.registry.type_canonicalizer.get_ref(member), Some(TypeData::UnclearReference { name, .. }) if alias_lookup(scene, aliases, scope_file, name.as_str()).map(|alias_id| alias_original_is_tuple(scene, alias_id)).unwrap_or(false));
        if keep_unresolved {
            rebuilt.push(member);
            continue;
        }
        match alias_replacement_resolving(scene, aliases, scope_file, member) {
            Some(new_id) => {
                changed = true;
                rebuilt.push(new_id);
            }
            None => rebuilt.push(member),
        }
    }
    if changed { Some(scene.registry.union_type_id(&rebuilt, curr)) } else { None }
}

fn alias_replacement_array(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let Some(TypeData::Array {
        base_type_id,
        dimension,
        readonly_flag,
    }) = scene.registry.type_canonicalizer.get(type_id)
    else {
        return None;
    };
    let base = base_type_id;
    let new_base = alias_replacement_resolving(scene, aliases, scope_file, base)?;
    Some(scene.registry.array_type_id(new_base, dimension, readonly_flag))
}

fn alias_replacement_tuple(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let Some(TypeData::Tuple { type_ids, readonly_flag }) = scene.registry.type_canonicalizer.get(type_id) else {
        return None;
    };
    let members = type_ids.clone();
    let mut changed = false;
    let mut rebuilt = Vec::with_capacity(members.len());
    for member in members {
        match alias_replacement_resolving(scene, aliases, scope_file, member) {
            Some(new_id) => {
                changed = true;
                rebuilt.push(new_id);
            }
            None => rebuilt.push(member),
        }
    }
    if changed { Some(scene.registry.tuple_type_id(&rebuilt, readonly_flag)) } else { None }
}

fn alias_replacement_intersection(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let Some(TypeData::Intersection { type_ids }) = scene.registry.type_canonicalizer.get(type_id) else {
        return None;
    };
    let members = type_ids.clone();
    let mut changed = false;
    let mut rebuilt = Vec::with_capacity(members.len());
    for member in members {
        match alias_replacement_resolving(scene, aliases, scope_file, member) {
            Some(new_id) => {
                changed = true;
                rebuilt.push(new_id);
            }
            None => rebuilt.push(member),
        }
    }
    if changed { Some(scene.registry.intersection_type_id(&rebuilt)) } else { None }
}

fn alias_replacement_class(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let Some(TypeData::Class {
        class_sig_id,
        temp_sig_id,
        real_generic_type_ids,
        ..
    }) = scene.registry.type_canonicalizer.get_ref(type_id).cloned()
    else {
        return None;
    };
    let args = real_generic_type_ids?;
    let mut changed = false;
    let mut rebuilt = Vec::with_capacity(args.len());
    for arg in args {
        match alias_replacement_resolving(scene, aliases, scope_file, arg) {
            Some(new_id) => {
                changed = true;
                rebuilt.push(new_id);
            }
            None => rebuilt.push(arg),
        }
    }
    if !changed {
        return None;
    }
    let signature = if class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)
    } else {
        temp_sig_id.and_then(|id| scene.registry.temp_class_sig_canonicalizer.get(id as usize))
    }?;
    Some(scene.registry.class_type_id(&signature, Some(rebuilt)))
}

fn alias_replacement_alias_type(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let alias_parts = match scene.registry.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            real_generic_type_ids: Some(reals),
        }) => Some((*method_sig_id, alias_name.clone(), *original_type_id, generic_type_ids.clone(), reals.clone())),
        _ => None,
    };
    let (method_sig_id, alias_name, original_type_id, generic_type_ids, reals) = alias_parts?;
    let mut changed = false;
    let mut rebuilt = Vec::with_capacity(reals.len());
    for arg in reals {
        match alias_replacement_resolving(scene, aliases, scope_file, arg) {
            Some(new_id) => {
                changed = true;
                rebuilt.push(new_id);
            }
            None => rebuilt.push(arg),
        }
    }
    if changed {
        return Some(scene.registry.alias_type_id(method_sig_id, &alias_name, original_type_id, generic_type_ids, Some(rebuilt)));
    }
    None
}

fn alias_replacement_type_query(scene: &mut Scene, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let Some(TypeData::TypeQuery {
        op_is_local,
        op_name,
        declaring_key,
        generic_type_ids,
    }) = scene.registry.type_canonicalizer.get_ref(type_id).cloned()
    else {
        return None;
    };
    if !op_is_local {
        let text = super::resolve::resolve_type_query_this_field_text(scene, &op_name, scope_file)?;
        return Some(scene.registry.type_query_type_id(op_is_local, &text, declaring_key, generic_type_ids));
    }
    let text = super::resolve::resolve_type_query_local_text(scene, &op_name, scope_file)?;
    Some(scene.registry.type_query_type_id(op_is_local, &text, declaring_key, generic_type_ids))
}

fn alias_replacement_keyof(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let TypeData::Keyof { op_type_id } = scene.registry.type_canonicalizer.get_ref(type_id)? else {
        return None;
    };
    let op_type_id = *op_type_id;
    alias_replacement_resolving(scene, aliases, scope_file, op_type_id).map(|new_op| scene.registry.keyof_type_id(new_op))
}

fn alias_replacement_unclear(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, scope_file: Option<i32>, type_id: u32) -> Option<u32> {
    let (name, real_generic_type_ids) = match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::UnclearReference { name, real_generic_type_ids } => (name.clone(), real_generic_type_ids.clone()),
        _ => return None,
    };
    let alias_id = alias_lookup(scene, aliases, scope_file, &name)?;
    let Some(mut reals) = real_generic_type_ids else {
        return Some(alias_id);
    };
    let (method_sig_id, alias_name, original_type_id, generic_type_ids) = match scene.registry.type_canonicalizer.get(alias_id)? {
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            ..
        } => (method_sig_id, alias_name.clone(), original_type_id, generic_type_ids.clone()),
        _ => return Some(alias_id),
    };
    let declared_generics: Vec<u32> = generic_type_ids.clone().unwrap_or_default();
    for &generic_id in declared_generics.get(reals.len()..).unwrap_or_default() {
        let default_type_id = match scene.registry.type_canonicalizer.get(generic_id) {
            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or(generic_id),
            _ => generic_id,
        };
        reals.push(default_type_id);
    }
    Some(scene.registry.alias_type_id(method_sig_id, &alias_name, original_type_id, Some(declared_generics), Some(reals)))
}

type AliasUpdate = (usize, Vec<(usize, u32)>, Option<u32>);

pub(in crate::inference) fn resolve_type_aliases(scene: &mut Scene) {
    let aliases = collect_alias_type_ids(scene);
    if aliases.is_empty() {
        return;
    }
    let method_count = scene.registry.method_sig_canonicalizer.size();
    let mut updates: Vec<AliasUpdate> = Vec::new();
    for id in 0..method_count {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let scope_file = class_file_of(scene, signature.declaring_class_sig_id);
        // TS resolves parameter types only once in `ArkTsMethodInference.preInfer`; Rust's
        // `infer_method_parameters` mirrors that pass with the same visited-set semantics.
        // Re-running alias replacement over parameters would resolve members TS left temporary.
        let param_updates = Vec::new();
        let return_update = alias_replacement(scene, &aliases, scope_file, signature.method_sub_signature.return_type_id);
        if !param_updates.is_empty() || return_update.is_some() {
            updates.push((id, param_updates, return_update));
        }
    }
    for (id, param_updates, return_update) in updates {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) else {
            continue;
        };
        for (index, new_id) in param_updates {
            if let Some(parameter) = signature.method_sub_signature.parameters.get_mut(index) {
                parameter.type_id = new_id;
            }
        }
        if let Some(new_id) = return_update {
            signature.method_sub_signature.return_type_id = new_id;
        }
    }
    let field_count = scene.registry.field_sig_canonicalizer.size();
    let mut field_updates: Vec<(usize, u32)> = Vec::new();
    for id in 0..field_count {
        let Some(signature) = scene.registry.field_sig_canonicalizer.get(id) else {
            continue;
        };
        let scope_file = field_scope_file(scene, &signature);
        if let Some(new_id) = alias_replacement(scene, &aliases, scope_file, signature.type_id) {
            field_updates.push((id, new_id));
        }
    }
    for (id, new_id) in field_updates {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(id) {
            signature.type_id = new_id;
        }
    }
}

pub(in crate::inference) fn resolve_alias_type_defines(scene: &mut Scene) {
    let candidates: Vec<(usize, u32)> = scene
        .ir_arena
        .stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::AliasTypeDefine(index) => Some((*index as usize, scene.ir_arena.alias_type_defines[*index as usize].right_type_id)),
            _ => None,
        })
        .collect();
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for (index, right_type_id) in candidates {
        let alias_type_id = scene.ir_arena.alias_type_defines[index].alias_type_id;
        let scope_file = match scene.registry.type_canonicalizer.get_ref(alias_type_id) {
            Some(TypeData::AliasType { method_sig_id, .. }) => scene
                .registry
                .method_sig_canonicalizer
                .get_ref(*method_sig_id as usize)
                .map(|signature| signature.declaring_class_sig_id)
                .and_then(|class_id| class_file_of(scene, class_id)),
            _ => None,
        };
        let resolved = match scope_file {
            Some(file_id) => resolve_unclear_type_in_file(scene, right_type_id, file_id),
            None => resolve_unclear_type(scene, right_type_id),
        };
        if let Some(new_right) = resolved {
            updates.push((index, new_right));
        }
    }
    for (index, new_right) in updates {
        scene.ir_arena.alias_type_defines[index].right_type_id = new_right;
    }
}

pub(in crate::inference) fn resolve_alias_reference(scene: &mut Scene, alias_id: u32, generic_ids: Option<Vec<u32>>) -> Option<u32> {
    if let Some(crate::base::r#type::TypeData::AliasType {
        method_sig_id,
        alias_name,
        original_type_id,
        generic_type_ids,
        ..
    }) = scene.registry.type_canonicalizer.get(alias_id)
    {
        let reals = match generic_ids {
            Some(reals) if !reals.is_empty() => reals,
            _ => return Some(alias_id),
        };
        let mut reals = reals;
        let generic_ids_vec: Vec<u32> = generic_type_ids.clone().unwrap_or_default();
        for &generic_id in generic_ids_vec.get(reals.len()..).unwrap_or_default() {
            let default_type_id = match scene.registry.type_canonicalizer.get(generic_id) {
                Some(crate::base::r#type::TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or_else(|| scene.registry.unknown_type_id()),
                _ => scene.registry.unknown_type_id(),
            };
            reals.push(default_type_id);
        }
        // SDK d.ts files keep same-file class references as UnclearReference at build time
        // (the class tier is deferred to inference). TS already holds the resolved members
        // when it substitutes the alias, so evolve the original in the alias' own file
        // scope first and then apply the real generic arguments to the resolved type.
        let mut resolved_original = original_type_id;
        if let Some(file_id) = alias_declaring_file(scene, alias_id) {
            if let Some(evolved) = resolve_unclear_type_at_visited(scene, original_type_id, 0, Some(file_id), &mut std::collections::HashSet::new()) {
                resolved_original = evolved;
            }
        }
        let mut visited = Vec::new();
        let substituted = crate::base::r#type::replace_type_with_real(&mut scene.registry, resolved_original, Some(&reals), &mut visited);
        return Some(scene.registry.alias_type_id(method_sig_id, &alias_name, substituted, Some(generic_ids_vec), Some(reals)));
    }
    Some(alias_id)
}
