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

use super::super::values::method::InferMethod;
use super::super::values::method::is_unknown_type;
use crate::base::ir::FieldRefData;
use crate::base::ir::InvokeExprData;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;
use crate::scene::Scene;

/// Mirrors ModelUtils.getStaticMethodWithName: the default class of the current
/// class's namespace, else the default class of its declaring file.
pub(in crate::inference) fn find_static_method_by_name(scene: &Scene, current_class_id: i32, method_name: &str) -> Option<i32> {
    let class = scene.registry.class_sig_canonicalizer.get_model(current_class_id.max(0) as usize)?;
    // A decorated current-class method (e.g. component `@Styles fancy()`) shadows the
    // file-level function of the same name for unqualified calls inside the class.
    if let Some(method) = class.get_method_with_name(&scene.registry, method_name) {
        if !method.get_decorators().is_empty() {
            if let Some(sig_id) = method.get_method_sig_id() {
                return Some(sig_id as i32);
            }
        }
    }
    if let Some(namespace_id) = class.get_declaring_namespace_sig_id() {
        let namespace = scene.registry.namespace_sig_canonicalizer.get_model(namespace_id as usize);
        let default_class = namespace.and_then(|namespace| namespace.get_default_class(&scene.registry));
        if let Some(id) = default_class
            .and_then(|default_class| default_class.get_method_with_name(&scene.registry, method_name))
            .and_then(|method| method.get_method_sig_id())
        {
            return Some(id as i32);
        }
    }
    let file = scene.registry.file_sig_canonicalizer.get_model(class.get_declaring_file_id().max(0) as usize)?;
    let default_class = file.get_default_class(&scene.registry)?;
    default_class
        .get_method_with_name(&scene.registry, method_name)
        .and_then(|method| method.get_method_sig_id())
        .map(|id| id as i32)
}

/// Same-file default-class method for a call in the method currently being inferred,
/// skipping function-returning methods whose return type is refined by later passes.
pub(in crate::inference) fn find_scoped_invoke_method(scene: &Scene, name: &str) -> Option<i32> {
    let sig_id = find_static_method_by_name(scene, scene.current_inference_class, name)?;
    let signature = scene.registry.method_sig_canonicalizer.get_ref(sig_id as usize)?;
    if matches!(
        scene.registry.type_canonicalizer.get_ref(signature.method_sub_signature.return_type_id),
        Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. })
    ) {
        return None;
    }
    Some(sig_id)
}

pub(in crate::inference) fn field_name_is(scene: &Scene, field: &FieldRefData, expected: &str) -> bool {
    if field.get_field_sig_id() >= 0 {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize) {
            return signature.field_name == expected;
        }
    }
    field
        .temp_sig()
        .and_then(|id| scene.registry.temp_field_sig_canonicalizer.get(id.get() as usize))
        .is_some_and(|signature| signature.field_name == expected)
}

pub(in crate::inference) fn field_name_for_ref(scene: &Scene, field: &FieldRefData) -> String {
    if field.get_field_sig_id() >= 0 {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize) {
            return signature.field_name.clone();
        }
    }
    field
        .temp_sig()
        .and_then(|id| scene.registry.temp_field_sig_canonicalizer.get(id.get() as usize))
        .map(|signature| signature.field_name.clone())
        .unwrap_or_default()
}

pub(in crate::inference) fn invoke_name(scene: &Scene, invoke: &InvokeExprData) -> String {
    if let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(invoke.method_sig_id.max(0) as usize) {
        return signature.method_sub_signature.method_name.to_string();
    }
    invoke
        .temp_method_sig_id
        .and_then(|id| scene.registry.temp_method_sig_canonicalizer.get_ref(id as usize))
        .map(|signature| signature.method_sub_signature.method_name.to_string())
        .unwrap_or_default()
}

pub(in crate::inference) fn find_method_signature(scene: &Scene, class_name: &str, method_name: &str, receiver_class_sig_id: i32) -> Option<(i32, u32)> {
    let pick = |id: u32| -> Option<(i32, u32)> {
        let signature = scene.registry.method_sig_canonicalizer.get_ref(id as usize)?;
        if signature.method_sub_signature.method_name != method_name {
            return None;
        }
        let class_sig_id = signature.declaring_class_sig_id;
        if class_sig_id < 0 {
            return None;
        }
        let class_sig = scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize)?;
        if class_sig.class_name != class_name {
            return None;
        }
        // Same-name classes are only extra candidates for SDK globals. A project receiver may
        // still match its own class here (static methods are not in `method_name_index`), but
        // not another project class that merely shares the simple name.
        let project_class = scene
            .registry
            .file_sig_canonicalizer
            .get_model(class_sig.declaring_file_sig_id.max(0) as usize)
            .is_none_or(|file| file.is_project_file());
        if project_class && class_sig_id != receiver_class_sig_id {
            return None;
        }
        Some((id as i32, signature.method_sub_signature.return_type_id))
    };
    if let Some(ids) = scene.method_ids_by_name(method_name) {
        for id in ids {
            if let Some(found) = pick(id.get()) {
                return Some(found);
            }
        }
        return None;
    }
    if scene.method_name_index.is_empty() {
        for id in 0..scene.registry.method_sig_canonicalizer.size() as u32 {
            if let Some(found) = pick(id) {
                return Some(found);
            }
        }
    }
    None
}

pub(in crate::inference) fn find_method_by_name(scene: &Scene, name: &str) -> Option<ArkMethod> {
    let ids = scene.method_ids_by_name(name)?;
    let mut found = None;
    for id in ids {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id.get() as usize) else {
            continue;
        };
        let declaring_file = scene
            .registry
            .class_sig_canonicalizer
            .get_ref(method.get_declaring_class_id().max(0) as usize)
            .map(|class| class.declaring_file_sig_id)
            .unwrap_or(-1);
        let is_project = declaring_file >= 0 && scene.registry.file_sig_canonicalizer.get_model(declaring_file as usize).map(|file| file.project_file).unwrap_or(false);
        if !is_project {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(method.clone());
    }
    found
}

pub(in crate::inference) fn invoke_return_type(reg: &Registry, invoke: &InvokeExprData) -> u32 {
    if invoke.method_sig_id >= 0 {
        if let Some(signature) = reg.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize) {
            return signature.method_sub_signature.return_type_id;
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(signature) = reg.temp_method_sig_canonicalizer.get_ref(temp_id as usize) {
            return signature.method_sub_signature.return_type_id;
        }
    }
    0
}

pub(in crate::inference) fn element_type(scene: &mut Scene, type_id: u32) -> u32 {
    if let Some(TypeData::Array { base_type_id, .. }) = scene.registry.type_canonicalizer.get(type_id) {
        base_type_id
    } else {
        0
    }
}

pub(in crate::inference) fn set_field_type(scene: &mut Scene, field: &FieldRefData, type_id: u32) {
    if field.get_field_sig_id() >= 0 {
        let current = scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize).map(|signature| signature.type_id);
        if let Some(current) = current {
            if !is_unknown_type(scene, current) {
                return;
            }
        }
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field.get_field_sig_id() as usize) {
            signature.type_id = type_id;
        }
    }
}

pub(in crate::inference) fn set_field_type_by_id(scene: &mut Scene, field_sig_id: i32, type_id: u32) {
    if field_sig_id < 0 {
        return;
    }
    if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
        if is_unclear(signature.type_id) {
            signature.type_id = type_id;
        }
    }
}

pub(in crate::inference) fn set_method_return_type(scene: &mut Scene, method: &InferMethod, type_id: u32) {
    if is_unclear(type_id) {
        return;
    }
    let Some(signature_id) = method.signature_id else {
        return;
    };
    let generic_names: Vec<String> = method
        .generic_type_ids
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter_map(|id| match scene.registry.type_canonicalizer.get(*id) {
            Some(TypeData::Generic { name, .. }) => Some(name.clone()),
            _ => None,
        })
        .collect();
    if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(signature_id as usize) {
        let return_type_id = signature.method_sub_signature.return_type_id;
        let generic_return = match scene.registry.type_canonicalizer.get(return_type_id) {
            Some(TypeData::UnclearReference { name, .. }) => generic_names.iter().any(|candidate| candidate == name.as_str()),
            Some(TypeData::Generic { .. }) => true,
            _ => false,
        };
        // Returning a nested function (`return function nestedInNestedMethod4() {...}`) infers
        // a Closure type (with its `closures: [...]` lexical env); TS prefers that over a
        // declared `() => void` Function annotation. Keep other declared return types.
        let current_is_function = matches!(scene.registry.type_canonicalizer.get_ref(return_type_id), Some(TypeData::Function { .. }));
        let inferred_is_closure = matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Closure { .. }));
        let prefer_closure = current_is_function && inferred_is_closure;
        if (is_unclear(return_type_id) || prefer_closure) && !generic_return {
            signature.method_sub_signature.return_type_id = type_id;
        }
    }
}
