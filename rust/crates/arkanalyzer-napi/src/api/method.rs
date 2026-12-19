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

//! ArkMethod bindings.

use napi_derive::napi;

use crate::convert::PositionDto;
use crate::convert::position::full_position_to_dto;
use crate::convert::signature::{ParameterDto, SignatureDto, method_signature_dto};
use crate::error::{guard, not_found};
use crate::shared::{SharedScene, with_scene, with_scene_ref};

#[napi]
pub struct NativeMethod {
    pub(crate) scene: SharedScene,
    pub(crate) id: u32,
}

#[napi]
impl NativeMethod {
    #[napi(getter)]
    pub fn id(&self) -> u32 {
        self.id
    }

    #[napi(getter)]
    pub fn name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.name", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.get_name(&scene.registry))
            })
        })
    }

    #[napi(js_name = "getComments")]
    pub fn get_comments(&self) -> napi::Result<Vec<crate::convert::metadata::CommentDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getComments", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(crate::convert::metadata::comment_dtos(&method.get_comments()))
            })
        })
    }

    #[napi(js_name = "getJsDoc")]
    pub fn get_js_doc(&self) -> napi::Result<Vec<crate::convert::metadata::JsDocDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getJsDoc", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(crate::convert::metadata::jsdoc_dtos(&method.get_jsdoc()))
            })
        })
    }

    #[napi(js_name = "getSignature")]
    pub fn get_signature(&self) -> napi::Result<SignatureDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getSignature", move || {
            with_scene_ref(&scene, |scene| {
                let signature = scene.registry.method_sig_canonicalizer.get(id as usize).ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method_signature_dto(scene, &signature))
            })
        })
    }

    #[napi(js_name = "getSignatureText")]
    pub fn get_signature_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getSignatureText", move || {
            with_scene_ref(&scene, |scene| {
                let signature = scene.registry.method_sig_canonicalizer.get(id as usize).ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(signature.to_string_repr(&scene.registry))
            })
        })
    }

    #[napi(js_name = "getParameters")]
    pub fn get_parameters(&self) -> napi::Result<Vec<ParameterDto>> {
        Ok(self.get_signature()?.parameters)
    }

    #[napi(js_name = "getReturnType")]
    pub fn get_return_type(&self) -> napi::Result<crate::convert::TypeDto> {
        Ok(self.get_signature()?.return_type)
    }

    #[napi(js_name = "getModifiers")]
    pub fn get_modifiers(&self) -> napi::Result<u32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getModifiers", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.get_modifiers())
            })
        })
    }

    #[napi(js_name = "isStatic")]
    pub fn is_static(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.isStatic", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.is_static())
            })
        })
    }

    #[napi(js_name = "isGenerated")]
    pub fn is_generated(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.isGenerated", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.is_generated())
            })
        })
    }

    #[napi(js_name = "hasBody")]
    pub fn has_body(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.hasBody", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.get_body().is_some())
            })
        })
    }

    #[napi(js_name = "getPosition")]
    pub fn get_position(&self) -> napi::Result<PositionDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getPosition", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(full_position_to_dto(method.get_impl_origin_full_position().as_ref()))
            })
        })
    }

    #[napi(js_name = "getDeclareSignatures")]
    pub fn get_declare_signatures(&self) -> napi::Result<Vec<SignatureDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getDeclareSignatures", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(declare_signatures(scene, method))
            })
        })
    }

    #[napi(js_name = "getDeclareOriginFullPositions")]
    pub fn get_declare_origin_full_positions(&self) -> napi::Result<Vec<crate::convert::position::PositionDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getDeclareOriginFullPositions", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                let positions: Vec<crate::convert::position::PositionDto> = method
                    .get_declare_origin_full_positions()
                    .map(|positions| positions.iter().map(crate::convert::position::position_to_dto).collect())
                    .or_else(|| method.get_impl_origin_full_position().map(|position| vec![crate::convert::position::position_to_dto(&position)]))
                    .unwrap_or_default();
                Ok(positions)
            })
        })
    }

    #[napi(js_name = "getBody")]
    pub fn get_body(&self) -> napi::Result<Option<crate::api::body::NativeBody>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("method.getBody", move || {
            with_scene_ref(&scene_handle, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.get_body().is_some().then(|| crate::api::body::NativeBody {
                    scene: scene_handle.clone(),
                    method_id: id,
                }))
            })
        })
    }

    #[napi(js_name = "getCfg")]
    pub fn get_cfg(&self) -> napi::Result<Option<crate::api::cfg::NativeCfg>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("method.getCfg", move || {
            with_scene_ref(&scene_handle, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(method.get_cfg_id().map(|cfg_id| crate::api::cfg::NativeCfg { scene: scene_handle.clone(), cfg_id }))
            })
        })
    }

    #[napi(js_name = "getLocalDtos")]
    pub fn get_local_dtos(&self) -> napi::Result<Vec<crate::api::ir::ValueDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("method.getLocalDtos", move || {
            with_scene(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                let locals = method.get_body().map(|body| body.get_locals().values().copied().collect::<Vec<u32>>()).unwrap_or_default();
                Ok(locals.into_iter().map(|value_id| crate::api::ir::value_dto(scene, value_id)).collect())
            })
        })
    }

    #[napi(js_name = "getLocals")]
    pub fn get_locals(&self) -> napi::Result<Vec<crate::api::ir::NativeValue>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("method.getLocals", move || {
            with_scene_ref(&scene_handle, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {id}")))?;
                Ok(local_dtos(&scene_handle, method))
            })
        })
    }
}

fn declare_signatures(scene: &arkanalyzer::Scene, method: &arkanalyzer_core::model::ark_method::ArkMethod) -> Vec<SignatureDto> {
    let mut signatures: Vec<SignatureDto> = method
        .get_declare_sig_ids()
        .unwrap_or_default()
        .iter()
        .filter_map(|&declare_id| scene.registry.method_sig_canonicalizer.get(declare_id as usize))
        .map(|signature| method_signature_dto(scene, &signature))
        .collect();
    if signatures.is_empty() {
        signatures.extend(method.get_signature(&scene.registry).map(|signature| method_signature_dto(scene, signature)));
    }
    signatures
}

fn local_dtos(scene_handle: &SharedScene, method: &arkanalyzer_core::model::ark_method::ArkMethod) -> Vec<crate::api::ir::NativeValue> {
    let Some(body) = method.get_body() else {
        return Vec::new();
    };
    body.get_locals()
        .values()
        .map(|&value_id| crate::api::ir::NativeValue {
            scene: scene_handle.clone(),
            id: value_id,
        })
        .collect()
}
