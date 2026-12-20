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

use super::super::imports::resolve_import_type_spec;
use super::super::imports::resolve_namespace_import_member_type;
use super::super::lookup::find_qualified_class;
use super::super::members::resolve_enum_member_type;
use super::alias::alias_declaring_file;
use super::alias::alias_original_is_tuple;
use super::alias::imported_alias;
use super::alias::resolve_alias_reference;
use super::generics::pad_real_generic_type_ids;
use super::generics::resolve_padded_default_in_declaring_file;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::model::ark_class::ArkClass;
use crate::registry::SdkGlobal;
use crate::scene::Scene;
use std::collections::HashSet;

pub(in crate::inference) fn type_has_unclear_parts(scene: &Scene, type_id: u32) -> bool {
    if is_unclear(type_id) {
        return true;
    }
    let mut unclear = false;
    crate::base::r#type::for_each_held_type_id(&scene.registry, type_id, &mut |id| {
        if is_unclear(id) {
            unclear = true;
        }
    });
    unclear
}

pub(in crate::inference) fn resolve_unclear_type(scene: &mut Scene, type_id: u32) -> Option<u32> {
    resolve_unclear_type_at(scene, type_id, 0, None)
}

pub(in crate::inference) fn resolve_unclear_type_in_file(scene: &mut Scene, type_id: u32, file_id: i32) -> Option<u32> {
    resolve_unclear_type_at(scene, type_id, 0, Some(file_id))
}

pub(in crate::inference) fn find_namespace_by_name(scene: &Scene, name: &str) -> Option<crate::model::ark_namespace::ArkNamespace> {
    let index = &scene.registry.namespace_name_index;
    if !index.is_empty() {
        return index
            .get(name)
            .and_then(|ids| ids.iter().find_map(|id| scene.registry.namespace_sig_canonicalizer.get_model(*id as usize)))
            .cloned();
    }
    for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if namespace.get_name(&scene.registry) == name {
            return Some(namespace.clone());
        }
    }
    None
}

pub(in crate::inference) fn find_class_in_file(scene: &Scene, file_id: i32, name: &str) -> Option<ArkClass> {
    if !scene.class_name_index.is_empty() {
        let ids = scene.class_ids_by_name(name)?;
        return ids.iter().find_map(|id| {
            let class = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize)?;
            (class.declaring_file_id == file_id).then(|| class.clone())
        });
    }
    (0..scene.registry.class_sig_canonicalizer.size()).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        (class.declaring_file_id == file_id && class.get_signature(&scene.registry).class_name == name).then(|| class.clone())
    })
}

fn resolve_class_through_exports(scene: &Scene, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut std::collections::HashSet<i32>) -> Option<ArkClass> {
    if !visited.insert(file.get_file_sig_id()) {
        return None;
    }
    if let Some(class) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(&scene.registry, file, name) {
        return Some(class);
    }
    if let Some(class) = resolve_class_export(scene, file, name, visited) {
        return Some(class);
    }
    resolve_class_import(scene, file, name, visited)
}

fn resolve_class_export(scene: &Scene, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut HashSet<i32>) -> Option<ArkClass> {
    let info = file.get_export_info(name)?;
    if let Some(crate::model::ark_export::ExportRef::Class(class_id)) = info.ark_export.as_ref() {
        if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(*class_id as usize) {
            return Some(class.clone());
        }
    }
    let from = info.get_from()?;
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from)?;
    resolve_class_through_exports(scene, &target, &info.get_origin_name(), visited)
}

fn resolve_class_import(scene: &Scene, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut HashSet<i32>) -> Option<ArkClass> {
    let info = file.get_import_info(name)?;
    let from = info.get_from()?;
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from)?;
    if info.is_default() {
        crate::frontend::arkts::builder::ark_method_builder::find_default_export_class(&scene.registry, &target)
    } else {
        resolve_class_through_exports(scene, &target, &info.get_origin_name(), visited)
    }
}

pub(in crate::inference) fn find_imported_class(scene: &Scene, file_id: i32, name: &str) -> Option<ArkClass> {
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id as usize)?;
    let info = file.get_import_info(name)?;
    let from = info.get_from()?.to_string();
    let target_file = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, &from)?;
    let mut visited = std::collections::HashSet::new();
    if info.is_default() {
        crate::frontend::arkts::builder::ark_method_builder::find_default_export_class(&scene.registry, &target_file)
            .or_else(|| resolve_class_through_exports(scene, &target_file, &info.get_origin_name(), &mut visited))
    } else {
        resolve_class_through_exports(scene, &target_file, &info.get_origin_name(), &mut visited)
    }
}

/// TS's `ArkNewArrayExpr.inferType` evolves the literal's base type in the method scope, so a
/// `keyof` operand inside the element union (e.g. `[p1, p2]` with `p2: keyof PersonType`) must
/// resolve against the declaring file too; only `keyof` members are rewritten so the stale temp
/// alias member stays in its original position for TS's container ordering.
pub(in crate::inference) fn resolve_keyof_operands_in_file(scene: &mut Scene, type_id: u32, depth: u32, scope_file: i32) -> Option<u32> {
    if depth > 6 {
        return None;
    }
    match scene.registry.type_canonicalizer.get_ref(type_id).cloned()? {
        TypeData::Keyof { op_type_id } => {
            let new_op = resolve_unclear_type_at(scene, op_type_id, 0, Some(scope_file))?;
            (new_op != op_type_id).then(|| scene.registry.keyof_type_id(new_op))
        }
        TypeData::Union { type_ids, curr_type_id } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for member in type_ids {
                match resolve_keyof_operands_in_file(scene, member, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(member),
                }
            }
            changed.then(|| scene.registry.union_type_id(&resolved, curr_type_id))
        }
        TypeData::Intersection { type_ids } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for member in type_ids {
                match resolve_keyof_operands_in_file(scene, member, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(member),
                }
            }
            changed.then(|| scene.registry.intersection_type_id(&resolved))
        }
        TypeData::Tuple { type_ids, readonly_flag } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for member in type_ids {
                match resolve_keyof_operands_in_file(scene, member, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(member),
                }
            }
            changed.then(|| scene.registry.tuple_type_id(&resolved, readonly_flag))
        }
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => resolve_keyof_operands_in_file(scene, base_type_id, depth + 1, scope_file).map(|base| scene.registry.array_type_id(base, dimension, readonly_flag)),
        _ => None,
    }
}

/// A `typeof` query on a bare identifier that names no local, import, or file symbol is an
/// unknown value in TS (`typeof globalThis` in an interface field), so it prints
/// `typeof unknown` rather than the identifier.
pub(in crate::inference) fn type_query_unknown_local(scene: &Scene, scope_file: Option<i32>, op_name: &str) -> bool {
    if op_name.is_empty() || !op_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
        return false;
    }
    if scene.local_name_index.contains_key(op_name) {
        return false;
    }
    let Some(file_id) = scope_file else {
        return false;
    };
    let Some(file) = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize) else {
        return false;
    };
    if file.get_import_info(op_name).is_some() {
        return false;
    }
    find_class_in_file(scene, file_id, op_name).is_none()
}

pub(in crate::inference) fn resolve_unclear_type_at(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>) -> Option<u32> {
    let mut visited = HashSet::new();
    resolve_unclear_type_at_visited(scene, type_id, depth, scope_file, &mut visited)
}

/// TS's `inferUnclearedTypeID` tracks visited types across a union/tuple/array resolution: a
/// member reached earlier as a nested type (e.g. the element type of an array member) is kept
/// unchanged when the union later visits that same type id directly.
pub(in crate::inference) fn resolve_unclear_type_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    if depth > 4 {
        return None;
    }
    if !visited.insert(type_id) {
        return None;
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Union { .. })) {
        return resolve_union_at_visited(scene, type_id, depth, scope_file, visited);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Tuple { .. })) {
        return resolve_tuple_at_visited(scene, type_id, depth, scope_file, visited);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Intersection { .. })) {
        return resolve_intersection_at_visited(scene, type_id, depth, scope_file, visited);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Array { .. })) {
        return resolve_array_at_visited(scene, type_id, depth, scope_file, visited);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::AliasType { .. })) {
        return resolve_alias_at_visited(scene, type_id, depth, scope_file, visited);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::TypeQuery { .. })) {
        return resolve_type_query_at_visited(scene, type_id, depth, scope_file);
    }
    if matches!(
        scene.registry.type_canonicalizer.get_ref(type_id),
        Some(TypeData::Class { class_sig_id, real_generic_type_ids: Some(_), .. }) if *class_sig_id > 0
    ) {
        return resolve_class_generics_at_visited(scene, type_id, depth, scope_file, visited);
    }
    if matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Keyof { .. })) {
        return resolve_keyof_at_visited(scene, type_id, depth, scope_file, visited);
    }
    resolve_named_unclear_type(scene, type_id, depth, scope_file, visited)
}

fn resolve_union_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let Some(TypeData::Union { type_ids, curr_type_id }) = scene.registry.type_canonicalizer.get(type_id) else {
        return None;
    };
    let members = type_ids.clone();
    let curr = curr_type_id;
    let mut changed = false;
    let mut resolved = Vec::with_capacity(members.len());
    for member in members {
        // Tuple aliases keep their bare union member (matches alias_replacement).
        let keep = matches!(
            scene.registry.type_canonicalizer.get_ref(member),
            Some(TypeData::UnclearReference { name, .. })
                if scope_file
                    .and_then(|file_id| scene.file_type_alias_index.get(&file_id))
                    .and_then(|map| map.get(name.as_str()))
                    .copied()
                    .or_else(|| scene.type_alias_index.get(name.as_str()).map(|id| id.get()))
                    .map(|alias_id| alias_original_is_tuple(scene, alias_id))
                    .unwrap_or(false)
        );
        if keep {
            resolved.push(member);
            continue;
        }
        match resolve_unclear_type_at_visited(scene, member, depth + 1, scope_file, visited) {
            Some(new_id) => {
                changed = true;
                resolved.push(new_id);
            }
            None => resolved.push(member),
        }
    }
    if changed { Some(scene.registry.union_type_id(&resolved, curr)) } else { None }
}

fn resolve_tuple_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let Some(TypeData::Tuple { type_ids, readonly_flag }) = scene.registry.type_canonicalizer.get(type_id) else {
        return None;
    };
    let members = type_ids.clone();
    let mut changed = false;
    let mut resolved = Vec::with_capacity(members.len());
    for member in members {
        match resolve_unclear_type_at_visited(scene, member, depth + 1, scope_file, visited) {
            Some(new_id) => {
                changed = true;
                resolved.push(new_id);
            }
            None => resolved.push(member),
        }
    }
    if changed { Some(scene.registry.tuple_type_id(&resolved, readonly_flag)) } else { None }
}

fn resolve_intersection_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let Some(TypeData::Intersection { type_ids }) = scene.registry.type_canonicalizer.get(type_id) else {
        return None;
    };
    let members = type_ids.clone();
    let mut changed = false;
    let mut resolved = Vec::with_capacity(members.len());
    for member in members {
        match resolve_unclear_type_at_visited(scene, member, depth + 1, scope_file, visited) {
            Some(new_id) => {
                changed = true;
                resolved.push(new_id);
            }
            None => resolved.push(member),
        }
    }
    if changed { Some(scene.registry.intersection_type_id(&resolved)) } else { None }
}

fn resolve_array_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let Some(TypeData::Array {
        base_type_id,
        dimension,
        readonly_flag,
    }) = scene.registry.type_canonicalizer.get(type_id)
    else {
        return None;
    };
    resolve_unclear_type_at_visited(scene, base_type_id, depth + 1, scope_file, visited).map(|new_base| scene.registry.array_type_id(new_base, dimension, readonly_flag))
}

fn resolve_alias_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let Some(TypeData::AliasType {
        method_sig_id,
        alias_name,
        original_type_id,
        generic_type_ids,
        real_generic_type_ids,
    }) = scene.registry.type_canonicalizer.get(type_id)
    else {
        return None;
    };
    let mut changed = false;
    let new_original = match resolve_unclear_type_at_visited(scene, original_type_id, depth + 1, scope_file, visited) {
        Some(new_original) => {
            changed = true;
            new_original
        }
        None => original_type_id,
    };
    let new_reals = match real_generic_type_ids {
        Some(reals) => {
            let mut rebuilt = Vec::with_capacity(reals.len());
            let mut reals_changed = false;
            for real in reals {
                match resolve_unclear_type_at_visited(scene, real, depth + 1, scope_file, visited) {
                    Some(new_id) => {
                        reals_changed = true;
                        rebuilt.push(new_id);
                    }
                    None => rebuilt.push(real),
                }
            }
            changed |= reals_changed;
            Some(rebuilt)
        }
        None => None,
    };
    if changed {
        Some(scene.registry.alias_type_id(method_sig_id, &alias_name, new_original, generic_type_ids, new_reals))
    } else {
        None
    }
}

fn resolve_type_query_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>) -> Option<u32> {
    let TypeData::TypeQuery {
        op_is_local,
        op_name,
        declaring_key,
        generic_type_ids,
    } = scene.registry.type_canonicalizer.get_ref(type_id).cloned()?
    else {
        return None;
    };
    let original_generic_ids = generic_type_ids.clone();
    let generic_type_ids = generic_type_ids.map(|ids| ids.into_iter().map(|id| resolve_unclear_type_at(scene, id, depth + 1, scope_file).unwrap_or(id)).collect::<Vec<_>>());
    if op_is_local {
        if let Some(text) = resolve_type_query_local_text(scene, &op_name, scope_file) {
            return Some(scene.registry.type_query_type_id(op_is_local, &text, declaring_key, generic_type_ids));
        }
    } else if let Some(text) = resolve_type_query_this_field_text(scene, &op_name, scope_file) {
        return Some(scene.registry.type_query_type_id(op_is_local, &text, declaring_key, generic_type_ids));
    }
    if generic_type_ids != original_generic_ids {
        return Some(scene.registry.type_query_type_id(op_is_local, &op_name, declaring_key, generic_type_ids));
    }
    None
}

pub(super) fn resolve_type_query_local_text(scene: &Scene, op_name: &str, scope_file: Option<i32>) -> Option<String> {
    // TS leaves `typeof importedVariable` as the variable name; only same-file
    // file-scope types resolve a TypeQuery local identifier.
    if let Some(resolved_type) = scope_file
        .and_then(|file_id| scene.registry.file_scope_types.get(&file_id))
        .and_then(|types| types.get(op_name).copied())
    {
        return Some(crate::base::r#type::type_to_string(&scene.registry, resolved_type));
    }
    type_query_unknown_local(scene, scope_file, op_name).then(|| "unknown".to_string())
}

pub(super) fn resolve_type_query_this_field_text(scene: &mut Scene, op_name: &str, scope_file: Option<i32>) -> Option<String> {
    let field_name = op_name.strip_prefix("this.")?;
    let file_id = scope_file?;
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize).cloned()?;
    for class in file.get_classes(&scene.registry) {
        if let Some(field) = class.get_field_with_name(&mut scene.registry, field_name) {
            let repr = field.get_signature(&scene.registry).to_string_repr(&scene.registry);
            let text = format!("this.<{repr}>");
            if text != op_name {
                return Some(text);
            }
            break;
        }
    }
    None
}

fn resolve_class_generics_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let class_parts = match scene.registry.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids: Some(reals),
            ..
        }) if *class_sig_id > 0 => Some((*class_sig_id, *temp_sig_id, reals.clone())),
        _ => None,
    };
    // A temp class (`%unk` declaring file) is not resolved through its pseudo class
    // signature: it falls through to the name-based resolution path below, like TS's
    // `inferUnclearedTypeID` branch for ClassTypes whose declaring file is unknown.
    let (class_sig_id, temp_sig_id, reals) = class_parts?;
    // Padded type-parameter defaults were interned while building the declaring file;
    // TS evolves them in that class's scope (`ErrorCallback<T = BusinessError>` in
    // @ohos.base.d.ts), not the caller's file. Try the call-site scope first so explicit
    // type arguments keep resolving where they were written, then the declaring file.
    let declaring_file = if class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize).map(|signature| signature.declaring_file_sig_id)
    } else {
        None
    };
    let mut changed = false;
    let mut rebuilt = Vec::with_capacity(reals.len());
    for real in reals {
        let resolved =
            resolve_unclear_type_at_visited(scene, real, depth + 1, scope_file, visited).or_else(|| declaring_file.and_then(|file_id| resolve_padded_default_in_declaring_file(scene, real, file_id)));
        match resolved {
            Some(new_id) => {
                changed = true;
                rebuilt.push(new_id);
            }
            None => rebuilt.push(real),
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

fn resolve_keyof_at_visited(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let TypeData::Keyof { op_type_id } = scene.registry.type_canonicalizer.get_ref(type_id)? else {
        return None;
    };
    let op_type_id = *op_type_id;
    resolve_unclear_type_at_visited(scene, op_type_id, depth + 1, scope_file, visited).map(|new_op| scene.registry.keyof_type_id(new_op))
}

fn resolve_named_unclear_type(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let (name, generic_ids) = unclear_named_type_parts(scene, type_id)?;
    if let Some(resolved) = resolve_import_type_spec_at(scene, &name, scope_file) {
        return Some(resolved);
    }
    let generic_ids = resolve_named_generic_ids(scene, generic_ids, depth, scope_file);
    if let Some(resolved) = resolve_builtin_array_alias(scene, &name, &generic_ids) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_scope_named_type(scene, &name, &generic_ids, scope_file) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_unique_sdk_class(scene, &name, &generic_ids, scope_file) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_sdk_global_named_type(scene, &name, &generic_ids, depth, scope_file, visited) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_alias_named_type(scene, &name, &generic_ids, depth, scope_file, visited) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_sdk_global_map_class(scene, &name, &generic_ids) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_qualified_named_class(scene, &name, &generic_ids, scope_file) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_enum_or_builtin_type(scene, &name, scope_file) {
        return Some(resolved);
    }
    resolve_unresolved_generic_args(scene, type_id, generic_ids)
}

fn unclear_named_type_parts(scene: &Scene, type_id: u32) -> Option<(String, Option<Vec<u32>>)> {
    let (name, generic_ids) = match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::UnclearReference { name, real_generic_type_ids } => (name.clone(), real_generic_type_ids),
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } if class_sig_id <= 0 => {
            let temp_sig_id = temp_sig_id?;
            let signature = scene.registry.temp_class_sig_canonicalizer.get(temp_sig_id as usize)?;
            (signature.class_name.clone(), real_generic_type_ids)
        }
        _ => return None,
    };
    Some((name, generic_ids))
}

fn resolve_import_type_spec_at(scene: &mut Scene, name: &str, scope_file: Option<i32>) -> Option<u32> {
    if !name.starts_with("import(") {
        return None;
    }
    resolve_import_type_spec(scene, name, scope_file)
}

fn resolve_named_generic_ids(scene: &mut Scene, generic_ids: Option<Vec<u32>>, depth: u32, scope_file: Option<i32>) -> Option<Vec<u32>> {
    generic_ids.map(|ids| {
        ids.into_iter()
            .map(|real| resolve_unclear_type_at(scene, real, depth + 1, scope_file).unwrap_or(real))
            .collect::<Vec<_>>()
    })
}

fn resolve_builtin_array_alias(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>) -> Option<u32> {
    if name != crate::registry::type_ids::BUILTIN_ARRAY {
        return None;
    }
    let first = *generic_ids.as_ref()?.first()?;
    Some(scene.registry.array_type_id(first, 1, None))
}

fn resolve_scope_named_type(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>, scope_file: Option<i32>) -> Option<u32> {
    let file_id = scope_file?;
    for class in [find_class_in_file(scene, file_id, name), find_imported_class(scene, file_id, name)].into_iter().flatten() {
        let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
            return Some(scene.registry.class_type_id(&signature, reals));
        }
    }
    resolve_namespace_import_member_type(scene, file_id, name)
}

fn resolve_unique_sdk_class(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>, scope_file: Option<i32>) -> Option<u32> {
    // A type reference inside an SDK method signature (`Promise<AVPlayer>` in
    // `media.createAVPlayer`) is resolved in the SDK file's scope, but when it flows into a
    // project method (callback parameter) the caller's file is not the declaring file. Fall
    // back to a unique same-named SDK class so such references resolve as TS does.
    let scope_is_declaration = scope_file
        .and_then(|id| scene.registry.file_sig_canonicalizer.get_model(id.max(0) as usize))
        .map(|file| {
            let file_name = file.get_name(&scene.registry);
            file_name.ends_with(".d.ts") || file_name.ends_with(".d.ets")
        })
        .unwrap_or(false);
    if scope_is_declaration {
        return None;
    }
    let ids = scene.class_ids_by_name(name)?;
    let mut sdk_classes = ids.iter().filter_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize)?;
        let is_sdk = class.declaring_file_id > 0
            && scene
                .registry
                .file_sig_canonicalizer
                .get_model(class.declaring_file_id as usize)
                .map(|file| !file.is_project_file())
                .unwrap_or(false);
        is_sdk.then(|| class.clone())
    });
    let class = sdk_classes.next()?;
    if sdk_classes.next().is_some() {
        return None;
    }
    let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
    let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
    Some(scene.registry.class_type_id(&signature, reals))
}

fn resolve_sdk_global_named_type(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, name) {
        if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
            let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
            if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_id as usize) {
                return Some(scene.registry.class_type_id(&signature, reals));
            }
        }
    }
    if let Some(SdkGlobal::TypeAlias(alias_id)) = crate::sdk::get_sdk_global(&scene.registry, name) {
        if let Some(resolved) = resolve_alias_reference(scene, alias_id, generic_ids.clone()) {
            // The alias's real generic arguments may themselves be unresolved class names.
            return Some(resolve_unclear_type_at_visited(scene, resolved, depth + 1, scope_file, visited).unwrap_or(resolved));
        }
        return Some(alias_id);
    }
    None
}

fn resolve_alias_named_type(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>, depth: u32, scope_file: Option<i32>, visited: &mut HashSet<u32>) -> Option<u32> {
    let scoped_alias = scope_file
        .and_then(|file_id| scene.file_type_alias_index.get(&file_id))
        .and_then(|map| map.get(name))
        .copied()
        .or_else(|| scope_file.and_then(|file_id| imported_alias(scene, file_id, name)))
        .or_else(|| {
            scene.type_alias_index.get(name).map(|id| id.get()).filter(|alias_id| {
                alias_declaring_file(scene, *alias_id)
                    .and_then(|file_id| scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize))
                    .map(|file| !file.is_project_file())
                    .unwrap_or(true)
            })
        });
    let alias_id = scoped_alias.or_else(|| scene.qualified_type_alias_index.get(name).copied())?;
    if let Some(resolved) = resolve_alias_reference(scene, alias_id, generic_ids.clone()) {
        return Some(resolve_unclear_type_at_visited(scene, resolved, depth + 1, scope_file, visited).unwrap_or(resolved));
    }
    Some(alias_id)
}

fn resolve_sdk_global_map_class(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>) -> Option<u32> {
    // TS's SDK-global tier probes every entity registered under the name (same-name
    // interface augmentation across lib files). Resolve only through the global map, not
    // arbitrary project/dependency classes with that name.
    let entries = scene.registry.sdk_global_map.get(name)?;
    let class_ids: Vec<i32> = entries
        .iter()
        .filter_map(|entry| match entry {
            SdkGlobal::Class(class_id) => Some(*class_id),
            _ => None,
        })
        .collect();
    for class_id in class_ids {
        if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize).cloned() {
            let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
            if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_id.max(0) as usize) {
                return Some(scene.registry.class_type_id(&signature, reals));
            }
        }
    }
    None
}

fn resolve_qualified_named_class(scene: &mut Scene, name: &str, generic_ids: &Option<Vec<u32>>, scope_file: Option<i32>) -> Option<u32> {
    // TS resolves the first segment of a qualified name through the file scope and imports
    // before the SDK-global tier; an import with that local name blocks the global fallback
    // even when its target cannot be resolved (`import image from './@ohos.multimedia.image'`
    // from a file whose path does not exist). Without this, the global namespace scan below
    // resolves `image.PixelMap` that TS leaves as an unclear reference.
    let import_shadowed_qualified = name.rsplit_once('.').is_some_and(|(namespace_name, _)| {
        let first = namespace_name.split('.').next().unwrap_or(namespace_name);
        scope_file.is_some_and(|file_id| {
            let Some(file) = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize) else {
                return false;
            };
            let Some(info) = file.get_import_info(first) else {
                return false;
            };
            info.get_from()
                .is_none_or(|from| crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from).is_none())
        })
    });
    if import_shadowed_qualified {
        return None;
    }
    let class = find_qualified_class(scene, name)?;
    let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
    let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
    Some(scene.registry.class_type_id(&signature, reals))
}

fn resolve_enum_or_builtin_type(scene: &mut Scene, name: &str, scope_file: Option<i32>) -> Option<u32> {
    if let Some(enum_value) = resolve_enum_member_type(scene, name, scope_file) {
        return Some(enum_value);
    }
    let builtin = crate::registry::type_ids::build_type_id_from_str(&mut scene.registry, name);
    (!is_unclear(builtin)).then_some(builtin)
}

fn resolve_unresolved_generic_args(scene: &mut Scene, type_id: u32, generic_ids: Option<Vec<u32>>) -> Option<u32> {
    // The reference itself may stay unresolved (`RepeatItem<Wrap1>` in an SDK-less scope),
    // but its generic arguments can still resolve (`Wrap1` -> the same-file class). Reuse the
    // generic arguments resolved above: re-resolving the originals would hit the visited set.
    let unresolved = match scene.registry.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::UnclearReference {
            name,
            real_generic_type_ids: Some(ids),
        }) => Some((name.clone(), ids.clone())),
        _ => None,
    };
    let (original_name, original_ids) = unresolved?;
    let resolved_ids = generic_ids.unwrap_or_default();
    if resolved_ids != original_ids {
        return Some(scene.registry.unclear_reference_type_id(&original_name, Some(resolved_ids)));
    }
    None
}
