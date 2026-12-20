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

use super::context::TypeBuildContext;
use super::generics::lookup_generic_type_by_name;
use super::generics::pad_class_type_arguments;
use super::ts_node2_type;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::builder_utils::handle_qualified_name;
use crate::registry::Registry;
use crate::registry::type_ids::BUILTIN_OBJECT;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::is_qualified_name_kind;

pub(super) fn build_type_from_type_reference(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let n = arena.get(node);
    let real_generic_type_ids: Option<Vec<u32>> = if n.field("typeArguments").is_some() {
        Some(n.nodes_field("typeArguments").iter().map(|&a| ts_node2_type(reg, arena, a, text, ctx, None)).collect())
    } else {
        None
    };
    let type_name = n.node_field("typeName").unwrap();
    let tn = arena.get(type_name);
    if is_qualified_name_kind(tn.kind) {
        let name = handle_qualified_name(arena, type_name);
        reg.unclear_reference_type_id(&name, real_generic_type_ids)
    } else {
        let name = tn.str_field("escapedText").unwrap_or("").to_string();
        build_unqualified_type_reference(reg, &name, real_generic_type_ids, ctx)
    }
}

fn build_unqualified_type_reference(reg: &mut Registry, name: &str, real_generic_type_ids: Option<Vec<u32>>, ctx: &TypeBuildContext) -> u32 {
    if name == BUILTIN_OBJECT {
        if ctx.builtin_object_stub {
            return reg.builtin_class_type_id(BUILTIN_OBJECT);
        }
        if let Some(crate::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, BUILTIN_OBJECT) {
            if let Some(class) = reg.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                let signature = class.get_signature(reg).clone();
                return reg.class_type_id(&signature, real_generic_type_ids);
            }
        }
        return reg.builtin_class_type_id(BUILTIN_OBJECT);
    }
    if let Some(gid) = lookup_generic_type_by_name(reg, ctx, name) {
        return gid;
    }
    // TS keeps an `Array<T>` type reference unresolved at build; inference turns it into the
    // array type after evolving its generic arguments with a fresh visited set. Keeping the
    // reference unresolved here also prevents a local class named Array from shadowing it.
    if name == crate::registry::type_ids::BUILTIN_ARRAY && real_generic_type_ids.as_ref().is_some_and(|reals| !reals.is_empty()) {
        return reg.unclear_reference_type_id(crate::registry::type_ids::BUILTIN_ARRAY, real_generic_type_ids);
    }
    if let Some(type_id) = resolve_alias_type_reference(reg, ctx, name, real_generic_type_ids.clone()) {
        return type_id;
    }
    if let Some(type_id) = resolve_imported_class_type(reg, ctx, name, real_generic_type_ids.clone()) {
        return type_id;
    }
    if let Some(type_id) = resolve_file_class_type(reg, ctx, name, real_generic_type_ids.clone()) {
        return type_id;
    }
    if let Some(type_id) = resolve_namespace_class_type(reg, ctx, name, real_generic_type_ids.clone()) {
        return type_id;
    }
    if let Some(type_id) = resolve_sdk_global_type_reference(reg, ctx, name, real_generic_type_ids.clone()) {
        return type_id;
    }
    if let Some(type_id) = resolve_default_class_context_type(reg, ctx, name, real_generic_type_ids.clone()) {
        return type_id;
    }
    reg.unclear_reference_type_id(name, real_generic_type_ids)
}

fn resolve_alias_type_reference(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    let map = ctx.alias_map?;
    let &def_id = map.get(name)?;
    let reals = real_generic_type_ids.unwrap_or_default();
    if reals.is_empty() {
        return Some(def_id);
    }
    if let Some(TypeData::AliasType {
        method_sig_id,
        alias_name,
        original_type_id,
        generic_type_ids,
        ..
    }) = reg.type_canonicalizer.get(def_id)
    {
        let mut reals = reals;
        let generic_ids: Vec<u32> = generic_type_ids.clone().unwrap_or_default();
        for &generic_id in generic_ids.get(reals.len()..).unwrap_or_default() {
            let default_type_id = match reg.type_canonicalizer.get(generic_id) {
                Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or(generic_id),
                _ => generic_id,
            };
            reals.push(default_type_id);
        }
        let mut visited = Vec::new();
        let substituted = crate::base::r#type::replace_type_with_real(reg, original_type_id, Some(&reals), &mut visited);
        return Some(reg.alias_type_id(method_sig_id, &alias_name, substituted, Some(generic_ids), Some(reals)));
    }
    Some(def_id)
}

fn resolve_sdk_global_type_reference(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    let crate::registry::SdkGlobal::Class(class_id) = crate::sdk::get_sdk_global(reg, name)? else {
        return None;
    };
    let class = reg.class_sig_canonicalizer.get_model(class_id as usize).cloned()?;
    if name == crate::registry::type_ids::BUILTIN_ARRAY {
        if let Some(&element_type_id) = real_generic_type_ids.as_ref().and_then(|reals| reals.first()) {
            return Some(reg.array_type_id(element_type_id, 1, None));
        }
    }
    if let Some(type_id) = deferred_interface_reference(reg, ctx, name, real_generic_type_ids.clone(), class_id) {
        return Some(type_id);
    }
    let signature = class.get_signature(reg).clone();
    let reals = pad_class_type_arguments(reg, &signature, real_generic_type_ids);
    Some(reg.class_type_id(&signature, reals))
}

fn resolve_default_class_context_type(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    let default_class_context = ctx.declaring_class_sig_id >= 0
        && reg
            .class_sig_canonicalizer
            .get_model(ctx.declaring_class_sig_id as usize)
            .map(|class| class.get_name(reg) == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME)
            .unwrap_or(false);
    if ctx.declaring_file_id < 0 || !default_class_context {
        return None;
    }
    let candidates: Vec<i32> = if reg.class_sig_name_index.is_empty() {
        (0..reg.class_sig_canonicalizer.size() as i32).collect()
    } else {
        reg.class_sig_name_index.get(name).cloned().unwrap_or_default()
    };
    let mut fallback: Option<i32> = None;
    for class_id in candidates {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id as usize) else {
            continue;
        };
        if class.declaring_file_id != ctx.declaring_file_id || class.get_name(reg) != name {
            continue;
        }
        if class.get_declaring_namespace_sig_id() == ctx.declaring_namespace_sig_id {
            if ctx.defer_interface_refs && class.get_category() == crate::model::ark_class::class_category::INTERFACE {
                return Some(reg.unclear_reference_type_id(name, real_generic_type_ids.clone()));
            }
            let signature = class.get_signature(reg).clone();
            return Some(reg.class_type_id(&signature, real_generic_type_ids.clone()));
        }
        fallback.get_or_insert(class_id);
    }
    let class_id = fallback?;
    let class = reg.class_sig_canonicalizer.get_model(class_id as usize)?;
    if ctx.defer_interface_refs && class.get_category() == crate::model::ark_class::class_category::INTERFACE {
        return Some(reg.unclear_reference_type_id(name, real_generic_type_ids.clone()));
    }
    let signature = class.get_signature(reg).clone();
    Some(reg.class_type_id(&signature, real_generic_type_ids.clone()))
}

/// TS resolves a file-local symbol (enclosing namespace chain, then file classes)
/// before imports and SDK globals.
fn resolve_file_class_type(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    // Project source files resolve their own declarations first; built-in/SDK lib files keep
    // the SDK-global tier (their same-name declarations are probed per entity in TS).
    if ctx.declaring_file_id <= 0 || !reg.building_project_file {
        return None;
    }
    let candidates: Vec<i32> = if reg.class_sig_name_index.is_empty() {
        (0..reg.class_sig_canonicalizer.size() as i32).collect()
    } else {
        reg.class_sig_name_index.get(name).cloned().unwrap_or_default()
    };
    // Enclosing namespace chain, innermost first, then the file level (None).
    let mut scope_chain: Vec<Option<i32>> = Vec::new();
    let mut current = ctx.declaring_namespace_sig_id;
    while let Some(namespace_id) = current {
        if scope_chain.contains(&Some(namespace_id)) {
            break;
        }
        scope_chain.push(Some(namespace_id));
        current = reg
            .namespace_sig_canonicalizer
            .get_ref(namespace_id as usize)
            .and_then(|namespace| namespace.declaring_namespace_sig_id);
    }
    scope_chain.push(None);
    for scope in scope_chain {
        for &id in &candidates {
            let Some(signature) = reg.class_sig_canonicalizer.get_ref(id as usize) else {
                continue;
            };
            if signature.class_name != name || signature.declaring_file_sig_id != ctx.declaring_file_id || signature.declaring_namespace_sig_id != scope {
                continue;
            }
            let signature = signature.clone();
            let is_interface = reg
                .class_sig_canonicalizer
                .get_model(id as usize)
                .map(|class| class.get_category() == crate::model::ark_class::class_category::INTERFACE)
                .unwrap_or(false);
            if ctx.defer_interface_refs && is_interface {
                return Some(reg.unclear_reference_type_id(name, real_generic_type_ids));
            }
            let reals = pad_class_type_arguments(reg, &signature, real_generic_type_ids);
            return Some(reg.class_type_id(&signature, reals));
        }
    }
    None
}

fn resolve_class_through_exports(reg: &Registry, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut std::collections::HashSet<i32>) -> Option<crate::model::ark_class::ArkClass> {
    if !visited.insert(file.get_file_sig_id()) {
        return None;
    }
    if let Some(class) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(reg, file, name) {
        return Some(class);
    }
    if let Some(info) = file.get_export_info(name) {
        if let Some(crate::model::ark_export::ExportRef::Class(class_id)) = info.ark_export.as_ref()
            && let Some(class) = reg.class_sig_canonicalizer.get_model(*class_id as usize)
        {
            return Some(class.clone());
        }
        if let Some(from) = info.get_from()
            && let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, file, from)
            && let Some(class) = resolve_class_through_exports(reg, &target, &info.get_origin_name(), visited)
        {
            return Some(class);
        }
    }
    if let Some(info) = file.get_import_info(name)
        && let Some(from) = info.get_from()
        && let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, file, from)
    {
        let found = if info.is_default() {
            crate::frontend::arkts::builder::ark_method_builder::find_default_export_class(reg, &target)
        } else {
            resolve_class_through_exports(reg, &target, &info.get_origin_name(), visited)
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn resolve_imported_class_type(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    if ctx.declaring_file_id <= 0 {
        return None;
    }
    let (from, is_default, origin) = {
        let file = reg.file_sig_canonicalizer.get_model(ctx.declaring_file_id as usize)?;
        let info = file.get_import_info(name)?;
        (info.get_from()?.to_string(), info.is_default(), info.get_origin_name().to_string())
    };
    let file = reg.file_sig_canonicalizer.get_model(ctx.declaring_file_id as usize)?;
    let target_file = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, file, &from)?;
    let target = if is_default {
        crate::frontend::arkts::builder::ark_method_builder::find_default_export_class(reg, &target_file)
    } else {
        let mut visited = std::collections::HashSet::new();
        resolve_class_through_exports(reg, &target_file, &origin, &mut visited)
    };
    let class = target?;
    let signature = reg.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
    let reals = pad_class_type_arguments(reg, &signature, real_generic_type_ids);
    Some(reg.class_type_id(&signature, reals))
}

fn deferred_interface_reference(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>, class_id: i32) -> Option<u32> {
    if !ctx.defer_interface_refs {
        return None;
    }
    let is_interface = reg
        .class_sig_canonicalizer
        .get_model(class_id.max(0) as usize)
        .map(|class| class.get_category() == crate::model::ark_class::class_category::INTERFACE)
        .unwrap_or(false);
    if !is_interface {
        return None;
    }
    Some(reg.unclear_reference_type_id(name, real_generic_type_ids))
}

fn resolve_namespace_class_type(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    let namespace_id = ctx.declaring_namespace_sig_id?;
    if namespace_id < 0 {
        return None;
    }
    let candidates = reg
        .class_ns_name_index
        .get(&(crate::base::ids::NamespaceId::new(namespace_id as u32).expect("namespace id is valid"), name.to_string()))
        .cloned()
        .unwrap_or_default();
    for id in candidates {
        let Some(signature) = reg.class_sig_canonicalizer.get(id.get() as usize) else {
            continue;
        };
        let signature = signature.clone();
        let reals = pad_class_type_arguments(reg, &signature, real_generic_type_ids);
        return Some(reg.class_type_id(&signature, reals));
    }
    None
}
