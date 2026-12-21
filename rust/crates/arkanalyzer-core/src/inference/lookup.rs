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

use super::types::resolve::find_imported_class;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::model::ark_class::ArkClass;
use crate::model::ark_signature::MethodSignature;
use crate::registry::Registry;
use crate::registry::SdkGlobal;
use crate::scene::Scene;

/// Resolves a namespace identifier used as a value expression (e.g. `ns.fn()` /
/// `new ns.Cls()`) to the namespace's default class signature id, preferring a namespace
/// declared in the current file and parent namespace.
pub(in crate::inference) fn namespace_default_class_in_inference_scope(scene: &Scene, name: &str) -> Option<i32> {
    let current = scene.registry.class_sig_canonicalizer.get_model(scene.current_inference_class.max(0) as usize)?;
    let file_id = current.declaring_file_id;
    let parent_ns = current.get_declaring_namespace_sig_id();
    let ids: Vec<i32> = if scene.registry.namespace_name_index.is_empty() {
        (0..scene.registry.namespace_sig_canonicalizer.size() as i32).collect()
    } else {
        scene.registry.namespace_name_index.get(name).cloned().unwrap_or_default()
    };
    let mut fallback = None;
    for id in ids {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id.max(0) as usize) else {
            continue;
        };
        if namespace.get_name(&scene.registry) != name || namespace.declaring_file_id != file_id {
            continue;
        }
        if namespace.default_class_sig_id < 0 {
            continue;
        }
        let same_parent = match (namespace.declaring_namespace_sig_id, parent_ns) {
            (Some(a), Some(b)) => a == b,
            (None, None) => true,
            _ => false,
        };
        if same_parent {
            return Some(namespace.default_class_sig_id);
        }
        if fallback.is_none() {
            fallback = Some(namespace.default_class_sig_id);
        }
    }
    fallback
}

/// Looks up a class named `name` in the current inference class's file, preferring the
/// same namespace. Avoids grabbing a same-named class from an unrelated file/namespace
/// when a local merely holds a class name (e.g. `A.b`).
pub(in crate::inference) fn find_class_in_inference_scope(scene: &Scene, name: &str) -> Option<crate::model::ark_class::ArkClass> {
    let current = scene.registry.class_sig_canonicalizer.get_model(scene.current_inference_class.max(0) as usize)?;
    let file_id = current.declaring_file_id;
    let namespace_id = current.get_declaring_namespace_sig_id();
    let candidate_ids: Vec<i32> = if scene.registry.class_sig_name_index.is_empty() {
        (0..scene.registry.class_sig_canonicalizer.size() as i32).collect()
    } else {
        scene.registry.class_sig_name_index.get(name).cloned().unwrap_or_default()
    };
    let mut fallback = None;
    for id in candidate_ids {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(id.max(0) as usize) else {
            continue;
        };
        if class.declaring_file_id != file_id {
            continue;
        }
        if class.get_declaring_namespace_sig_id() == namespace_id {
            return Some(class.clone());
        }
        if fallback.is_none() {
            fallback = Some(class.clone());
        }
    }
    fallback
}

/// A constructor stub may carry a formal-but-unknown-file class signature whose name is a
/// namespace-qualified placeholder (`closureNamespace.ClosureClass`, declaring file 0). When
/// the real constructor was resolved on the actual nested class, replace that stub signature
/// so the printer shows the resolved class.
pub(in crate::inference) fn resolved_constructor_signature(scene: &Scene, value_id: u32, method_sig_id: i32, is_constructor: bool) -> Option<crate::model::ark_signature::MethodSignature> {
    if !is_constructor {
        return None;
    }
    let (stub_class_name, stub_class_id) = match scene.ir_arena.value(value_id.into()) {
        ValueData::InstanceInvokeExpr { invoke, .. } => {
            let stub = invoke.signature.as_ref()?;
            if stub.declaring_class_sig_id <= 0 || !stub.method_sub_signature.method_name.contains("constructor") {
                return None;
            }
            let stub_class = scene.registry.class_sig_canonicalizer.get_ref(stub.declaring_class_sig_id as usize)?;
            if stub_class.declaring_file_sig_id > 0 || !stub_class.class_name.contains('.') {
                return None;
            }
            (stub_class.class_name.clone(), stub.declaring_class_sig_id)
        }
        _ => return None,
    };
    let _ = stub_class_id;
    let resolved = scene.registry.method_sig_canonicalizer.get_ref(method_sig_id.max(0) as usize).cloned()?;
    let last_segment = stub_class_name.rsplit('.').next().unwrap_or("");
    let resolved_class_name = if resolved.declaring_class_sig_id > 0 {
        scene
            .registry
            .class_sig_canonicalizer
            .get_ref(resolved.declaring_class_sig_id as usize)
            .map(|class| class.class_name.clone())
    } else {
        resolved
            .declaring_class_temp_sig_id
            .and_then(|id| scene.registry.temp_class_sig_canonicalizer.get_ref(id as usize))
            .map(|class| class.class_name.clone())
    };
    if resolved_class_name.as_deref() == Some(last_segment) { Some(resolved) } else { None }
}

pub(in crate::inference) fn unclear_reference_name(registry: &Registry, type_id: u32) -> Option<String> {
    match registry.type_canonicalizer.get(type_id)? {
        TypeData::UnclearReference { name, .. } => Some(name),
        _ => None,
    }
}

pub(in crate::inference) fn unwrap_alias_type(registry: &Registry, type_id: u32) -> u32 {
    let mut current = type_id;
    for _ in 0..8 {
        match registry.type_canonicalizer.get_ref(current) {
            Some(TypeData::AliasType { original_type_id, .. }) => current = *original_type_id,
            _ => break,
        }
    }
    current
}

/// TS's `inferRefinedValueType`: a receiver local assigned from a field takes the field
/// initializer's class when that is a subtype of the local's declared class
/// (`this.animal` declared Animal, initialized `new Cat()` -> member lookup on Cat).
pub(in crate::inference) fn refine_class_receiver_type(scene: &Scene, base: ValueId, base_type: u32) -> u32 {
    let Some(TypeData::Class { class_sig_id: parent_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(base_type) else {
        return base_type;
    };
    let parent_sig_id = *parent_sig_id;
    if parent_sig_id <= 0 {
        return base_type;
    }
    let ValueData::Local(local) = scene.ir_arena.value(base) else {
        return base_type;
    };
    let Some(declaring_stmt) = local.get_declaring_stmt() else {
        return base_type;
    };
    let StmtKind::Assign { right, .. } = scene.ir_arena.stmt(declaring_stmt).kind else {
        return base_type;
    };
    let ValueData::InstanceFieldRef { field, .. } = scene.ir_arena.value(right) else {
        return base_type;
    };
    if field.get_field_sig_id() < 0 {
        return base_type;
    }
    let Some(field_model) = scene.registry.field_sig_canonicalizer.get_model(field.get_field_sig_id() as usize) else {
        return base_type;
    };
    let Some(&last) = field_model.get_initializer().last() else {
        return base_type;
    };
    let StmtKind::Assign { right: init_right, .. } = scene.ir_arena.stmt(last.into()).kind else {
        return base_type;
    };
    let init_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, init_right);
    let Some(TypeData::Class { class_sig_id: init_sig_id, .. }) = scene.registry.type_canonicalizer.get_ref(init_type) else {
        return base_type;
    };
    let init_sig_id = *init_sig_id;
    if init_sig_id <= 0 || init_sig_id == parent_sig_id {
        return base_type;
    }
    let mut current = Some(init_sig_id);
    for _ in 0..32 {
        let Some(class_sig_id) = current else {
            break;
        };
        if class_sig_id == parent_sig_id {
            return init_type;
        }
        current = scene
            .registry
            .class_sig_canonicalizer
            .get_model(class_sig_id.max(0) as usize)
            .and_then(|class| crate::frontend::arkts::builder::ark_method_builder::resolve_super_class_ref(&scene.registry, class))
            .map(|class| class.get_class_sig_id());
    }
    base_type
}

pub(in crate::inference) fn type_class_name(registry: &Registry, type_id: u32) -> Option<String> {
    match registry.type_canonicalizer.get(type_id)? {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => {
            if class_sig_id > 0 {
                registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone())
            } else {
                temp_sig_id
                    .and_then(|id| registry.temp_class_sig_canonicalizer.get(id as usize))
                    .map(|signature| signature.class_name.clone())
            }
        }
        TypeData::UnclearReference { name, .. } => Some(name.clone()),
        other => builtin_class_name(&other).map(str::to_string),
    }
}

pub(in crate::inference) fn find_member_across_named_classes(scene: &Scene, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    let registry = &scene.registry;
    let ids = if scene.class_name_index.is_empty() {
        None
    } else {
        Some(scene.class_ids_by_name(class_name).unwrap_or(&[]))
    };
    if let Some(ids) = ids {
        for id in ids {
            let Some(class) = registry.class_sig_canonicalizer.get_model(id.get() as usize) else {
                continue;
            };
            let method = class.get_method_with_name(registry, method_name).or_else(|| class.get_static_method_with_name(registry, method_name));
            if let Some(signature) = method.and_then(|method| method.get_signature(registry).cloned()) {
                return Some(signature);
            }
        }
        return None;
    }
    for id in 0..registry.class_sig_canonicalizer.size() {
        let Some(class) = registry.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if class.get_signature(registry).class_name != class_name {
            continue;
        }
        let method = class.get_method_with_name(registry, method_name).or_else(|| class.get_static_method_with_name(registry, method_name));
        if let Some(signature) = method.and_then(|method| method.get_signature(registry).cloned()) {
            return Some(signature);
        }
    }
    None
}

/// TS's instance-member fallback probes only SDK global classes with the receiver's simple name
/// (`SdkUtils.getSdkGlobalMemberClasses`); project classes sharing that name are not candidates.
pub(in crate::inference) fn find_member_across_sdk_named_classes(scene: &Scene, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    let registry = &scene.registry;
    let entries = registry.sdk_global_map.get(class_name)?;
    for entry in entries {
        let SdkGlobal::Class(class_id) = entry else {
            continue;
        };
        let Some(class) = registry.class_sig_canonicalizer.get_model((*class_id).max(0) as usize) else {
            continue;
        };
        let method = class.get_method_with_name(registry, method_name).or_else(|| class.get_static_method_with_name(registry, method_name));
        if let Some(signature) = method.and_then(|method| method.get_signature(registry).cloned()) {
            return Some(signature);
        }
    }
    None
}

pub(in crate::inference) fn resolve_class(scene: &mut Scene, type_id: u32) -> Option<(ArkClass, u32)> {
    let type_data = scene.registry.type_canonicalizer.get(type_id)?;
    let (class_sig_id, temp_sig_id, real_generic_type_ids) = match type_data {
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => (class_sig_id, temp_sig_id, real_generic_type_ids),
        TypeData::Union { type_ids, .. } | TypeData::Intersection { type_ids } => {
            for type_id in type_ids {
                if let Some(resolved) = resolve_class(scene, type_id) {
                    return Some(resolved);
                }
            }
            return None;
        }
        TypeData::Generic { constraint_id: Some(constraint), .. } => return resolve_class(scene, constraint),
        TypeData::Generic { .. } => return None,
        other => {
            let name = builtin_class_name(&other)?;
            if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, name) {
                if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                    let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
                    let formal_id = scene.registry.class_type_id(&signature, None);
                    return Some((class, formal_id));
                }
            }
            let class = find_class_by_name(scene, name)?;
            let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
            let formal_id = scene.registry.class_type_id(&signature, None);
            return Some((class, formal_id));
        }
    };
    let signature = if class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)?
    } else {
        scene.registry.temp_class_sig_canonicalizer.get(temp_sig_id? as usize)?
    };
    let class = if class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get_model(class_sig_id as usize)?.clone()
    } else {
        find_temp_class_in_scope(scene, &signature).or_else(|| find_qualified_class(scene, &signature.class_name))?
    };
    let formal_signature = if class_sig_id > 0 { signature } else { class.get_signature(&scene.registry).clone() };
    let formal_id = scene.registry.class_type_id(&formal_signature, real_generic_type_ids);
    Some((class, formal_id))
}

pub(in crate::inference) fn builtin_class_name(type_data: &TypeData) -> Option<&'static str> {
    match type_data {
        TypeData::Number => Some("Number"),
        TypeData::String => Some("String"),
        TypeData::Boolean => Some("Boolean"),
        TypeData::BigInt => Some("BigInt"),
        TypeData::Array { .. } => Some("Array"),
        TypeData::Any | TypeData::Unknown => None,
        TypeData::Literal { literal } => match literal {
            crate::base::r#type::LiteralValue::Str(_) => Some("String"),
            crate::base::r#type::LiteralValue::Number(_) => Some("Number"),
            crate::base::r#type::LiteralValue::Bool(_) => Some("Boolean"),
        },
        _ => None,
    }
}

pub(in crate::inference) fn find_qualified_class(scene: &Scene, name: &str) -> Option<ArkClass> {
    let (namespace_name, class_name) = name.rsplit_once('.')?;
    let last_namespace = namespace_name.rsplit('.').next().unwrap_or("");
    let candidate_ids: Vec<i32> = if !scene.registry.namespace_name_index.is_empty() {
        scene.registry.namespace_name_index.get(last_namespace).cloned().unwrap_or_default()
    } else {
        (0..scene.registry.namespace_sig_canonicalizer.size() as i32).collect()
    };
    for id in candidate_ids {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id as usize) else {
            continue;
        };
        if !scene.registry.namespace_name_index.is_empty() && namespace.get_name(&scene.registry) != last_namespace {
            continue;
        }
        for class in namespace.get_classes(&scene.registry) {
            if class.get_name(&scene.registry) == class_name {
                return Some(class);
            }
        }
    }
    None
}

pub(in crate::inference) fn find_class_by_name(scene: &Scene, name: &str) -> Option<ArkClass> {
    if let Some(ids) = scene.class_ids_by_name(name) {
        return ids.iter().find_map(|id| scene.registry.class_sig_canonicalizer.get_model(id.get() as usize).cloned());
    }
    if !scene.class_name_index.is_empty() {
        return None;
    }
    let size = scene.registry.class_sig_canonicalizer.size();
    (0..size).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        if class.get_signature(&scene.registry).class_name == name { Some(class.clone()) } else { None }
    })
}

pub(in crate::inference) fn find_temp_class_in_scope(scene: &Scene, signature: &crate::model::ark_signature::ClassSignature) -> Option<ArkClass> {
    if signature.declaring_file_sig_id > 0 || signature.class_name.contains('.') {
        return find_class_by_signature(scene, signature);
    }
    let file_id = scene
        .registry
        .class_sig_canonicalizer
        .get_model(scene.current_inference_class.max(0) as usize)
        .map(|class| class.declaring_file_id);
    if let Some(file_id) = file_id {
        if let Some(class) = find_class_in_inference_scope(scene, &signature.class_name) {
            return Some(class);
        }
        if let Some(class) = find_imported_class(scene, file_id, &signature.class_name) {
            return Some(class);
        }
    }
    if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, &signature.class_name) {
        if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
            return Some(class);
        }
    }
    None
}

fn find_class_by_signature(scene: &Scene, signature: &crate::model::ark_signature::ClassSignature) -> Option<ArkClass> {
    if scene.class_name_index.is_empty() {
        return find_class_by_signature_scan(scene, signature);
    }
    let prefix = format!("{}{}", signature.class_name, crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER);
    if !scene.anonymous_class_prefix_index.is_empty() {
        if let Some(id) = scene.anonymous_class_prefix_index.get(&prefix) {
            return scene.registry.class_sig_canonicalizer.get_model(id.get() as usize).cloned();
        }
    } else {
        for id in &scene.anonymous_class_names {
            let Some(class) = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize) else {
                continue;
            };
            if class.get_signature(&scene.registry).class_name.starts_with(&prefix) {
                return Some(class.clone());
            }
        }
    }
    let ids = scene.class_ids_by_name(&signature.class_name)?;
    ids.iter().find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize)?;
        if signature.declaring_file_sig_id > 0 && class.get_declaring_file_id() != signature.declaring_file_sig_id {
            return None;
        }
        if !signature.class_name.contains('.')
            && scene
                .registry
                .file_sig_canonicalizer
                .get_model(class.get_declaring_file_id().max(0) as usize)
                .map(|file| !file.is_project_file() && !file.get_top_class_sig_ids().contains(&id.get()))
                .unwrap_or(false)
        {
            // A class nested in an SDK namespace is not a bare global in TS (visionBase.Point).
            return None;
        }
        Some(class.clone())
    })
}

fn find_class_by_signature_scan(scene: &Scene, signature: &crate::model::ark_signature::ClassSignature) -> Option<ArkClass> {
    let size = scene.registry.class_sig_canonicalizer.size();
    let prefix = format!("{}{}", signature.class_name, crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER);
    let nested = (0..size).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        if class.get_name(&scene.registry).starts_with(&prefix) { Some(class.clone()) } else { None }
    });
    if nested.is_some() {
        return nested;
    }
    (0..size).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        if class.get_name(&scene.registry) != signature.class_name {
            return None;
        }
        if signature.declaring_file_sig_id > 0 && class.get_declaring_file_id() != signature.declaring_file_sig_id {
            return None;
        }
        if !signature.class_name.contains('.')
            && scene
                .registry
                .file_sig_canonicalizer
                .get_model(class.get_declaring_file_id().max(0) as usize)
                .map(|file| !file.is_project_file() && !file.get_top_class_sig_ids().contains(&(id as u32)))
                .unwrap_or(false)
        {
            return None;
        }
        Some(class.clone())
    })
}
