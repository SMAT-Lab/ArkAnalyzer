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

//! ArkClass bindings.

use napi_derive::napi;

use crate::convert::PositionDto;
use crate::convert::position::full_position_to_dto;
use crate::error::{guard, not_found};
use crate::shared::{SharedScene, with_scene, with_scene_ref};
use arkanalyzer_core::scene::Scene;

#[napi]
pub struct NativeClass {
    pub(crate) scene: SharedScene,
    pub(crate) id: i32,
}

#[napi(object)]
pub struct DecoratorDto {
    pub kind: String,
}

#[napi]
impl NativeClass {
    #[napi(getter)]
    pub fn id(&self) -> i32 {
        self.id
    }

    #[napi(getter)]
    pub fn name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.name", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_name(&scene.registry))
            })
        })
    }

    #[napi(js_name = "getComments")]
    pub fn get_comments(&self) -> napi::Result<Vec<crate::convert::metadata::CommentDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getComments", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(crate::convert::metadata::comment_dtos(&class.get_comments()))
            })
        })
    }

    #[napi(js_name = "getCategory")]
    pub fn get_category(&self) -> napi::Result<u32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getCategory", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_category())
            })
        })
    }

    #[napi(js_name = "getModifiers")]
    pub fn get_modifiers(&self) -> napi::Result<u32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getModifiers", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_modifiers())
            })
        })
    }

    #[napi(js_name = "getDecorators")]
    pub fn get_decorators(&self) -> napi::Result<Vec<DecoratorDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getDecorators", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class
                    .get_decorators()
                    .iter()
                    .map(|decorator| DecoratorDto {
                        kind: decorator.get_kind().to_string(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "isDefaultArkClass")]
    pub fn is_default_ark_class(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.isDefaultArkClass", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.is_default_ark_class(&scene.registry))
            })
        })
    }

    #[napi(js_name = "getSuperClassName")]
    pub fn get_super_class_name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getSuperClassName", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_super_class_name())
            })
        })
    }

    #[napi(js_name = "getImplementedInterfaceNames")]
    pub fn get_implemented_interface_names(&self) -> napi::Result<Vec<String>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getImplementedInterfaceNames", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_implemented_interface_names())
            })
        })
    }

    #[napi(js_name = "getSignatureText")]
    pub fn get_signature_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getSignatureText", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_signature(&scene.registry).to_string_repr(&scene.registry))
            })
        })
    }

    #[napi(js_name = "getPosition")]
    pub fn get_position(&self) -> napi::Result<PositionDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("class.getPosition", move || {
            with_scene_ref(&scene, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(full_position_to_dto(class.get_origin_full_position().as_ref()))
            })
        })
    }

    #[napi(js_name = "getFields")]
    pub fn get_fields(&self) -> napi::Result<Vec<crate::api::field::NativeField>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("class.getFields", move || {
            with_scene_ref(&scene_handle, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class
                    .get_fields(&scene.registry)
                    .iter()
                    .map(|field| crate::api::field::NativeField {
                        scene: scene_handle.clone(),
                        id: field.get_field_sig_id(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getMethods")]
    pub fn get_methods(&self) -> napi::Result<Vec<crate::api::method::NativeMethod>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("class.getMethods", move || with_scene_ref(&scene_handle, |scene| class_methods(scene, id, &scene_handle)))
    }

    #[napi(js_name = "getFieldWithName")]
    pub fn get_field_with_name(&self, name: String) -> napi::Result<Option<crate::api::field::NativeField>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("class.getFieldWithName", move || {
            with_scene(&scene_handle, |scene| {
                let class = scene
                    .registry
                    .class_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .cloned()
                    .ok_or_else(|| not_found(format!("class not found: {id}")))?;
                Ok(class.get_field_with_name(&mut scene.registry, &name).map(|field| crate::api::field::NativeField {
                    scene: scene_handle.clone(),
                    id: field.get_field_sig_id(),
                }))
            })
        })
    }

    #[napi(js_name = "getMethodWithName")]
    pub fn get_method_with_name(&self, name: String) -> napi::Result<Option<crate::api::method::NativeMethod>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("class.getMethodWithName", move || {
            with_scene_ref(&scene_handle, |scene| class_method_with_name(scene, id, &name, &scene_handle))
        })
    }
}

fn class_methods(scene: &Scene, id: i32, scene_handle: &SharedScene) -> napi::Result<Vec<crate::api::method::NativeMethod>> {
    let class = scene
        .registry
        .class_sig_canonicalizer
        .get_model(id.max(0) as usize)
        .ok_or_else(|| not_found(format!("class not found: {id}")))?;
    Ok(class
        .get_methods(&scene.registry, true)
        .iter()
        .filter_map(|method| {
            method.get_method_sig_id().map(|method_id| crate::api::method::NativeMethod {
                scene: scene_handle.clone(),
                id: method_id,
            })
        })
        .collect())
}

fn class_method_with_name(scene: &Scene, id: i32, name: &str, scene_handle: &SharedScene) -> napi::Result<Option<crate::api::method::NativeMethod>> {
    let class = scene
        .registry
        .class_sig_canonicalizer
        .get_model(id.max(0) as usize)
        .ok_or_else(|| not_found(format!("class not found: {id}")))?;
    let method = class.get_method_with_name(&scene.registry, name).or_else(|| class.get_static_method_with_name(&scene.registry, name));
    Ok(method.and_then(|method| {
        method.get_method_sig_id().map(|method_id| crate::api::method::NativeMethod {
            scene: scene_handle.clone(),
            id: method_id,
        })
    }))
}
