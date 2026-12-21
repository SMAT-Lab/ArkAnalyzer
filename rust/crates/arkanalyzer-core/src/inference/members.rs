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

use super::calls::lookup::field_name_for_ref;
use super::calls::lookup::field_name_is;
use super::calls::resolve_class_for_read;
use super::lookup::find_qualified_class;
use super::lookup::resolve_class;
use super::passes::static_invokes::build_for_of_array_cache;
use super::passes::static_invokes::for_of_return_done_field;
use super::rewrite_value;
use super::types::alias::imported_alias;
use super::types::generics::substitute_type;
use super::types::resolve::find_class_in_file;
use super::types::resolve::find_imported_class;
use super::values::method::is_unknown_type;
use crate::base::ir::FieldRefData;
use crate::base::ir::InvokeExprData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::inference::scratch::scratch_field_refs;
use crate::model::ark_class::ArkClass;
use crate::model::ark_signature::MethodSignature;
use crate::registry::Registry;
use crate::registry::SdkGlobal;
use crate::scene::Scene;

pub(in crate::inference) fn resolve_instance_field_refs(scene: &mut Scene) {
    let mut candidates = scratch_field_refs();
    candidates.clear();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, field } = value else {
            continue;
        };
        let base_type = match scene.ir_arena.value(*base) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if should_resolve_instance_field_base(scene, base_type) {
            candidates.push((index, base_type, field.is_dynamic()));
        }
    }
    let mut for_of_array_cache: Option<std::collections::HashMap<u32, bool>> = None;
    for &(index, base_type, dynamic) in candidates.iter() {
        if let Some(resolved) = resolve_instance_field_ref_at(scene, index, base_type, dynamic, &mut for_of_array_cache) {
            apply_instance_field_resolution(scene, index, base_type, resolved);
        }
    }
}

fn should_resolve_instance_field_base(scene: &Scene, base_type: u32) -> bool {
    let is_temp_class_base = matches!(
        scene.registry.type_canonicalizer.get_ref(base_type),
        Some(TypeData::Class { class_sig_id, temp_sig_id: Some(_), .. }) if *class_sig_id <= 0
    );
    // An AliasType whose original union still holds a formal generic (`IteratorResult<T, any>`)
    // is "unclear" by id, but TS still resolves its member fields (substituting the union's
    // instantiated generic arguments); keep it as a candidate.
    let is_alias_base = matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::AliasType { .. }));
    !(is_unclear(base_type) && !is_temp_class_base && !is_alias_base && !matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Array { .. })))
}

fn resolve_instance_field_ref_at(
    scene: &mut Scene,
    index: usize,
    base_type: u32,
    dynamic: bool,
    for_of_array_cache: &mut Option<std::collections::HashMap<u32, bool>>,
) -> Option<(i32, u32, Option<u32>)> {
    let field = match &scene.ir_arena.values[index] {
        ValueData::InstanceFieldRef { field, .. } => field.clone(),
        _ => return None,
    };
    let mut resolved = resolve_instance_field(scene, base_type, &field, dynamic);
    if field_name_is(scene, &field, "done") {
        if let Some(done) = resolve_for_of_done_field(scene, index, base_type, for_of_array_cache) {
            resolved = Some(done);
        }
    }
    if resolved.is_none() {
        resolved = resolve_instance_field_by_class(scene, base_type, &field, dynamic);
    }
    if resolved.as_ref().is_none_or(|(field_sig_id, _, temp_field_sig_id)| *field_sig_id <= 0 && temp_field_sig_id.is_none()) {
        resolved = resolve_temp_class_field(scene, base_type, &field).or(resolved);
    }
    resolved
}

fn resolve_for_of_done_field(scene: &mut Scene, index: usize, base_type: u32, for_of_array_cache: &mut Option<std::collections::HashMap<u32, bool>>) -> Option<(i32, u32, Option<u32>)> {
    let iterator_result_base = match &scene.ir_arena.values[index] {
        ValueData::InstanceFieldRef { base, .. } => Some(*base),
        _ => None,
    }?;
    if !matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::AliasType { alias_name, .. }) if alias_name == "IteratorResult") {
        return None;
    }
    let is_array = for_of_array_cache
        .get_or_insert_with(|| build_for_of_array_cache(scene))
        .get(&iterator_result_base.into())
        .copied()
        .unwrap_or(false);
    if !is_array {
        return None;
    }
    for_of_return_done_field(scene).map(|(field_sig_id, type_id)| (field_sig_id, type_id, None))
}

fn resolve_instance_field_by_class(scene: &mut Scene, base_type: u32, field: &FieldRefData, dynamic: bool) -> Option<(i32, u32, Option<u32>)> {
    let field_name = field_name_for_ref(scene, field);
    if field_name.is_empty() {
        return None;
    }
    let (class, _) = resolve_class(scene, base_type)?;
    if let Some(resolved) = resolve_private_or_method_ref_field(scene, &class, &field_name) {
        return Some(resolved);
    }
    resolve_member_or_synthetic_field(scene, &class, &field_name, base_type, dynamic)
}

fn resolve_private_or_method_ref_field(scene: &mut Scene, class: &ArkClass, field_name: &str) -> Option<(i32, u32, Option<u32>)> {
    // A private identifier reference (`this.#userCount`) keeps its `#` name but
    // takes the declared field's type (`#userCount` -> class field `userCount`).
    if let Some(private_name) = field_name.strip_prefix('#') {
        let declared = class
            .get_static_field_with_name(&mut scene.registry, private_name)
            .or_else(|| class.get_field_with_name(&mut scene.registry, private_name));
        if let Some(declared) = declared {
            let declared_type = declared.get_type_id(&scene.registry);
            if !is_unclear(declared_type) && !is_unknown_type(scene, declared_type) {
                let field_sig = crate::model::ark_signature::FieldSignature::new_class(field_name, class.get_class_sig_id(), declared_type, false, None);
                let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&field_sig);
                return Some((field_sig_id, declared_type, temp_field_sig_id));
            }
        }
    }
    // TS treats `obj.method` as a method reference: the field access carries the
    // method's function type when the class has no field of that name.
    let method_info = class
        .get_method_ref_with_name(&scene.registry, field_name)
        .and_then(|method| method.get_signature(&scene.registry).cloned().map(|signature| (signature, method.is_static())));
    let (signature, is_static) = method_info?;
    let type_id = scene.registry.function_type_id(&signature, None);
    let field_sig = crate::model::ark_signature::FieldSignature::new_class(field_name, class.get_class_sig_id(), type_id, is_static, None);
    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&field_sig);
    Some((field_sig_id, type_id, temp_field_sig_id))
}

fn resolve_member_or_synthetic_field(scene: &mut Scene, class: &ArkClass, field_name: &str, base_type: u32, dynamic: bool) -> Option<(i32, u32, Option<u32>)> {
    let is_library = scene
        .registry
        .file_sig_canonicalizer
        .get_model(class.get_declaring_file_id().max(0) as usize)
        .map(|file| !file.is_project_file())
        .unwrap_or(false);
    let is_enum = class.get_category() == crate::model::ark_class::class_category::ENUM;
    let capitalized = uppercase_field_name(field_name);
    let has_member_field = if is_enum && !is_library {
        class.get_static_field_with_name(&mut scene.registry, &capitalized)
    } else {
        None
    };
    if (is_library && class.get_name(&scene.registry).contains("Array")) || has_member_field.is_some() {
        return resolve_member_field(scene, class, field_name, has_member_field);
    }
    synthesize_member_field(scene, class, field_name, base_type, dynamic)
}

fn uppercase_field_name(field_name: &str) -> String {
    let mut chars = field_name.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn resolve_member_field(scene: &mut Scene, class: &ArkClass, field_name: &str, has_member_field: Option<crate::model::ark_field::ArkField>) -> Option<(i32, u32, Option<u32>)> {
    let unknown = scene.registry.unknown_type_id();
    // Dynamic enum lookup (`E[local]`) keeps the member's EnumValueType on
    // the synthesized field signature, like TS's `getEnumValueType`.
    let field_type = match has_member_field.as_ref() {
        Some(member) => scene.registry.enum_value_type_id(member.get_field_sig_id(), None),
        None => unknown,
    };
    let signature = crate::model::ark_signature::FieldSignature::new_class(field_name, class.get_class_sig_id(), field_type, false, None);
    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
    Some((field_sig_id, field_type, temp_field_sig_id))
}

fn synthesize_member_field(scene: &mut Scene, class: &ArkClass, field_name: &str, base_type: u32, dynamic: bool) -> Option<(i32, u32, Option<u32>)> {
    // TS's getFieldSignature creates a synthetic field on the base class when no
    // member of that name exists (e.g. MyStruct.prototype); the field gets the
    // ref's type and is static only on the default class.
    let class_name = class.get_name(&scene.registry);
    let is_project_file = scene
        .registry
        .file_sig_canonicalizer
        .get_model(class.get_declaring_file_id().max(0) as usize)
        .map(|file| file.is_project_file())
        .unwrap_or(false);
    let object_base_union = class_name == crate::registry::type_ids::BUILTIN_OBJECT && !dynamic && matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Union { .. }));
    let synthesizable = (is_project_file || object_base_union)
        && class.get_category() != crate::model::ark_class::class_category::ENUM
        && !class_name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX);
    if !synthesizable {
        return None;
    }
    let unknown = scene.registry.unknown_type_id();
    let is_default_class = class_name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME;
    let signature = crate::model::ark_signature::FieldSignature::new_class(field_name, class.get_class_sig_id(), unknown, is_default_class, None);
    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
    Some((field_sig_id, unknown, temp_field_sig_id))
}

fn resolve_temp_class_field(scene: &mut Scene, base_type: u32, field: &FieldRefData) -> Option<(i32, u32, Option<u32>)> {
    // `delete p.y` where `p = new Point()` and Point is an unresolved temp class:
    // TS creates the field signature on the temp class itself (`%unk/%unk: Point.y`),
    // not on a bare %unk class. Resolve_class cannot build a temp class model for an
    // unknown-file name, so synthesize the temp field signature directly.
    let TypeData::Class {
        class_sig_id,
        temp_sig_id: Some(temp_class_id),
        ..
    } = scene.registry.type_canonicalizer.get_ref(base_type).cloned()?
    else {
        return None;
    };
    if class_sig_id > 0 {
        return None;
    }
    let field_name = field_name_for_ref(scene, field);
    if field_name.is_empty() {
        return None;
    }
    let unknown = scene.registry.unknown_type_id();
    let signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, -1, unknown, false, Some(temp_class_id));
    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
    Some((field_sig_id, unknown, temp_field_sig_id))
}

fn apply_instance_field_resolution(scene: &mut Scene, index: usize, base_type: u32, resolved: (i32, u32, Option<u32>)) {
    let (field_sig_id, type_id, temp_field_sig_id) = resolved;
    let type_id = crate::base::ids::TypeId::from(type_id);
    let temp_field_sig_id = temp_field_sig_id.map(crate::base::ids::TempFieldSigId::from);
    let resolved_static = resolved_instance_field_is_static(scene, field_sig_id, temp_field_sig_id);
    let (base_is_this, static_field) = instance_field_reference_base(scene, index);
    let export_resolved_static = resolved_static && !base_is_this && static_field.is_some() && resolved_static_field_is_exported(scene, base_type, static_field.as_ref().unwrap());
    if resolved_static && (base_is_this || export_resolved_static) {
        if let Some(mut field) = static_field {
            // TS turns a static field access through `this` into a bare StaticFieldRef
            // (e.g. `this.name` in an anonFunc's default-class `this`).
            field.set_field_sig_id(field_sig_id);
            field.set_temp_sig(temp_field_sig_id);
            field.set_instantiated_type(Some(type_id));
            rewrite_value(scene, index, ValueData::StaticFieldRef { field });
            return;
        }
    }
    if let ValueData::InstanceFieldRef { field: value_field, .. } = &mut scene.ir_arena.values[index] {
        // The build-time ref already carries the canonical (declaration-point) field
        // signature, so a matching field_sig_id is not enough to skip: a generic field
        // (`IteratorYieldResult.value: TYield`) still needs its use-site instantiated
        // type (`T` / union / number) recorded.
        if value_field.get_field_sig_id() == field_sig_id && value_field.temp_sig().is_none() && value_field.instantiated_type() == Some(type_id) {
            return;
        }
        if value_field.get_field_sig_id() == field_sig_id && value_field.temp_sig() == temp_field_sig_id && value_field.instantiated_type() == Some(type_id) {
            return;
        }
        value_field.set_field_sig_id(field_sig_id);
        value_field.set_temp_sig(temp_field_sig_id);
        value_field.set_instantiated_type(Some(type_id));
    }
}

fn resolved_instance_field_is_static(scene: &Scene, field_sig_id: i32, temp_field_sig_id: Option<crate::base::ids::TempFieldSigId>) -> bool {
    if field_sig_id > 0 {
        return scene
            .registry
            .field_sig_canonicalizer
            .get_ref(field_sig_id as usize)
            .map(|signature| signature.static_flag)
            .unwrap_or(false);
    }
    temp_field_sig_id
        .and_then(|id| scene.registry.temp_field_sig_canonicalizer.get_ref(id.get() as usize))
        .map(|signature| signature.static_flag)
        .unwrap_or(false)
}

fn instance_field_reference_base(scene: &Scene, index: usize) -> (bool, Option<crate::base::ir::FieldRefData>) {
    match &scene.ir_arena.values[index] {
        ValueData::InstanceFieldRef { base, field, .. } => (
            matches!(scene.ir_arena.value(*base), ValueData::Local(local) if scene.ir_arena.strings.get(local.name_id) == "this"),
            Some(field.clone()),
        ),
        _ => (false, None),
    }
}

fn resolved_static_field_is_exported(scene: &mut Scene, base_type: u32, field: &crate::base::ir::FieldRefData) -> bool {
    let Some((class, _)) = resolve_class(scene, base_type) else {
        return false;
    };
    if !class.is_default_ark_class(&scene.registry) {
        return false;
    }
    let Some(file) = scene.registry.file_sig_canonicalizer.get_model(class.declaring_file_id.max(0) as usize).cloned() else {
        return false;
    };
    let name = field_name_for_ref(scene, field);
    file.get_export_info(&name).is_some()
}

pub(in crate::inference) fn resolve_accessor_refs(scene: &mut Scene) {
    let mut candidates: Vec<(usize, u32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, .. } = value else {
            continue;
        };
        let base_type = match scene.ir_arena.value(*base) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        candidates.push((index, base_type));
    }
    for (index, base_type) in candidates {
        let field = match &scene.ir_arena.values[index] {
            ValueData::InstanceFieldRef { field, .. } => field.clone(),
            _ => continue,
        };
        let name = field_name_for_ref(scene, &field);
        let field_class = if field.get_field_sig_id() >= 0 {
            scene
                .registry
                .field_sig_canonicalizer
                .get_ref(field.get_field_sig_id() as usize)
                .and_then(|signature| signature.declaring_class_sig_id)
                .and_then(|class_id| scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize).cloned())
        } else {
            None
        };
        let class = if is_unclear(base_type) {
            field_class
        } else {
            resolve_class(scene, base_type).map(|(class, _)| class).or(field_class)
        };
        let Some(class) = class else {
            continue;
        };
        if class.get_field_with_name(&mut scene.registry, &name).is_some() || class.get_static_field_with_name(&mut scene.registry, &name).is_some() {
            continue;
        }
        let accessor_name = format!("{}{}", crate::base::names::synthetic::GETTER_PREFIX, name);
        let Some(method) = class
            .get_method_with_name(&scene.registry, &accessor_name)
            .or_else(|| class.get_static_method_with_name(&scene.registry, &accessor_name))
        else {
            continue;
        };
        let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
            continue;
        };
        let static_accessor = method.is_static() || signature.method_sub_signature.static_flag;
        if !static_accessor && is_unclear(base_type) {
            continue;
        }
        let return_type = signature.method_sub_signature.return_type_id;
        signature.declaring_class_sig_id = class.get_class_sig_id();
        signature.declaring_class_temp_sig_id = None;
        let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
        let args = scene.ir_arena.intern_invoke_args(&[]);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(signature)),
            method_name: Some(scene.ir_arena.intern_shared(&accessor_name)),
            method_sig_id,
            temp_method_sig_id,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        if static_accessor {
            rewrite_value(scene, index, ValueData::StaticInvokeExpr { invoke: Box::new(invoke) });
        } else {
            let base = match scene.ir_arena.value((index as u32).into()) {
                ValueData::InstanceFieldRef { base, .. } => *base,
                _ => continue,
            };
            rewrite_value(scene, index, ValueData::InstanceInvokeExpr { base, invoke: Box::new(invoke) });
        }
        let _ = return_type;
    }
}

/// TS resolves a qualified type reference `Enum.Member` through the enum class and returns
/// an EnumValueType whose printed form is the enum field's signature
/// (`@Sdk/...: sensor.SensorId.[static]COLOR`).
pub(in crate::inference) fn resolve_enum_member_type(scene: &mut Scene, name: &str, scope_file: Option<i32>) -> Option<u32> {
    let (class_name, member_name) = name.rsplit_once('.')?;
    let class = scope_file
        .and_then(|file_id| find_class_in_file(scene, file_id, class_name).or_else(|| find_imported_class(scene, file_id, class_name)))
        .or_else(|| find_qualified_class(scene, class_name))?;
    if class.get_category() != crate::model::ark_class::class_category::ENUM {
        return None;
    }
    let field = class.get_static_field_with_name(&mut scene.registry, member_name)?;
    Some(scene.registry.enum_value_type_id(field.get_field_sig_id(), None))
}

pub(in crate::inference) fn field_type(reg: &Registry, field: &FieldRefData) -> u32 {
    if field.get_field_sig_id() >= 0 {
        if let Some(signature) = reg.field_sig_canonicalizer.get(field.get_field_sig_id() as usize) {
            if signature.is_unclear() {
                return 0;
            }
            return signature.type_id;
        }
    }
    if let Some(temp_id) = field.temp_sig() {
        if let Some(signature) = reg.temp_field_sig_canonicalizer.get(temp_id.get() as usize) {
            if signature.is_unclear() {
                return 0;
            }
            return signature.type_id;
        }
    }
    0
}

pub(in crate::inference) fn enum_field_value_type(scene: &mut Scene, field: &FieldRefData) -> Option<u32> {
    let field_sig_id = field.get_field_sig_id();
    if field_sig_id < 0 {
        return None;
    }
    let signature = scene.registry.field_sig_canonicalizer.get(field_sig_id as usize)?;
    let class_id = signature.declaring_class_sig_id?;
    let class = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize)?.clone();
    if class.get_category() != crate::model::ark_class::class_category::ENUM {
        return None;
    }
    Some(scene.registry.enum_value_type_id(field_sig_id, None))
}

/// TS's `IRInference.inferInstanceMember` resolves an EnumValueType receiver through the
/// enum member's constant type (`baseType.getConstant()?.getType()`): numeric enum members
/// behave like NumberType, string members like StringType, so `e.toString()` picks
/// Number.toString / String.toString rather than Object.toString. Rust derives the constant
/// type from the member's last initializer (the field signature itself is an EnumValueType).
pub(in crate::inference) fn enum_value_underlying_type(scene: &Scene, type_id: u32) -> Option<u32> {
    let (field_sig_id, temp_field_sig_id) = match scene.registry.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::EnumValue { field_sig_id, temp_field_sig_id }) => (*field_sig_id, *temp_field_sig_id),
        _ => return None,
    };
    if let Some(&builder_type) = scene.registry.enum_field_declared_types.get(&field_sig_id) {
        if builder_type != 0 && !is_unclear(builder_type) {
            return Some(builder_type);
        }
    }
    let declared = if field_sig_id >= 0 {
        scene.registry.field_sig_canonicalizer.get(field_sig_id as usize).map(|signature| signature.type_id)
    } else {
        temp_field_sig_id
            .and_then(|id| scene.registry.temp_field_sig_canonicalizer.get(id as usize))
            .map(|signature| signature.type_id)
    }?;
    if !matches!(scene.registry.type_canonicalizer.get_ref(declared), Some(TypeData::EnumValue { .. })) {
        return Some(declared);
    }
    let field = scene.registry.field_sig_canonicalizer.get_model(field_sig_id.max(0) as usize)?;
    let &last = field.get_initializer().last()?;
    let StmtKind::Assign { right, .. } = scene.ir_arena.stmt(last.into()).kind else {
        return None;
    };
    let type_id = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
    if type_id == 0 || is_unclear(type_id) { None } else { Some(type_id) }
}

pub(in crate::inference) fn field_lookup_in_class(scene: &Scene, class: &ArkClass, name: &str) -> Option<(i32, u32)> {
    let mut current = Some(class);
    while let Some(class_ref) = current {
        let hit = class_ref
            .get_field_ref_with_name(&scene.registry, name)
            .map(|field| (field.get_field_sig_id(), field.get_type_id(&scene.registry)));
        if hit.is_some() {
            return hit;
        }
        current = crate::frontend::arkts::builder::ark_method_builder::resolve_super_class_ref(&scene.registry, class_ref);
    }
    None
}

fn field_candidate_score(type_id: u32, any_type_id: u32) -> u8 {
    // TS `IRInference.inferInstanceMember` walks the (sorted) union members in order and
    // returns the first non-`any` result; only `any` is deferred as a fallback. Unclear
    // results (e.g. a formal `GenericType`) are still returned, not demoted behind `any`.
    if type_id == any_type_id { 1 } else { 0 }
}

fn instantiate_field_type(scene: &mut Scene, member_type: u32, field_sig_id: i32, field_type: u32) -> u32 {
    let (class_sig_id, args) = match scene.registry.type_canonicalizer.get_ref(member_type) {
        Some(TypeData::Class {
            class_sig_id,
            real_generic_type_ids: Some(args),
            ..
        }) => (*class_sig_id, args.clone()),
        _ => return field_type,
    };
    let Some(field_sig) = scene.registry.field_sig_canonicalizer.get_ref(field_sig_id.max(0) as usize) else {
        return field_type;
    };
    if field_sig.declaring_class_sig_id != Some(class_sig_id) {
        return field_type;
    }
    let generic_ids = match scene.registry.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize) {
        Some(class) => class.generic_type_ids.clone().unwrap_or_default(),
        None => return field_type,
    };
    let mut map = std::collections::HashMap::new();
    for (index, generic_id) in generic_ids.iter().enumerate() {
        let Some(TypeData::Generic { name, default_type_id, .. }) = scene.registry.type_canonicalizer.get_ref(*generic_id) else {
            continue;
        };
        let arg = args.get(index).copied().or(*default_type_id).unwrap_or_else(|| scene.registry.unknown_type_id());
        map.insert(name.clone(), arg);
    }
    if map.is_empty() { field_type } else { substitute_type(scene, &map, field_type) }
}

/// Type id of a class model's signature-based ClassType.
fn class_model_type_id(scene: &mut Scene, class: &ArkClass) -> Option<u32> {
    let signature = scene.registry.class_sig_canonicalizer.get_ref(class.get_class_sig_id() as usize)?.clone();
    Some(scene.registry.class_type_id(&signature, None))
}

/// `parseArkExport2TypeID` equivalent for an export member: class -> ClassType,
/// namespace -> AnnotationNamespaceType, alias -> AliasType, method -> FunctionType.
pub(in crate::inference) fn export_member_type_id(scene: &mut Scene, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut std::collections::HashSet<i32>) -> Option<u32> {
    let info = file.get_export_info(name)?.clone();
    resolve_export_info_type(scene, file, &info, visited)
}

fn resolve_export_info_type(scene: &mut Scene, file: &crate::model::ark_file::ArkFile, info: &crate::model::ark_export::ExportInfo, visited: &mut std::collections::HashSet<i32>) -> Option<u32> {
    use crate::model::ark_export::ExportRef;
    if let Some(export) = info.ark_export.clone() {
        match export {
            ExportRef::Class(class_id) => {
                let signature = scene.registry.class_sig_canonicalizer.get_ref(class_id as usize)?.clone();
                return Some(scene.registry.class_type_id(&signature, None));
            }
            ExportRef::Namespace(namespace_id) => return Some(scene.registry.annotation_namespace_type_id(namespace_id as i32)),
            ExportRef::Method(method_id) => {
                if let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(method_id as usize).cloned() {
                    return Some(scene.registry.function_type_id(&signature, None));
                }
            }
            ExportRef::Local(_) => return None,
        }
    }
    let origin = info.get_origin_name();
    if let Some(from) = info.get_from() {
        let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from)?;
        if origin == crate::base::names::source::ALL {
            let class = target.get_default_class(&scene.registry)?;
            return class_model_type_id(scene, &class);
        }
        if !visited.insert(target.get_file_sig_id()) {
            return None;
        }
        return export_member_type_id(scene, &target, &origin, visited);
    }
    if info.get_export_clause_type() == crate::model::ark_export::export_type::TYPE {
        let alias = scene
            .file_type_alias_index
            .get(&file.get_file_sig_id())
            .and_then(|map| map.get(origin.as_str()))
            .copied()
            .or_else(|| imported_alias(scene, file.get_file_sig_id(), &origin));
        if let Some(alias) = alias {
            return Some(alias);
        }
    }
    find_file_symbol_type(scene, file, &origin, visited)
}

/// `findArkExportInFile` type equivalent: namespace / alias / class / default-class method /
/// imported binding.
fn find_file_symbol_type(scene: &mut Scene, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut std::collections::HashSet<i32>) -> Option<u32> {
    if let Some(namespace) = file.get_namespaces(&scene.registry).into_iter().find(|namespace| namespace.get_name(&scene.registry) == name) {
        return Some(scene.registry.annotation_namespace_type_id(namespace.namespace_sig_id));
    }
    if let Some(alias) = scene.file_type_alias_index.get(&file.get_file_sig_id()).and_then(|map| map.get(name)).copied() {
        return Some(alias);
    }
    if let Some(class) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(&scene.registry, file, name) {
        return class_model_type_id(scene, &class);
    }
    if let Some(default_class) = file.get_default_class(&scene.registry) {
        if let Some(method) = default_class
            .get_method_with_name(&scene.registry, name)
            .or_else(|| default_class.get_static_method_with_name(&scene.registry, name))
        {
            if let Some(signature) = method.get_signature(&scene.registry).cloned() {
                return Some(scene.registry.function_type_id(&signature, None));
            }
        }
    }
    if let Some(import) = file.get_import_info(name).cloned() {
        let from = import.get_from()?.to_string();
        let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, &from)?;
        if !visited.insert(target.get_file_sig_id()) {
            return None;
        }
        let origin = import.get_origin_name();
        if origin == crate::base::names::source::ALL || import.is_default() {
            let class = target.get_default_class(&scene.registry)?;
            return class_model_type_id(scene, &class);
        }
        return export_member_type_id(scene, &target, &origin, visited);
    }
    None
}

/// Mirror TS's `findArkExport` side effect on local exports: a default-class member
/// lookup fills the export's `arkExport` without touching its clause type, so the clause
/// stays printed (only clauses first resolved by `resolve_local_export_types` become LOCAL).
fn cache_default_class_local_export(scene: &mut Scene, file: &crate::model::ark_file::ArkFile, name: &str) {
    let Some(info) = file.get_export_info(name).cloned() else {
        return;
    };
    if info.ark_export.is_some() || info.get_from().is_some() || info.get_export_clause_type() != crate::model::ark_export::export_type::UNKNOWN {
        return;
    }
    let Some(default_class) = file.get_default_class(&scene.registry) else {
        return;
    };
    let Some(default_method) = default_class.default_method_sig_id.and_then(|id| scene.registry.method_sig_canonicalizer.get_model(id as usize)) else {
        return;
    };
    let Some(body) = default_method.get_body() else {
        return;
    };
    if !body.get_locals().contains_key(&scene.ir_arena.strings, name) {
        return;
    }
    let mut next = info;
    next.ark_export = Some(crate::model::ark_export::ExportRef::Local(scene.ir_arena.intern_shared(name)));
    if let Some(mut model) = scene.registry.file_sig_canonicalizer.get_model(file.get_file_sig_id().max(0) as usize).cloned() {
        model.add_export_info(next);
        scene.registry.register_file(file.get_file_sig_id(), model);
    }
}

/// Resolve `namespace.member(...)` for a namespace-typed value (TS's AnnotationNamespaceType
/// branch in `inferInvokeExpr`): the namespace default class method, else the member through
/// the namespace's export info (searching the declaring file's default class).
pub(in crate::inference) fn namespace_export_method(scene: &mut Scene, namespace_sig_id: i32, name: &str) -> Option<MethodSignature> {
    let namespace = scene.registry.namespace_sig_canonicalizer.get_model(namespace_sig_id as usize)?.clone();
    if let Some(default_class) = namespace.get_default_class(&scene.registry) {
        if let Some(method) = default_class
            .get_method_with_name(&scene.registry, name)
            .or_else(|| default_class.get_static_method_with_name(&scene.registry, name))
        {
            if let Some(signature) = method.get_signature(&scene.registry).cloned() {
                return Some(signature);
            }
        }
    }
    let info = namespace.export_infos.get(name)?.clone();
    if info.get_from().is_some() {
        return None;
    }
    let origin = info.get_origin_name();
    let file = scene.registry.file_sig_canonicalizer.get_model(namespace.declaring_file_id.max(0) as usize)?.clone();
    let default_class = file.get_default_class(&scene.registry)?;
    default_class
        .get_method_with_name(&scene.registry, &origin)
        .or_else(|| default_class.get_static_method_with_name(&scene.registry, &origin))
        .and_then(|method| method.get_signature(&scene.registry).cloned())
}

pub(in crate::inference) fn resolve_instance_field(scene: &mut Scene, base_type: u32, field: &FieldRefData, dynamic: bool) -> Option<(i32, u32, Option<u32>)> {
    let name = instance_field_name(scene, field)?;
    if let Some(resolved) = resolve_function_closure_field(scene, base_type, &name) {
        return Some(resolved);
    }
    let (member_types, current_member) = instance_field_member_types(scene, base_type);
    if let Some(resolved) = resolve_current_member_field(scene, current_member, &member_types, &name) {
        return Some(resolved);
    }
    let (best, primary) = resolve_member_field_best(scene, &member_types, &name);
    if let Some(resolved) = best {
        return Some(resolved);
    }
    let primary = primary?;
    resolve_primary_field_fallback(scene, base_type, dynamic, &name, &primary)
}

fn instance_field_name(scene: &Scene, field: &FieldRefData) -> Option<String> {
    if field.get_field_sig_id() >= 0 {
        Some(scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize)?.field_name.clone())
    } else {
        Some(scene.registry.temp_field_sig_canonicalizer.get(field.temp_sig()?.get() as usize)?.field_name.clone())
    }
}

fn resolve_function_closure_field(scene: &mut Scene, base_type: u32, name: &str) -> Option<(i32, u32, Option<u32>)> {
    if !matches!(scene.registry.type_canonicalizer.get_ref(base_type), Some(TypeData::Function { .. } | TypeData::Closure { .. })) {
        return None;
    }
    let entries = scene.registry.sdk_global_map.get("Function").cloned()?;
    for entry in entries {
        let SdkGlobal::Class(class_id) = entry else {
            continue;
        };
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize).cloned() else {
            continue;
        };
        if let Some((field_sig_id, field_type)) = field_lookup_in_class(scene, &class, name) {
            return Some((field_sig_id, field_type, None));
        }
    }
    None
}

fn instance_field_member_types(scene: &Scene, base_type: u32) -> (Vec<u32>, Option<u32>) {
    match scene.registry.type_canonicalizer.get_ref(base_type) {
        Some(TypeData::Union { type_ids, curr_type_id }) => (type_ids.clone(), Some(*curr_type_id)),
        // An AliasType such as `IteratorResult<T, TReturn>` exposes the members of its
        // original union, each already carrying its instantiated real generic arguments
        // (`IteratorYieldResult<T>`); look the field up on those members so
        // `result.value` substitutes `TYield` -> T.
        Some(TypeData::AliasType { original_type_id, .. }) => match scene.registry.type_canonicalizer.get_ref(*original_type_id) {
            Some(TypeData::Union { type_ids, curr_type_id }) => (type_ids.clone(), Some(*curr_type_id)),
            _ => (vec![*original_type_id], None),
        },
        _ => (vec![base_type], None),
    }
}

fn resolve_current_member_field(scene: &mut Scene, current_member: Option<u32>, member_types: &[u32], name: &str) -> Option<(i32, u32, Option<u32>)> {
    let current_member = current_member.filter(|id| *id > 0)?;
    if !member_types.contains(&current_member) {
        return None;
    }
    let lookup = match resolve_class_for_read(scene, current_member) {
        Some(class) => field_lookup_in_class(scene, class.class(), name),
        None => None,
    };
    let (field_sig_id, raw_type) = lookup?;
    let type_id = instantiate_field_type(scene, current_member, field_sig_id, raw_type);
    Some((field_sig_id, type_id, None))
}

type ResolvedField = (i32, u32, Option<u32>);

struct PrimaryClassInfo {
    class_name: String,
    class_sig_id: i32,
    category: u32,
    declaring_namespace_sig_id: Option<i32>,
    declaring_file_id: i32,
}

fn resolve_member_field_best(scene: &mut Scene, member_types: &[u32], name: &str) -> (Option<ResolvedField>, Option<PrimaryClassInfo>) {
    let any_type_id = scene.registry.any_type_id();
    let mut best: Option<(u8, i32, u32)> = None;
    let mut primary: Option<PrimaryClassInfo> = None;
    for &member in member_types {
        let lookup = match resolve_class_for_read(scene, member) {
            Some(class) => {
                let class = class.class();
                if primary.is_none() {
                    primary = Some(PrimaryClassInfo {
                        class_name: class.get_signature(&scene.registry).class_name.clone(),
                        class_sig_id: class.get_class_sig_id(),
                        category: class.get_category(),
                        declaring_namespace_sig_id: class.get_declaring_namespace_sig_id(),
                        declaring_file_id: class.declaring_file_id,
                    });
                }
                field_lookup_in_class(scene, class, name)
            }
            None => None,
        };
        let Some((field_sig_id, raw_type)) = lookup else {
            continue;
        };
        let type_id = instantiate_field_type(scene, member, field_sig_id, raw_type);
        let score = field_candidate_score(type_id, any_type_id);
        if best.as_ref().map(|(best_score, _, _)| score < *best_score).unwrap_or(true) {
            best = Some((score, field_sig_id, type_id));
            if score == 0 {
                break;
            }
        }
    }
    (best.map(|(_, field_sig_id, type_id)| (field_sig_id, type_id, None)), primary)
}

fn resolve_primary_field_fallback(scene: &mut Scene, base_type: u32, dynamic: bool, name: &str, primary: &PrimaryClassInfo) -> Option<(i32, u32, Option<u32>)> {
    if let Some(resolved) = synthesize_dynamic_primary_field(scene, base_type, dynamic, name, primary) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_constructor_global_field(scene, &primary.class_name, name) {
        return Some(resolved);
    }
    if let Some(resolved) = resolve_sdk_candidate_field(scene, primary, name) {
        return Some(resolved);
    }
    resolve_default_class_export_field(scene, primary, name)
}

fn synthesize_dynamic_primary_field(scene: &mut Scene, base_type: u32, dynamic: bool, name: &str, primary: &PrimaryClassInfo) -> Option<(i32, u32, Option<u32>)> {
    if !dynamic {
        return None;
    }
    // TS maps a primitive receiver to its wrapper class and synthesizes a field for an
    // unresolved dynamic member (`str[Symbol.toStringTag]` -> `BigInt.%0`).
    let primitive_wrapper_base = matches!(
        scene.registry.type_canonicalizer.get_ref(base_type),
        Some(TypeData::Number | TypeData::String | TypeData::Boolean | TypeData::BigInt | TypeData::Literal { .. })
    );
    if !(primary.class_name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX)
        || primitive_wrapper_base
        || primary.category == crate::model::ark_class::class_category::OBJECT
        || primary.category == crate::model::ark_class::class_category::TYPE_LITERAL)
    {
        return None;
    }
    let signature = crate::model::ark_signature::FieldSignature::new_class(name, primary.class_sig_id, scene.registry.unknown_type_id(), false, primary.declaring_namespace_sig_id.map(|_| 0));
    let mut model = crate::model::ark_field::ArkField::new(primary.class_sig_id);
    model.set_signature(&mut scene.registry, &signature);
    Some((model.get_field_sig_id(), model.get_type_id(&scene.registry), None))
}

fn resolve_constructor_global_field(scene: &mut Scene, class_name: &str, name: &str) -> Option<(i32, u32, Option<u32>)> {
    let entries = scene.registry.sdk_global_map.get(&format!("{class_name}Constructor")).cloned()?;
    for entry in entries {
        let SdkGlobal::Class(class_id) = entry else {
            continue;
        };
        let Some(constructor) = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize).cloned() else {
            continue;
        };
        if let Some(resolved) = constructor
            .get_static_field_with_name(&mut scene.registry, name)
            .or_else(|| constructor.get_field_with_name(&mut scene.registry, name))
        {
            return Some((resolved.get_field_sig_id(), resolved.get_type_id(&scene.registry), None));
        }
    }
    None
}

fn resolve_sdk_candidate_field(scene: &mut Scene, primary: &PrimaryClassInfo, name: &str) -> Option<(i32, u32, Option<u32>)> {
    if primary.declaring_file_id <= 0 {
        return None;
    }
    let is_sdk = scene
        .registry
        .file_sig_canonicalizer
        .get_model(primary.declaring_file_id as usize)
        .map(|file| !file.is_project_file())
        .unwrap_or(false);
    if !is_sdk {
        return None;
    }
    let candidate_ids: Vec<crate::base::ids::ClassId> = match scene.class_ids_by_name(&primary.class_name) {
        Some(ids) => ids.to_vec(),
        None if scene.class_name_index.is_empty() => (0..scene.registry.class_sig_canonicalizer.size())
            .map(|id| crate::base::ids::ClassId::new(id as u32).expect("class id is valid"))
            .collect(),
        None => Vec::new(),
    };
    for id in candidate_ids {
        let Some(candidate) = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize).cloned() else {
            continue;
        };
        if candidate.get_class_sig_id() == primary.class_sig_id || candidate.get_name(&scene.registry) != primary.class_name {
            continue;
        }
        if let Some(resolved) = candidate.get_field_with_name(&mut scene.registry, name) {
            return Some((resolved.get_field_sig_id(), resolved.get_type_id(&scene.registry), None));
        }
    }
    None
}

fn resolve_default_class_export_field(scene: &mut Scene, primary: &PrimaryClassInfo, name: &str) -> Option<(i32, u32, Option<u32>)> {
    if primary.class_name != crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
        return None;
    }
    let file = scene.registry.file_sig_canonicalizer.get_model(primary.declaring_file_id.max(0) as usize).cloned()?;
    file.get_export_info(name)?;
    cache_default_class_local_export(scene, &file, name);
    let mut visited = std::collections::HashSet::new();
    let type_id = export_member_type_id(scene, &file, name, &mut visited).unwrap_or_else(|| scene.registry.unknown_type_id());
    let signature = crate::model::ark_signature::FieldSignature::new_class(name, primary.class_sig_id, type_id, true, None);
    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
    if field_sig_id > 0 || temp_field_sig_id.is_some() {
        Some((field_sig_id, type_id, temp_field_sig_id))
    } else {
        None
    }
}

fn builtin_constructor_class(scene: &Scene, class_name: &str) -> Option<ArkClass> {
    let constructor_name = format!("{class_name}Constructor");
    let SdkGlobal::Class(class_id) = crate::sdk::get_sdk_global(&scene.registry, &constructor_name)? else {
        return None;
    };
    scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned()
}

pub(in crate::inference) fn resolve_builtin_constructor_method(scene: &mut Scene, class_name: &str, method_name: &str) -> Option<(i32, u32)> {
    let class = builtin_constructor_class(scene, class_name)?;
    let method = class.get_static_method_with_name(&scene.registry, method_name)?;
    if !method.is_static() {
        return None;
    }
    let mut signature = method.get_signature(&scene.registry)?.clone();
    let return_type = signature.method_sub_signature.return_type_id;
    signature.declaring_class_sig_id = class.get_class_sig_id();
    signature.declaring_class_temp_sig_id = None;
    let (signature_id, _) = scene.registry.route_method_signature(&signature);
    Some((signature_id, return_type))
}
