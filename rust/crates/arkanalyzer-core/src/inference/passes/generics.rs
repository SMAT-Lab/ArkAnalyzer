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

use super::super::types::generics::GenericMethodUpdate;
use super::super::types::resolve::resolve_unclear_type_at;
use crate::base::ir::ValueData;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::scene::Scene;

pub(in crate::inference) fn resolve_generic_constraints(scene: &mut Scene) {
    let mut method_updates: Vec<GenericMethodUpdate> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let scope_file = scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id.max(0) as usize)
            .map(|class| class.declaring_file_sig_id);
        let mut parameter_updates = Vec::new();
        for (index, parameter) in signature.method_sub_signature.parameters.iter().enumerate() {
            if let Some(new_type) = resolve_generic_in_type(scene, parameter.type_id, 0, scope_file) {
                parameter_updates.push((index, new_type));
            }
        }
        let return_update = resolve_generic_in_type(scene, signature.method_sub_signature.return_type_id, 0, scope_file);
        if !parameter_updates.is_empty() || return_update.is_some() {
            method_updates.push((id, parameter_updates, return_update));
        }
    }
    let mut generic_updates: Vec<(usize, Vec<u32>)> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(model) = scene.registry.method_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        let scope_file = scene
            .registry
            .method_sig_canonicalizer
            .get(id)
            .and_then(|signature| scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id.max(0) as usize))
            .map(|class| class.declaring_file_sig_id);
        let Some(generic_ids) = model.generic_type_ids.as_deref().cloned() else {
            continue;
        };
        let mut changed = false;
        let mut resolved = Vec::with_capacity(generic_ids.len());
        for generic_id in generic_ids {
            match resolve_generic_in_type(scene, generic_id, 0, scope_file) {
                Some(new_id) => {
                    changed = true;
                    resolved.push(new_id);
                }
                None => resolved.push(generic_id),
            }
        }
        if changed {
            generic_updates.push((id, resolved));
        }
    }
    for (id, resolved) in generic_updates {
        if let Some(model) = scene.registry.method_sig_canonicalizer.get_model_mut(id) {
            model.set_generic_type_ids(Some(resolved));
        }
    }
    // Class type parameters (constraints and defaults) are resolved here too, e.g.
    // TransitionEffect's `<Type extends keyof TransitionEffects = keyof TransitionEffects>`.
    let mut class_generic_updates: Vec<(usize, Vec<u32>)> = Vec::new();
    for id in 0..scene.registry.class_sig_canonicalizer.size() {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        let Some(generic_ids) = class.get_generic_type_ids().map(|ids| ids.to_vec()) else {
            continue;
        };
        let scope_file = Some(class.get_declaring_file_id());
        let mut changed = false;
        let mut resolved = Vec::with_capacity(generic_ids.len());
        for generic_id in generic_ids {
            match resolve_generic_in_type(scene, generic_id, 0, scope_file) {
                Some(new_id) => {
                    changed = true;
                    resolved.push(new_id);
                }
                None => resolved.push(generic_id),
            }
        }
        if changed {
            class_generic_updates.push((id, resolved));
        }
    }
    for (id, resolved) in class_generic_updates {
        if let Some(class) = scene.registry.class_sig_canonicalizer.get_model_mut(id) {
            class.set_generic_type_ids(Some(resolved));
        }
    }
    for (id, parameter_updates, return_update) in method_updates {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) else {
            continue;
        };
        for (index, type_id) in parameter_updates {
            if let Some(parameter) = signature.method_sub_signature.parameters.get_mut(index) {
                parameter.type_id = type_id;
            }
        }
        if let Some(type_id) = return_update {
            signature.method_sub_signature.return_type_id = type_id;
        }
    }
}

fn resolve_generic_in_type(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>) -> Option<u32> {
    if depth > 5 {
        return None;
    }
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Generic {
            name,
            default_type_id,
            constraint_id,
            index,
        } => {
            let resolve_slot = |scene: &mut Scene, slot: Option<u32>| -> Option<u32> {
                let slot = slot?;
                if is_unclear(slot) {
                    resolve_unclear_type_at(scene, slot, 0, scope_file)
                } else {
                    resolve_generic_in_type(scene, slot, depth + 1, scope_file).or_else(|| resolve_unclear_type_at(scene, slot, 0, scope_file))
                }
            };
            let new_default = resolve_slot(scene, default_type_id);
            let new_constraint = resolve_slot(scene, constraint_id);
            if new_default.is_none() && new_constraint.is_none() {
                return None;
            }
            Some(scene.registry.generic_type_id(&name, new_default.or(default_type_id), new_constraint.or(constraint_id), index))
        }
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => {
            let reals = real_generic_type_ids?;
            let mut changed = false;
            let mut resolved = Vec::with_capacity(reals.len());
            for real in reals {
                match resolve_generic_in_type(scene, real, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(real),
                }
            }
            if !changed {
                return None;
            }
            let signature = if class_sig_id > 0 {
                scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)?
            } else {
                scene.registry.temp_class_sig_canonicalizer.get(temp_sig_id? as usize)?
            };
            Some(scene.registry.class_type_id(&signature, Some(resolved)))
        }
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => resolve_generic_in_type(scene, base_type_id, depth + 1, scope_file).map(|new_base| scene.registry.array_type_id(new_base, dimension, readonly_flag)),
        TypeData::Union { type_ids, curr_type_id } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for id in type_ids {
                match resolve_generic_in_type(scene, id, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(id),
                }
            }
            changed.then(|| scene.registry.union_type_id(&resolved, curr_type_id))
        }
        TypeData::Intersection { type_ids } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for id in type_ids {
                match resolve_generic_in_type(scene, id, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(id),
                }
            }
            changed.then(|| scene.registry.intersection_type_id(&resolved))
        }
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            real_generic_type_ids,
        } => resolve_generic_in_type(scene, original_type_id, depth + 1, scope_file)
            .map(|new_original| scene.registry.alias_type_id(method_sig_id, &alias_name, new_original, generic_type_ids, real_generic_type_ids)),
        _ => None,
    }
}

/// TS `inferLocal` resolves an `UnclearReferenceType` local through
/// `inferTypeIDByName`, whose last tier is `arkClass.getGenericTypeIDWithName`:
/// a body local whose declared type is a bare class/method type-parameter name
/// (`as T` -> Local %2: UnclearReferenceType "T") becomes that GenericType.
pub(in crate::inference) fn resolve_class_generic_locals(scene: &mut Scene) {
    let mut updates: Vec<(u32, u32)> = Vec::new();
    let method_count = scene.registry.method_sig_canonicalizer.size();
    for id in 0..method_count {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(class) = method.get_declaring_ark_class(&scene.registry) else {
            continue;
        };
        let mut names: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        for generic_id in [class.generic_type_ids.as_deref(), method.generic_type_ids.as_deref()].into_iter().flatten().flatten().copied() {
            if let Some(TypeData::Generic { name, .. }) = scene.registry.type_canonicalizer.get_ref(generic_id) {
                names.entry(name.clone()).or_insert(generic_id);
            }
        }
        if names.is_empty() {
            continue;
        }
        for &local_id in body.get_locals().values() {
            let Some(ValueData::Local(local)) = scene.ir_arena.values.get(local_id as usize) else {
                continue;
            };
            let Some(TypeData::UnclearReference { name, real_generic_type_ids: None }) = scene.registry.type_canonicalizer.get_ref(local.type_id) else {
                continue;
            };
            if let Some(&generic_id) = names.get(name.as_str()) {
                updates.push((local_id, generic_id));
            }
        }
    }
    for (value_id, type_id) in updates {
        if let Some(ValueData::Local(local)) = scene.ir_arena.values.get_mut(value_id as usize) {
            local.type_id = type_id;
        }
    }
}
