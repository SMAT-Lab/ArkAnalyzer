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

use crate::inference::scratch::scratch_instance_invokes;
pub(super) mod lookup;
pub(super) mod overload;

use super::add_ibranch_nanos;
use super::add_invoke_nanos;
use super::detail_timer;
use super::lookup::builtin_class_name;
use super::lookup::find_class_by_name;
use super::lookup::find_member_across_named_classes;
use super::lookup::find_member_across_sdk_named_classes;
use super::lookup::find_temp_class_in_scope;
use super::lookup::refine_class_receiver_type;
use super::lookup::resolve_class;
use super::lookup::type_class_name;
use super::lookup::unclear_reference_name;
use super::lookup::unwrap_alias_type;
use super::members::enum_value_underlying_type;
use super::members::resolve_builtin_constructor_method;
use super::passes::calls::function_field_call_signature;
use super::rewrite_value;
use super::types::generics::specialize_return_type;
use super::types::generics::substitute_type;
use crate::base::ir::InvokeExprData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::model::ark_class::ArkClass;
use crate::registry::SdkGlobal;
use crate::scene::Scene;
use lookup::find_method_by_name;
use lookup::find_method_signature;
use lookup::find_scoped_invoke_method;
use lookup::find_static_method_by_name;
use overload::instance_invoke_method_name;
use overload::select_overload_signature;
use overload::template_to_string_stub_retired;

pub(in crate::inference) fn resolve_instance_invokes(scene: &mut Scene) {
    let mut candidates = scratch_instance_invokes();
    candidates.clear();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceInvokeExpr { base, .. } = value else {
            continue;
        };
        let base_type = match scene.ir_arena.value(*base) {
            ValueData::Local(local) if crate::base::ir::local_str(&scene.ir_arena.strings, local) != "this" => local.type_id,
            _ => continue,
        };
        candidates.push((index, base_type));
    }
    for slot in 0..candidates.len() {
        let (index, base_type) = candidates[slot];
        resolve_instance_invoke_candidate(scene, index, base_type);
    }
}

fn resolve_instance_invoke_candidate(scene: &mut Scene, index: usize, base_type: u32) {
    let Some(name) = instance_invoke_method_name(scene, index) else {
        return;
    };
    if name == "constructor" {
        return;
    }
    if should_skip_to_string_invoke(scene, index, base_type, &name) {
        return;
    }
    let unclear_name = unclear_reference_name(&scene.registry, base_type);
    let structural_type = matches!(
        scene.registry.type_canonicalizer.get_ref(base_type),
        Some(TypeData::Array { .. }) | Some(TypeData::Tuple { .. }) | Some(TypeData::Union { .. }) | Some(TypeData::Intersection { .. })
    );
    if unclear_name.is_none() && is_unclear(base_type) && !structural_type && !matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Unknown) | None) {
        return;
    }
    let receiver_base = match &scene.ir_arena.values[index] {
        ValueData::InstanceInvokeExpr { base, .. } => *base,
        _ => return,
    };
    let class_base_type = refine_class_receiver_type(scene, receiver_base, unwrap_alias_type(&scene.registry, base_type));
    let signature = resolve_instance_invoke_signature(scene, index, class_base_type, &name, unclear_name);
    if let Some(signature) = signature {
        apply_instance_invoke_signature(scene, index, signature);
    }
}

fn resolve_instance_invoke_signature(scene: &mut Scene, index: usize, class_base_type: u32, name: &str, unclear_name: Option<String>) -> Option<crate::model::ark_signature::MethodSignature> {
    if let Some(class_name) = unclear_name {
        for candidate in [class_name.clone(), format!("{class_name}Constructor")] {
            if let Some(signature) = find_member_across_named_classes(scene, &candidate, name) {
                return Some(signature);
            }
        }
        return None;
    }
    // TS's inferInvokeExprWithFunction resolves call/apply/bind on a function-typed
    // base against the SDK Function interface; a plain class lookup finds nothing.
    if resolve_function_like_invoke(scene, index, class_base_type, name) {
        return None;
    }
    let args: &[ValueId] = match &scene.ir_arena.values[index] {
        ValueData::InstanceInvokeExpr { invoke, .. } => scene.ir_arena.invoke_args_of(invoke),
        _ => return None,
    };
    resolve_class_invoke_signature(scene, class_base_type, name, args)
}

fn should_skip_to_string_invoke(scene: &mut Scene, index: usize, base_type: u32, name: &str) -> bool {
    match &scene.ir_arena.values[index] {
        ValueData::InstanceInvokeExpr { invoke, .. } => {
            name == "toString"
                && invoke.method_name.is_none()
                && scene.ir_arena.invoke_args_of(invoke).is_empty()
                && (template_to_string_stub_retired(scene, invoke)
                    || matches!(
                        scene.registry.type_canonicalizer.get_ref(base_type),
                        Some(TypeData::Any) | Some(TypeData::Unknown) | Some(TypeData::Generic { .. }) | None
                    ))
        }
        _ => false,
    }
}

fn resolve_function_like_invoke(scene: &mut Scene, index: usize, class_base_type: u32, name: &str) -> bool {
    let function_like = matches!(
        scene.registry.type_canonicalizer.get_ref(class_base_type),
        Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. })
    );
    if !function_like {
        return false;
    }
    let signature = scene.registry.sdk_global_map.get("Function").and_then(|entries| {
        entries.iter().find_map(|entry| {
            let SdkGlobal::Class(class_id) = entry else {
                return None;
            };
            scene
                .registry
                .class_sig_canonicalizer
                .get_model((*class_id).max(0) as usize)
                .and_then(|class| class.get_method_ref_with_name(&scene.registry, name))
                .and_then(|method| method.get_signature(&scene.registry).cloned())
        })
    });
    let Some(mut signature) = signature else {
        return true;
    };
    signature.declaring_class_temp_sig_id = None;
    let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
    if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
        invoke.method_sig_id = sig_id;
        invoke.temp_method_sig_id = temp_id;
        invoke.signature = Some(SharedMethodSignature::new(signature));
    }
    true
}

fn resolve_class_invoke_signature(scene: &Scene, class_base_type: u32, name: &str, args: &[ValueId]) -> Option<crate::model::ark_signature::MethodSignature> {
    let member_types: Vec<u32> = match scene.registry.type_canonicalizer.get_ref(class_base_type) {
        Some(TypeData::Intersection { type_ids }) => type_ids.clone(),
        _ => vec![class_base_type],
    };
    if member_types.len() > 1 {
        if let Some(signature) = resolve_intersection_invoke_signature(scene, &member_types, name, args) {
            return Some(signature);
        }
    }
    resolve_single_class_invoke_signature(scene, class_base_type, name, args)
}

fn resolve_intersection_invoke_signature(scene: &Scene, member_types: &[u32], name: &str, args: &[ValueId]) -> Option<crate::model::ark_signature::MethodSignature> {
    for member in member_types {
        let Some(class) = resolve_class_for_read(scene, *member) else {
            continue;
        };
        let class = class.class();
        if let Some(mut signature) = select_overload_signature(scene, class, name, args) {
            if signature.declaring_class_sig_id <= 0 {
                signature.declaring_class_sig_id = class.get_class_sig_id();
            }
            return Some(signature);
        }
    }
    None
}

fn resolve_single_class_invoke_signature(scene: &Scene, class_base_type: u32, name: &str, args: &[ValueId]) -> Option<crate::model::ark_signature::MethodSignature> {
    let Some(class) = resolve_class_for_read(scene, class_base_type) else {
        return type_class_name(&scene.registry, class_base_type).and_then(|class_name| find_member_across_named_classes(scene, &class_name, name));
    };
    let class = class.class();
    let class_name = class.get_signature(&scene.registry).class_name.clone();
    match select_overload_signature(scene, class, name, args) {
        Some(mut signature) => {
            if signature.declaring_class_sig_id <= 0 {
                signature.declaring_class_sig_id = class.get_class_sig_id();
            }
            Some(signature)
        }
        // A clear receiver class only resolves its own hierarchy plus SDK
        // declarations sharing its name (TS's getSdkGlobalMemberClasses); other
        // project classes with the same simple name are not candidates.
        None => find_member_across_sdk_named_classes(scene, &class_name, name),
    }
}

fn apply_instance_invoke_signature(scene: &mut Scene, index: usize, mut signature: crate::model::ark_signature::MethodSignature) {
    signature.declaring_class_temp_sig_id = None;
    let static_flag = signature.method_sub_signature.static_flag;
    let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
    if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
        invoke.method_sig_id = sig_id;
        invoke.temp_method_sig_id = temp_id;
        invoke.signature = Some(SharedMethodSignature::new(signature));
    }
    if static_flag {
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &scene.ir_arena.values[index] {
            let converted = invoke.clone();
            rewrite_value(scene, index, ValueData::StaticInvokeExpr { invoke: converted });
        }
    }
}

pub(in crate::inference) enum InvokeConversion {
    None,
    Static,
    Ptr {
        field_sig_id: i32,
        field_type: u32,
        method_sig_id: i32,
        temp_sig_id: Option<u32>,
    },
}

pub(in crate::inference) enum ClassForRead<'a> {
    Ref(&'a ArkClass),
    Owned(Box<ArkClass>),
}

impl ClassForRead<'_> {
    pub(in crate::inference) fn class(&self) -> &ArkClass {
        match self {
            ClassForRead::Ref(class) => class,
            ClassForRead::Owned(class) => class,
        }
    }
}

pub(in crate::inference) fn resolve_class_for_read<'a>(scene: &'a Scene, type_id: u32) -> Option<ClassForRead<'a>> {
    if let Some(underlying) = enum_value_underlying_type(scene, type_id) {
        if underlying != type_id {
            return resolve_class_for_read(scene, underlying);
        }
    }
    let fetch_started = detail_timer(scene);
    let type_data = scene.registry.type_canonicalizer.get(type_id);
    add_ibranch_nanos(8, fetch_started);
    let type_data = type_data?;
    let (class_sig_id, temp_sig_id) = match type_data {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => (class_sig_id, temp_sig_id),
        TypeData::Union { type_ids, .. } | TypeData::Intersection { type_ids } => {
            let union_started = detail_timer(scene);
            let mut found = None;
            for id in type_ids {
                if let Some(result) = resolve_class_for_read(scene, id) {
                    found = Some(result);
                    break;
                }
            }
            add_ibranch_nanos(9, union_started);
            return found;
        }
        TypeData::Generic { constraint_id: Some(constraint), .. } => return resolve_class_for_read(scene, constraint),
        TypeData::Generic { .. } => return None,
        other => {
            let builtin_started = detail_timer(scene);
            let name = builtin_class_name(&other);
            let result = name.and_then(|name| {
                if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, name)
                    && let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize)
                {
                    return Some(ClassForRead::Ref(class));
                }
                find_class_by_name(scene, name).map(|class| ClassForRead::Owned(Box::new(class)))
            });
            add_ibranch_nanos(11, builtin_started);
            return result;
        }
    };
    if class_sig_id > 0 {
        let canonical_started = detail_timer(scene);
        let found = scene.registry.class_sig_canonicalizer.get_model(class_sig_id as usize).map(ClassForRead::Ref);
        add_ibranch_nanos(12, canonical_started);
        found
    } else {
        let temp_started = detail_timer(scene);
        let found = match temp_sig_id.map(|id| id as usize).and_then(|id| scene.registry.temp_class_sig_canonicalizer.get_ref(id)) {
            Some(signature) => find_temp_class_in_scope(scene, signature).map(|class| ClassForRead::Owned(Box::new(class))),
            None => None,
        };
        add_ibranch_nanos(13, temp_started);
        found
    }
}

pub(in crate::inference) fn classify_invoke_conversion(scene: &Scene, base_type: u32, _base: u32, name: &str, static_invoke: bool, declaring_default_class: i32) -> InvokeConversion {
    let resolve_started = detail_timer(scene);
    let class = resolve_class_for_read(scene, base_type);
    add_ibranch_nanos(5, resolve_started);
    let Some(class) = class else {
        return InvokeConversion::None;
    };
    let name_started = detail_timer(scene);
    let class = class.class();
    add_ibranch_nanos(6, name_started);
    if static_invoke {
        return InvokeConversion::Static;
    }
    if declaring_default_class > 0 && class.get_class_sig_id() == declaring_default_class {
        return InvokeConversion::Static;
    }
    let field_started = detail_timer(scene);
    let field = class.get_field_ref_with_name(&scene.registry, name);
    add_ibranch_nanos(7, field_started);
    let Some(field) = field else {
        return InvokeConversion::None;
    };
    let field_type = field.get_type_id(&scene.registry);
    match function_field_call_signature(scene, field_type) {
        Some((method_sig_id, temp_sig_id)) => InvokeConversion::Ptr {
            field_sig_id: field.get_field_sig_id(),
            field_type,
            method_sig_id,
            temp_sig_id,
        },
        None => InvokeConversion::None,
    }
}

pub(in crate::inference) fn resolve_invoke(scene: &mut Scene, base_type: Option<u32>, invoke: &InvokeExprData) -> Option<(i32, u32)> {
    let raw_started = detail_timer(scene);
    let raw = resolve_invoke_raw(scene, base_type, invoke);
    add_invoke_nanos(0, raw_started);
    let (sig_id, return_type) = raw?;
    let spec_started = detail_timer(scene);
    let mut specialized = match base_type.filter(|type_id| !is_unclear(*type_id)) {
        Some(base) => specialize_return_type(scene, unwrap_alias_type(&scene.registry, base), sig_id, return_type),
        None => return_type,
    };
    if sig_id >= 0 {
        let mut bindings: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(sig_id as usize) {
            bind_generic_parameters(scene, invoke, &signature.method_sub_signature.parameters, &mut bindings);
        }
        if !bindings.is_empty() {
            specialized = substitute_type(scene, &bindings, specialized);
        }
    }
    add_invoke_nanos(8, spec_started);
    Some((sig_id, specialized))
}

fn bind_generic_parameters(scene: &Scene, invoke: &InvokeExprData, parameters: &[crate::model::ark_signature::MethodParameter], bindings: &mut std::collections::HashMap<String, u32>) {
    for (index, parameter) in parameters.iter().enumerate() {
        let Some(&arg) = scene.ir_arena.invoke_args_of(invoke).get(index) else {
            break;
        };
        let Some(TypeData::Generic { name, .. }) = scene.registry.type_canonicalizer.get_ref(parameter.type_id) else {
            continue;
        };
        let arg_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
        if arg_type != 0 && !is_unclear(arg_type) {
            bindings.entry(name.clone()).or_insert(arg_type);
        }
    }
}

pub(in crate::inference) fn resolve_invoke_raw(scene: &mut Scene, base_type: Option<u32>, invoke: &InvokeExprData) -> Option<(i32, u32)> {
    let (name, return_type_id, declaring_class_sig_id, declaring_class_temp_sig_id) = invoke_raw_parts(scene, invoke)?;
    if name == "constructor" && declaring_class_sig_id > 0 {
        return resolve_constructor_invoke(scene, invoke, declaring_class_sig_id, return_type_id);
    }
    if base_type.is_none()
        && invoke.method_sig_id >= 0
        && declaring_class_sig_id > 0
        && scene
            .registry
            .class_sig_canonicalizer
            .get_ref(declaring_class_sig_id as usize)
            .is_some_and(|class| class.declaring_file_sig_id > 0)
    {
        return Some((invoke.method_sig_id, return_type_id));
    }
    if let Some(base_type) = base_type.filter(|type_id| !is_unclear(*type_id) || matches!(scene.registry.type_canonicalizer.get_ref(*type_id), Some(TypeData::Generic { .. }))) {
        if let Some(result) = resolve_invoke_with_base_type(scene, base_type, &name) {
            return Some(result);
        }
    }
    let tail_started = detail_timer(scene);
    let info = InvokeRawInfo {
        name,
        return_type_id,
        declaring_class_sig_id,
        declaring_class_temp_sig_id,
    };
    resolve_invoke_tail(scene, base_type, invoke, &info, tail_started)
}

struct InvokeRawInfo {
    name: String,
    return_type_id: u32,
    declaring_class_sig_id: i32,
    declaring_class_temp_sig_id: Option<u32>,
}

fn invoke_raw_parts(scene: &Scene, invoke: &InvokeExprData) -> Option<(String, u32, i32, Option<u32>)> {
    let signature = if invoke.method_sig_id >= 0 {
        scene.registry.method_sig_canonicalizer.get_ref(invoke.method_sig_id as usize)
    } else if let Some(temp_id) = invoke.temp_method_sig_id {
        scene.registry.temp_method_sig_canonicalizer.get_ref(temp_id as usize)
    } else {
        None
    };
    match signature {
        Some(signature) => Some((
            signature.method_sub_signature.method_name.to_string(),
            signature.method_sub_signature.return_type_id,
            signature.declaring_class_sig_id,
            signature.declaring_class_temp_sig_id,
        )),
        None => Some((invoke.method_name.as_deref().map(str::to_string)?, 0, -1, None)),
    }
}

fn resolve_constructor_invoke(scene: &mut Scene, invoke: &InvokeExprData, declaring_class_sig_id: i32, return_type_id: u32) -> Option<(i32, u32)> {
    if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(declaring_class_sig_id as usize) {
        let call_signature = class
            .get_method_ref_with_name(&scene.registry, crate::base::names::synthetic::CONSTRUCT_SIGNATURE_NAME)
            .or_else(|| class.get_method_ref_with_name(&scene.registry, crate::base::names::synthetic::CALL_SIGNATURE_NAME));
        if let Some(signature) = call_signature.and_then(|method| method.get_signature(&scene.registry).cloned()) {
            let return_type = signature.method_sub_signature.return_type_id;
            let (sig_id, _) = scene.registry.route_method_signature(&signature);
            return Some((sig_id, return_type));
        }
    }
    Some((invoke.method_sig_id, return_type_id))
}

fn resolve_invoke_with_base_type(scene: &mut Scene, base_type: u32, name: &str) -> Option<(i32, u32)> {
    let function_started = detail_timer(scene);
    let is_function_like = matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. }));
    if is_function_like {
        if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, "Function") {
            let signature = match scene.registry.class_sig_canonicalizer.get_model(class_id as usize) {
                Some(class) => class.get_method_ref_with_name(&scene.registry, name).and_then(|method| method.get_signature(&scene.registry).cloned()),
                None => None,
            };
            if let Some(signature) = signature {
                let (sig_id, _) = scene.registry.route_method_signature(&signature);
                add_invoke_nanos(6, function_started);
                return Some((sig_id, signature.method_sub_signature.return_type_id));
            }
        }
    }
    add_invoke_nanos(6, function_started);
    let class_started = detail_timer(scene);
    // A generic-parameter receiver (`a: T`) resolves through its default type argument
    // when one is declared (`<T extends TestInterface = InterfaceImpl>` -> InterfaceImpl),
    // otherwise through its constraint (`<T extends TestInterface>` -> TestInterface).
    let generic_default = match scene.registry.type_canonicalizer.get_ref(base_type) {
        Some(TypeData::Generic {
            default_type_id: Some(default_id), ..
        }) => Some(*default_id),
        _ => None,
    };
    let class_resolution = generic_default.and_then(|default_id| resolve_class(scene, default_id)).or_else(|| resolve_class(scene, base_type));
    add_invoke_nanos(2, class_started);
    let (class, _) = class_resolution?;
    if let Some(result) = resolve_direct_or_static_class_invoke(scene, &class, name) {
        return Some(result);
    }
    if let Some(result) = resolve_super_class_invoke(scene, &class, name) {
        return Some(result);
    }
    let find_started = detail_timer(scene);
    let found = find_method_signature(scene, &class.get_name(&scene.registry), name, class.get_class_sig_id());
    add_invoke_nanos(5, find_started);
    found
}

fn resolve_direct_or_static_class_invoke(scene: &mut Scene, class: &ArkClass, name: &str) -> Option<(i32, u32)> {
    let class_sig_id = class.get_class_sig_id();
    let direct_started = detail_timer(scene);
    let (early, formal_signature) = {
        if let Some(method) = class.get_method_ref_with_name(&scene.registry, name) {
            match (method.get_method_sig_id(), method.get_signature(&scene.registry)) {
                (Some(method_sig_id), Some(signature)) if signature.declaring_class_sig_id == class_sig_id && signature.declaring_class_temp_sig_id.is_none() => {
                    (Some((method_sig_id as i32, signature.method_sub_signature.return_type_id)), None)
                }
                (_, Some(signature)) => {
                    let mut formal = signature.clone();
                    formal.declaring_class_sig_id = class_sig_id;
                    formal.declaring_class_temp_sig_id = None;
                    (None, Some(formal))
                }
                (_, None) => (None, None),
            }
        } else {
            (None, None)
        }
    };
    add_invoke_nanos(3, direct_started);
    if let Some(result) = early {
        return Some(result);
    }
    if let Some(formal) = formal_signature {
        let method_return_type = formal.method_sub_signature.return_type_id;
        let (sig_id, _) = scene.registry.route_method_signature(&formal);
        add_invoke_nanos(3, direct_started);
        return Some((sig_id, method_return_type));
    }
    let static_started = detail_timer(scene);
    if let Some(method) = class.get_static_method_ref_with_name(&scene.registry, name) {
        let resolved = match (method.get_method_sig_id(), method.get_signature(&scene.registry)) {
            (Some(method_sig_id), Some(signature)) if signature.declaring_class_sig_id == class_sig_id && signature.declaring_class_temp_sig_id.is_none() => {
                Some((method_sig_id as i32, signature.method_sub_signature.return_type_id))
            }
            (_, Some(signature)) => {
                let mut formal = signature.clone();
                formal.declaring_class_sig_id = class_sig_id;
                formal.declaring_class_temp_sig_id = None;
                let return_type = formal.method_sub_signature.return_type_id;
                Some((scene.registry.route_method_signature(&formal).0, return_type))
            }
            (_, None) => None,
        };
        if let Some(result) = resolved {
            add_invoke_nanos(3, static_started);
            return Some(result);
        }
    }
    add_invoke_nanos(3, static_started);
    None
}

fn resolve_super_class_invoke(scene: &mut Scene, class: &ArkClass, name: &str) -> Option<(i32, u32)> {
    let super_started = detail_timer(scene);
    let mut parent_id = crate::frontend::arkts::builder::ark_method_builder::resolve_super_class_ref(&scene.registry, class).map(|current| current.get_class_sig_id());
    while let Some(current_id) = parent_id {
        let (signature, next_id) = match scene.registry.class_sig_canonicalizer.get_model(current_id as usize) {
            Some(current) => {
                let signature = current
                    .get_method_ref_with_name(&scene.registry, name)
                    .and_then(|method| method.get_signature(&scene.registry).cloned());
                let next_id = crate::frontend::arkts::builder::ark_method_builder::resolve_super_class_ref(&scene.registry, current).map(|next| next.get_class_sig_id());
                (signature, next_id)
            }
            None => (None, None),
        };
        if let Some(signature) = signature {
            let return_type = signature.method_sub_signature.return_type_id;
            let mut formal = signature;
            formal.declaring_class_sig_id = current_id;
            formal.declaring_class_temp_sig_id = None;
            let (sig_id, _) = scene.registry.route_method_signature(&formal);
            add_invoke_nanos(4, super_started);
            return Some((sig_id, return_type));
        }
        parent_id = next_id;
    }
    add_invoke_nanos(4, super_started);
    None
}

fn resolve_invoke_tail(scene: &mut Scene, base_type: Option<u32>, invoke: &InvokeExprData, info: &InvokeRawInfo, tail_started: Option<std::time::Instant>) -> Option<(i32, u32)> {
    if info.name == "construct-signature" {
        add_invoke_nanos(7, tail_started);
        return Some((invoke.method_sig_id, info.return_type_id));
    }
    if let Some(declaring_name) = declaring_class_name(scene, info.declaring_class_sig_id, info.declaring_class_temp_sig_id) {
        if let Some(resolved) = resolve_builtin_constructor_method(scene, &declaring_name, &info.name) {
            add_invoke_nanos(7, tail_started);
            return Some(resolved);
        }
    }
    if let Some(resolved) = resolve_static_invoke_tail(scene, base_type, info, tail_started) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_to_string_object_fallback(scene, base_type, info, tail_started) {
        return Some(resolved);
    }
    add_invoke_nanos(7, tail_started);
    Some((invoke.method_sig_id, info.return_type_id))
}

fn declaring_class_name(scene: &Scene, declaring_class_sig_id: i32, declaring_class_temp_sig_id: Option<u32>) -> Option<String> {
    declaring_class_sig_id
        .checked_sub(0)
        .filter(|id| *id >= 0)
        .and_then(|id| scene.registry.class_sig_canonicalizer.get(id as usize))
        .map(|class| class.class_name.clone())
        .or_else(|| {
            declaring_class_temp_sig_id
                .and_then(|id| scene.registry.temp_class_sig_canonicalizer.get(id as usize))
                .map(|class| class.class_name.clone())
        })
}

fn resolve_static_invoke_tail(scene: &mut Scene, base_type: Option<u32>, info: &InvokeRawInfo, tail_started: Option<std::time::Instant>) -> Option<(i32, u32)> {
    if base_type.is_none() {
        if let Some(result) = resolve_concrete_class_static_method(scene, info) {
            add_invoke_nanos(7, tail_started);
            return Some(result);
        }
        if let Some(sig_id) = find_scoped_invoke_method(scene, &info.name) {
            add_invoke_nanos(7, tail_started);
            return Some((sig_id, info.return_type_id));
        }
        if let Some(method) = find_method_by_name(scene, &info.name)
            && method.get_signature(&scene.registry).is_some()
            && let Some(sig_id) = method.get_method_sig_id()
        {
            add_invoke_nanos(7, tail_started);
            return Some((sig_id as i32, info.return_type_id));
        }
        return None;
    }
    if let Some(sig_id) = find_static_method_by_name(scene, scene.current_inference_class, &info.name) {
        add_invoke_nanos(7, tail_started);
        return Some((sig_id, info.return_type_id));
    }
    None
}

fn resolve_concrete_class_static_method(scene: &Scene, info: &InvokeRawInfo) -> Option<(i32, u32)> {
    if info.declaring_class_sig_id <= 0 {
        return None;
    }
    let class = scene.registry.class_sig_canonicalizer.get_model(info.declaring_class_sig_id as usize)?;
    if class.get_name(&scene.registry) == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
        return None;
    }
    let method = class
        .get_static_method_with_name(&scene.registry, &info.name)
        .or_else(|| class.get_method_with_name(&scene.registry, &info.name))?;
    let signature = method.get_signature(&scene.registry).cloned()?;
    let sig_id = method.get_method_sig_id()?;
    Some((sig_id as i32, signature.method_sub_signature.return_type_id))
}

fn resolve_to_string_object_fallback(scene: &mut Scene, base_type: Option<u32>, info: &InvokeRawInfo, tail_started: Option<std::time::Instant>) -> Option<(i32, u32)> {
    let unresolved_receiver = matches!(base_type, Some(id) if matches!(scene.registry.type_canonicalizer.get_ref(id), Some(TypeData::Any) | Some(TypeData::Unknown)));
    if info.name != "toString" || unresolved_receiver {
        return None;
    }
    let object_sig = match crate::sdk::get_sdk_global(&scene.registry, crate::registry::type_ids::BUILTIN_OBJECT) {
        Some(SdkGlobal::Class(class_id)) => scene
            .registry
            .class_sig_canonicalizer
            .get_ref(class_id.max(0) as usize)
            .cloned()
            .unwrap_or_else(|| crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_OBJECT)),
        _ => crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_OBJECT),
    };
    let (class_sig_id, temp_class_id) = scene.registry.route_class_signature(&object_sig);
    let sub = crate::model::ark_signature::MethodSubSignature::new("toString", Vec::new(), scene.registry.string_type_id(), false);
    let method_sig = crate::model::ark_signature::MethodSignature::new(class_sig_id, sub, temp_class_id);
    let (sig_id, _) = scene.registry.route_method_signature(&method_sig);
    add_invoke_nanos(7, tail_started);
    Some((sig_id, scene.registry.string_type_id()))
}
