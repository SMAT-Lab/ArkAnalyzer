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

//! ArkField bindings.

use arkanalyzer::Scene;
use napi_derive::napi;

use crate::convert::TypeDto;
use crate::convert::r#type::type_dto;
use crate::error::{guard, not_found};
use crate::shared::with_scene;
use crate::shared::{SharedScene, with_scene_ref};

fn locate_field(scene: &Scene, field_sig_id: i32) -> Option<arkanalyzer::ArkField> {
    for class_id in 0..scene.registry.class_sig_canonicalizer.size() {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id) else {
            continue;
        };
        if let Some(field) = class.get_fields(&scene.registry).into_iter().find(|field| field.get_field_sig_id() == field_sig_id) {
            return Some(field);
        }
    }
    None
}

#[napi]
pub struct NativeField {
    pub(crate) scene: SharedScene,
    pub(crate) id: i32,
}

#[napi]
impl NativeField {
    #[napi(getter)]
    pub fn id(&self) -> i32 {
        self.id
    }

    #[napi(getter)]
    pub fn name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.name", move || {
            with_scene_ref(&scene, |scene| {
                let field = scene
                    .registry
                    .field_sig_canonicalizer
                    .get(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("field not found: {id}")))?;
                Ok(field.field_name)
            })
        })
    }

    #[napi(js_name = "getComments")]
    pub fn get_comments(&self) -> napi::Result<Vec<crate::convert::metadata::CommentDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.getComments", move || {
            with_scene_ref(&scene, |scene| {
                let field = locate_field(scene, id).ok_or_else(|| not_found(format!("field not found: {id}")))?;
                Ok(crate::convert::metadata::comment_dtos(&field.get_comments()))
            })
        })
    }

    #[napi(js_name = "getType")]
    pub fn get_type(&self) -> napi::Result<TypeDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.getType", move || {
            with_scene_ref(&scene, |scene| {
                let field = scene
                    .registry
                    .field_sig_canonicalizer
                    .get(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("field not found: {id}")))?;
                Ok(type_dto(scene, field.type_id))
            })
        })
    }

    #[napi(js_name = "getCategory")]
    pub fn get_category(&self) -> napi::Result<u32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.getCategory", move || {
            with_scene_ref(&scene, |scene| Ok(locate_field(scene, id).map(|field| field.get_category()).unwrap_or(0)))
        })
    }

    #[napi(js_name = "isStatic")]
    pub fn is_static(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.isStatic", move || {
            with_scene_ref(&scene, |scene| {
                let field = scene
                    .registry
                    .field_sig_canonicalizer
                    .get(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("field not found: {id}")))?;
                Ok(field.static_flag)
            })
        })
    }

    #[napi(js_name = "getModifiers")]
    pub fn get_modifiers(&self) -> napi::Result<u32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.getModifiers", move || {
            with_scene_ref(&scene, |scene| Ok(locate_field(scene, id).map(|field| field.get_modifiers()).unwrap_or(0)))
        })
    }

    #[napi(js_name = "getSignatureText")]
    pub fn get_signature_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.getSignatureText", move || {
            with_scene_ref(&scene, |scene| {
                let field = scene
                    .registry
                    .field_sig_canonicalizer
                    .get(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("field not found: {id}")))?;
                Ok(field.to_string_repr(&scene.registry))
            })
        })
    }
}

#[napi]
impl NativeField {
    #[napi(js_name = "getInitializerJson")]
    pub fn get_initializer_json(&self) -> napi::Result<Option<String>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("field.getInitializerJson", move || with_scene(&scene, |scene| Ok(arkanalyzer::field_initializer_json(scene, id))))
    }
}
