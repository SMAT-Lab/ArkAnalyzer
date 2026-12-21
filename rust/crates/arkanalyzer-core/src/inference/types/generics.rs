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

use super::super::lookup::find_class_by_name;
use super::super::lookup::find_class_in_inference_scope;
use super::alias::resolve_alias_reference;
use super::resolve::find_class_in_file;
use super::resolve::find_imported_class;
use crate::base::r#type::TypeData;
use crate::model::ark_class::ArkClass;
use crate::registry::SdkGlobal;
use crate::scene::Scene;

pub(in crate::inference) type GenericMethodUpdate = (usize, Vec<(usize, u32)>, Option<u32>);

pub(in crate::inference) fn pad_real_generic_type_ids(scene: &mut Scene, class: &ArkClass, real_generic_type_ids: Option<Vec<u32>>) -> Option<Vec<u32>> {
    let Some(generic_ids) = class.get_generic_type_ids().map(|ids| ids.to_vec()) else {
        return real_generic_type_ids;
    };
    if generic_ids.is_empty() {
        return real_generic_type_ids;
    }
    // TS also pads a bare class reference (no type arguments) with the class's type
    // parameter defaults / the parameter itself, e.g. `appear: TransitionEffect`.
    let mut reals = real_generic_type_ids.unwrap_or_default();
    for &generic_id in generic_ids.get(reals.len()..).unwrap_or_default() {
        let default_type_id = match scene.registry.type_canonicalizer.get(generic_id) {
            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or_else(|| scene.registry.unknown_type_id()),
            _ => scene.registry.unknown_type_id(),
        };
        reals.push(default_type_id);
    }
    Some(reals)
}

/// Padded type-parameter defaults were interned while building the declaring file; TS
/// evolves them in that class's own scope (`ErrorCallback<T = BusinessError>` in
/// @ohos.base.d.ts). Only same-file/imported/SDK classes are probed here: unlike the
/// general type path, no global namespace scan is allowed, because an explicit argument
/// written in the caller's file (`image.PixelMap`) must not resolve through another file.
pub(in crate::inference) fn resolve_padded_default_in_declaring_file(scene: &mut Scene, type_id: u32, declaring_file: i32) -> Option<u32> {
    let (name, generic_ids) = match scene.registry.type_canonicalizer.get_ref(type_id) {
        Some(TypeData::UnclearReference { name, real_generic_type_ids }) => (name.clone(), real_generic_type_ids.clone()),
        _ => return None,
    };
    let class = find_class_in_file(scene, declaring_file, &name)
        .or_else(|| find_imported_class(scene, declaring_file, &name))
        .or_else(|| match crate::sdk::get_sdk_global(&scene.registry, &name) {
            Some(SdkGlobal::Class(class_id)) => scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned(),
            _ => None,
        })?;
    let reals = pad_real_generic_type_ids(scene, &class, generic_ids);
    let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
    Some(scene.registry.class_type_id(&signature, reals))
}

fn class_generic_names(scene: &Scene, class_sig_id: i32) -> Vec<String> {
    if class_sig_id < 0 {
        return Vec::new();
    }
    let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_sig_id as usize) else {
        return Vec::new();
    };
    class
        .generic_type_ids
        .as_ref()
        .map(|ids| {
            ids.iter()
                .filter_map(|id| match scene.registry.type_canonicalizer.get(*id) {
                    Some(TypeData::Generic { name, .. }) => Some(name.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn receiver_generic_args(scene: &mut Scene, base_type: u32) -> Vec<u32> {
    match scene.registry.type_canonicalizer.get(base_type) {
        Some(TypeData::Array { base_type_id, dimension, .. }) => {
            let element = if dimension > 1 {
                scene.registry.array_type_id(base_type_id, dimension - 1, None)
            } else {
                base_type_id
            };
            vec![element]
        }
        Some(TypeData::Class {
            real_generic_type_ids: Some(args), ..
        }) => args,
        Some(TypeData::UnclearReference {
            real_generic_type_ids: Some(args), ..
        }) => args,
        _ => Vec::new(),
    }
}

pub(in crate::inference) fn substitute_type(scene: &mut Scene, map: &std::collections::HashMap<String, u32>, type_id: u32) -> u32 {
    match scene.registry.type_canonicalizer.get(type_id) {
        // TS replaceTypeWithReal: `realTypes?.[index] ?? type.getDefaultType() ?? type.getConstraint()`.
        // A nested formal generic that the receiver's argument list does not cover falls
        // back to its declared default (e.g. Iterator.next's `TReturn = any`).
        Some(TypeData::Generic {
            name, default_type_id, constraint_id, ..
        }) => map.get(&name).copied().or(default_type_id).or(constraint_id).unwrap_or(type_id),
        Some(TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        }) => {
            let base = substitute_type(scene, map, base_type_id);
            if base == base_type_id {
                type_id
            } else {
                scene.registry.array_type_id(base, dimension, readonly_flag)
            }
        }
        Some(TypeData::Union { type_ids, curr_type_id }) => {
            let substituted: Vec<u32> = type_ids.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == type_ids {
                type_id
            } else {
                scene.registry.union_type_id(&substituted, curr_type_id)
            }
        }
        Some(TypeData::Intersection { type_ids }) => {
            let substituted: Vec<u32> = type_ids.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == type_ids { type_id } else { scene.registry.intersection_type_id(&substituted) }
        }
        Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids: Some(args),
            ..
        }) => {
            let substituted: Vec<u32> = args.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == args {
                return type_id;
            }
            if class_sig_id > 0 {
                if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize) {
                    return scene.registry.class_type_id(&signature, Some(substituted));
                }
            }
            if let Some(temp) = temp_sig_id {
                if let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp as usize) {
                    return scene.registry.class_type_id(&signature, Some(substituted));
                }
            }
            type_id
        }
        Some(TypeData::UnclearReference {
            name,
            real_generic_type_ids: Some(args),
        }) => {
            let substituted: Vec<u32> = args.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == args {
                return type_id;
            }
            if let Some(class) = find_class_in_inference_scope(scene, &name).or_else(|| find_class_by_name(scene, &name)) {
                if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
                    return scene.registry.class_type_id(&signature, Some(substituted));
                }
            }
            if let Some(alias_id) = scene.type_alias_id(&name) {
                // TS's generic replacement runs on an already-resolved alias type and keeps
                // its wrapper (`IteratorResult<T, TReturn>` -> AliasType with a substituted
                // original union and real generic arguments), not the flattened original.
                if let Some(resolved) = resolve_alias_reference(scene, alias_id.get(), Some(substituted.clone())) {
                    return resolved;
                }
            }
            scene.registry.unclear_reference_type_id(&name, Some(substituted))
        }
        Some(TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            real_generic_type_ids,
        }) => {
            // TS replaceRecursiveType keeps the alias wrapper when substituting generics:
            // the original type is replaced recursively and the alias' real generic
            // arguments are substituted, so `IteratorResult<T, TReturn>` stays an
            // AliasType whose originalType is the re-interned union.
            let substituted_original = substitute_type(scene, map, original_type_id);
            let substituted_reals: Option<Vec<u32>> = real_generic_type_ids.as_ref().map(|ids| ids.iter().map(|&id| substitute_type(scene, map, id)).collect());
            let original_changed = substituted_original != original_type_id;
            let reals_changed = match (&real_generic_type_ids, &substituted_reals) {
                (Some(before), Some(after)) => before != after,
                _ => false,
            };
            if !original_changed && !reals_changed {
                return type_id;
            }
            match substituted_reals {
                Some(reals) if !reals.is_empty() => scene.registry.alias_type_id(method_sig_id, &alias_name, substituted_original, generic_type_ids, Some(reals)),
                _ => type_id,
            }
        }
        _ => type_id,
    }
}

pub(in crate::inference) fn specialize_return_type(scene: &mut Scene, base_type: u32, method_sig_id: i32, return_type: u32) -> u32 {
    if method_sig_id < 0 {
        return return_type;
    }
    let Some(declaring_class_sig_id) = scene
        .registry
        .method_sig_canonicalizer
        .get_ref(method_sig_id as usize)
        .map(|signature| signature.declaring_class_sig_id)
    else {
        return return_type;
    };
    let names = class_generic_names(scene, declaring_class_sig_id);
    if names.is_empty() {
        return return_type;
    }
    let defaults: Vec<Option<u32>> = {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(declaring_class_sig_id.max(0) as usize) else {
            return return_type;
        };
        class
            .generic_type_ids
            .as_ref()
            .map(|ids| {
                ids.iter()
                    .map(|id| match scene.registry.type_canonicalizer.get(*id) {
                        Some(TypeData::Generic { default_type_id, .. }) => default_type_id,
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let args = receiver_generic_args(scene, base_type);
    if args.is_empty() {
        return return_type;
    }
    let mut map = std::collections::HashMap::new();
    for (index, name) in names.iter().enumerate() {
        let arg = args
            .get(index)
            .copied()
            .unwrap_or_else(|| defaults.get(index).copied().flatten().unwrap_or_else(|| scene.registry.unknown_type_id()));
        map.insert(name.clone(), arg);
    }
    substitute_type(scene, &map, return_type)
}
