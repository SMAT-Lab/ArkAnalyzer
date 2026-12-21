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

//! ArkNamespace bindings.

use napi_derive::napi;

use crate::convert::source::{ExportDto, export_dto};
use crate::error::{guard, not_found};
use crate::shared::{SharedScene, with_scene_ref};

#[napi]
pub struct NativeNamespace {
    pub(crate) scene: SharedScene,
    pub(crate) id: i32,
}

#[napi]
impl NativeNamespace {
    #[napi(getter)]
    pub fn id(&self) -> i32 {
        self.id
    }

    #[napi(getter)]
    pub fn name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("namespace.name", move || {
            with_scene_ref(&scene, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace.get_name(&scene.registry))
            })
        })
    }

    #[napi(js_name = "getClasses")]
    pub fn get_classes(&self) -> napi::Result<Vec<crate::api::class::NativeClass>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("namespace.getClasses", move || {
            with_scene_ref(&scene_handle, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace
                    .get_classes(&scene.registry)
                    .iter()
                    .map(|class| crate::api::class::NativeClass {
                        scene: scene_handle.clone(),
                        id: class.get_class_sig_id(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getComments")]
    pub fn get_comments(&self) -> napi::Result<Vec<crate::convert::metadata::CommentDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("namespace.getComments", move || {
            with_scene_ref(&scene, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(crate::convert::metadata::comment_dtos(&namespace.get_comments()))
            })
        })
    }

    #[napi(js_name = "getNamespaces")]
    pub fn get_namespaces(&self) -> napi::Result<Vec<NativeNamespace>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("namespace.getNamespaces", move || {
            with_scene_ref(&scene_handle, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace
                    .get_namespaces(&scene.registry)
                    .iter()
                    .map(|child| NativeNamespace {
                        scene: scene_handle.clone(),
                        id: child.get_namespace_sig_id(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getDefaultClass")]
    pub fn get_default_class(&self) -> napi::Result<Option<crate::api::class::NativeClass>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("namespace.getDefaultClass", move || {
            with_scene_ref(&scene_handle, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace.get_default_class(&scene.registry).map(|class| crate::api::class::NativeClass {
                    scene: scene_handle.clone(),
                    id: class.get_class_sig_id(),
                }))
            })
        })
    }

    #[napi(js_name = "getExports")]
    pub fn get_exports(&self) -> napi::Result<Vec<ExportDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("namespace.getExports", move || {
            with_scene_ref(&scene, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace.get_export_infos().iter().map(|info| export_dto(info, &scene.registry)).collect())
            })
        })
    }

    #[napi(js_name = "getModifiers")]
    pub fn get_modifiers(&self) -> napi::Result<u32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("namespace.getModifiers", move || {
            with_scene_ref(&scene, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace.get_modifiers())
            })
        })
    }

    #[napi(js_name = "getOriginFullPositions")]
    pub fn get_origin_full_positions(&self) -> napi::Result<Vec<crate::convert::position::PositionDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("namespace.getOriginFullPositions", move || {
            with_scene_ref(&scene, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace.origin_full_positions.iter().map(crate::convert::position::position_to_dto).collect())
            })
        })
    }

    #[napi(js_name = "getSignatureText")]
    pub fn get_signature_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("namespace.getSignatureText", move || {
            with_scene_ref(&scene, |scene| {
                let namespace = scene
                    .registry
                    .namespace_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("namespace not found: {id}")))?;
                Ok(namespace.get_signature(&scene.registry).to_string_repr(&scene.registry))
            })
        })
    }
}
