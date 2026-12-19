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

use crate::base::ir::FieldRefData;
use crate::base::ir::InvokeExprData;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::graph::viewtree::COMPONENT_BUILDER;
use crate::graph::viewtree::COMPONENT_CUSTOMVIEW;
use crate::graph::viewtree::COMPONENT_IF;
use crate::graph::viewtree::COMPONENT_IF_BRANCH;
use crate::graph::viewtree::COMPONENT_REPEAT;
use crate::graph::viewtree::is_container_component;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::MethodSignature;
use crate::registry::Registry;
use crate::scene::Scene;

pub(super) const CREATE_FUNCTION: &str = "create";

pub(super) const BRANCH_FUNCTION: &str = "branch";

pub(super) const POP_FUNCTION: &str = "pop";

pub(super) const BUILD_FUNCTION: &str = "build";

pub(super) const FOR_EACH: &str = "ForEach";

pub(super) const LAZY_FOR_EACH: &str = "LazyForEach";

const STATE_DECORATORS: [&str; 15] = [
    "State",
    "Prop",
    "Link",
    "StorageProp",
    "StorageLink",
    "Provide",
    "Consume",
    "ObjectLink",
    "LocalStorageLink",
    "LocalStorageProp",
    "Local",
    "Param",
    "Event",
    "Provider",
    "Consumer",
];

pub(super) const BEHAVIOR_KEYS: [&str; 7] = ["tabBar", "navDestination", "bindContextMenu", "bindMenu", "bindContentCover", "bindSheet", "bindPopup"];

const SPECIAL_CONTAINERS: [&str; 4] = [COMPONENT_IF, COMPONENT_IF_BRANCH, COMPONENT_CUSTOMVIEW, COMPONENT_REPEAT];

pub(super) fn is_container(name: &str) -> bool {
    is_container_component(name) || SPECIAL_CONTAINERS.contains(&name) || name == COMPONENT_BUILDER
}

pub(super) fn has_state_decorator(field: &ArkField) -> bool {
    field.get_decorators().iter().any(|decorator| STATE_DECORATORS.contains(&decorator.kind.as_str()))
}

pub(super) fn has_decorator(field: &ArkField, kind: &str) -> bool {
    field.get_decorators().iter().any(|decorator| decorator.kind == kind)
}

pub(super) fn has_method_decorator(method: &ArkMethod, kind: &str) -> bool {
    method.get_decorators().iter().any(|decorator| decorator.kind == kind || decorator.content == kind)
}

pub(super) fn method_name_of(invoke: &InvokeExprData) -> Option<String> {
    invoke
        .method_name
        .as_deref()
        .map(str::to_string)
        .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()))
}

pub(super) fn class_name_of(scene: &Scene, invoke: &InvokeExprData) -> Option<String> {
    let signature = invoke.signature.as_ref()?;
    let formal = if signature.declaring_class_sig_id > 0 {
        scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id as usize)
            .map(|class| class.class_name.clone())
    } else {
        None
    };
    let name = formal.filter(|name| !name.starts_with('%')).or_else(|| {
        signature
            .declaring_class_temp_sig_id
            .and_then(|temp_id| scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|sig| sig.class_name.clone()))
    })?;
    if name.is_empty() || name.starts_with('%') {
        return None;
    }
    Some(name)
}

pub(super) fn field_name_of(scene: &Scene, field: &FieldRefData) -> Option<String> {
    if field.get_field_sig_id() >= 0 {
        scene
            .registry
            .field_sig_canonicalizer
            .get(field.get_field_sig_id() as usize)
            .map(|signature| signature.field_name.clone())
    } else {
        field
            .temp_sig()
            .and_then(|temp_id| scene.registry.temp_field_sig_canonicalizer.get(temp_id.get() as usize).map(|signature| signature.field_name.clone()))
    }
}

pub(super) fn signature_text_of_class(scene: &Scene, class: &ArkClass) -> String {
    let file = scene.get_file(class.get_declaring_file_id());
    let project_name = file.as_ref().map(|file| file.get_project_name(&scene.registry)).unwrap_or_default();
    let file_name = file.as_ref().map(|file| file.get_name(&scene.registry)).unwrap_or_default();
    format!("@{project_name}/{file_name}: {}", class.get_name(&scene.registry))
}

pub(super) fn signature_text_of_method(scene: &Scene, method: &ArkMethod) -> String {
    let declaring = method
        .get_declaring_class_id()
        .ge(&0)
        .then(|| scene.get_class(method.get_declaring_class_id()))
        .flatten()
        .map(|class| signature_text_of_class(scene, &class))
        .unwrap_or_default();
    format!("{declaring}.{}()", method.get_name(&scene.registry))
}

fn find_class_by_signature(scene: &Scene, class_sig_id: i32, temp_sig_id: Option<u32>) -> Option<ArkClass> {
    if class_sig_id >= 0 {
        if let Some(class) = scene.get_class(class_sig_id) {
            return Some(class);
        }
        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize) {
            if let Some(class) = find_class_by_signature_name(scene, &signature) {
                return Some(class);
            }
        }
    }
    let signature: ClassSignature = {
        let id = temp_sig_id?;
        scene.registry.temp_class_sig_canonicalizer.get(id as usize)?.clone()
    };
    find_class_by_signature_name(scene, &signature)
}

fn find_class_by_signature_name(scene: &Scene, signature: &ClassSignature) -> Option<ArkClass> {
    if let Some(namespace_id) = signature.declaring_namespace_sig_id {
        if let Some(namespace) = scene.get_namespace(namespace_id) {
            if let Some(class) = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == signature.class_name) {
                return Some(class);
            }
        }
    }
    find_class_by_name_in_file(scene, signature.declaring_file_sig_id, &signature.class_name)
}

fn find_class_by_name_in_file(scene: &Scene, file_sig_id: i32, name: &str) -> Option<ArkClass> {
    let file = scene.get_file(file_sig_id)?;
    let direct = file.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name);
    if direct.is_some() {
        return direct;
    }
    for namespace in file.get_namespaces(&scene.registry) {
        if let Some(class) = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name) {
            return Some(class);
        }
    }
    None
}

pub(super) fn class_of_type(scene: &Scene, type_id: u32) -> Option<ArkClass> {
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => find_class_by_signature(scene, class_sig_id, temp_sig_id),
        TypeData::AliasType { original_type_id, .. } => class_of_type(scene, original_type_id),
        _ => None,
    }
}

pub(super) fn find_method_of_invoke(scene: &Scene, invoke: &InvokeExprData) -> Option<ArkMethod> {
    if invoke.method_sig_id > 0 {
        if let Some(method) = scene.get_method(invoke.method_sig_id as u32) {
            return Some(method);
        }
    }
    let signature = invoke.signature.as_ref()?;
    find_method_by_signature(scene, signature)
}

pub(super) fn find_method_of_type(scene: &Scene, type_id: u32) -> Option<ArkMethod> {
    let (method_sig_id, temp_sig_id) = match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Function { method_sig_id, temp_sig_id, .. } | TypeData::Closure { method_sig_id, temp_sig_id, .. } => (method_sig_id, temp_sig_id),
        TypeData::AliasType { original_type_id, .. } => return find_method_of_type(scene, original_type_id),
        _ => return None,
    };
    if method_sig_id > 0 {
        if let Some(method) = scene.get_method(method_sig_id as u32) {
            return Some(method);
        }
    }
    let signature = temp_sig_id.and_then(|id| scene.registry.temp_method_sig_canonicalizer.get(id as usize))?;
    find_method_by_signature(scene, &signature)
}

fn signature_namespace(scene: &Scene, signature: &MethodSignature) -> Option<i32> {
    if signature.declaring_class_sig_id >= 0 {
        if let Some(class_signature) = scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id as usize) {
            if let Some(namespace) = class_signature.declaring_namespace_sig_id {
                return Some(namespace);
            }
        }
    }
    signature
        .declaring_class_temp_sig_id
        .and_then(|id| scene.registry.temp_class_sig_canonicalizer.get(id as usize))
        .and_then(|class_signature| class_signature.declaring_namespace_sig_id)
}

pub(super) fn method_namespace(scene: &Scene, method: &ArkMethod) -> Option<i32> {
    scene.get_class(method.get_declaring_class_id()).and_then(|class| class.get_declaring_namespace_sig_id())
}

pub(super) fn find_method_by_signature(scene: &Scene, signature: &MethodSignature) -> Option<ArkMethod> {
    let name = signature.method_sub_signature.method_name.to_string();
    let class = find_class_by_signature(scene, signature.declaring_class_sig_id, signature.declaring_class_temp_sig_id);
    if let Some(class) = &class {
        if let Some(method) = class.get_method_with_name(&scene.registry, &name) {
            return Some(method);
        }
    }
    let preferred_namespace = signature_namespace(scene, signature);
    if let Some(namespace) = preferred_namespace {
        if let Some(method) = scene
            .get_methods()
            .into_iter()
            .filter(|method| method.get_name(&scene.registry) == name)
            .rfind(|method| method_namespace(scene, method) == Some(namespace))
        {
            return Some(method);
        }
    }
    let mut fallback: Option<ArkMethod> = None;
    for method in scene.get_methods() {
        if method.get_name(&scene.registry) != name {
            continue;
        }
        if let (Some(target), Some(candidate)) = (&class, scene.get_class(method.get_declaring_class_id())) {
            if candidate.get_declaring_file_id() != target.get_declaring_file_id() {
                continue;
            }
        }
        fallback = Some(method);
    }
    fallback
}

fn find_method_in_namespace(scene: &Scene, namespace_id: i32, name: &str) -> Option<ArkMethod> {
    let namespace = scene.get_namespace(namespace_id)?;
    for candidate in namespace.get_classes(&scene.registry) {
        if let Some(method) = candidate.get_method_with_name(&scene.registry, name) {
            return Some(method);
        }
    }
    None
}

pub(super) fn find_method_by_name(scene: &Scene, class: &ArkClass, name: &str) -> Option<ArkMethod> {
    if let Some(method) = class.get_method_with_name(&scene.registry, name) {
        return Some(method);
    }
    if let Some(namespace_id) = class.get_declaring_namespace_sig_id() {
        if let Some(method) = find_method_in_namespace(scene, namespace_id, name) {
            return Some(method);
        }
    }
    let file_id = class.get_declaring_file_id();
    let mut fallback: Option<ArkMethod> = None;
    for method in scene.get_methods() {
        if method.get_name(&scene.registry) != name {
            continue;
        }
        let declaring = match scene.get_class(method.get_declaring_class_id()) {
            Some(declaring) => declaring,
            None => continue,
        };
        if declaring.get_declaring_file_id() != file_id {
            continue;
        }
        fallback = Some(method);
    }
    fallback.or_else(|| scene.get_methods().into_iter().rfind(|method| method.get_name(&scene.registry) == name))
}

pub(super) fn value_type_id(scene: &Scene, value: ValueId) -> Option<u32> {
    match scene.ir_arena.value(value) {
        ValueData::Local(local) => Some(local.type_id),
        ValueData::ParameterRef { param_type_id, .. } => Some(*param_type_id),
        ValueData::NewExpr { class_type_id } => Some(*class_type_id),
        ValueData::GlobalRef { reference: Some(reference), .. } => value_type_id(scene, *reference),
        _ => None,
    }
}

pub(super) fn value_name(scene: &Scene, value: ValueId) -> String {
    let name_id = match scene.ir_arena.value(value) {
        ValueData::Local(local) => Some(local.name_id),
        ValueData::GlobalRef { name_id, .. } => Some(*name_id),
        _ => None,
    };
    name_id.map(|id| scene.ir_arena.strings.get(id).to_string()).unwrap_or_default()
}

pub(super) fn method_key(reg: &Registry, method: &ArkMethod) -> String {
    format!("{}#{}#{}", method.get_declaring_class_id(), method.get_name(reg), method.get_method_sig_id().unwrap_or(0))
}
