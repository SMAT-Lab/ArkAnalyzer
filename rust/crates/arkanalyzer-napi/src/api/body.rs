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

//! ArkBody bindings.

use napi_derive::napi;

use crate::error::{guard, not_found};
use crate::shared::{SharedScene, with_scene_ref};

#[napi]
pub struct NativeBody {
    pub(crate) scene: SharedScene,
    pub(crate) method_id: u32,
}

#[napi]
impl NativeBody {
    #[napi(js_name = "getLocals")]
    pub fn get_locals(&self) -> napi::Result<Vec<crate::api::ir::NativeValue>> {
        let scene_handle = self.scene.clone();
        let method_id = self.method_id;
        guard("body.getLocals", move || {
            with_scene_ref(&scene_handle, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(method_id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {method_id}")))?;
                let body = method.get_body().ok_or_else(|| not_found(format!("method has no body: {method_id}")))?;
                Ok(body
                    .get_locals()
                    .values()
                    .map(|&value_id| crate::api::ir::NativeValue {
                        scene: scene_handle.clone(),
                        id: value_id,
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getLocalNames")]
    pub fn get_local_names(&self) -> napi::Result<Vec<String>> {
        let scene = self.scene.clone();
        let method_id = self.method_id;
        guard("body.getLocalNames", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(method_id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {method_id}")))?;
                let body = method.get_body().ok_or_else(|| not_found(format!("method has no body: {method_id}")))?;
                Ok(body.get_locals().keys(&scene.ir_arena.strings).map(str::to_string).collect())
            })
        })
    }

    #[napi(js_name = "getCfg")]
    pub fn get_cfg(&self) -> napi::Result<Option<crate::api::cfg::NativeCfg>> {
        let scene_handle = self.scene.clone();
        let method_id = self.method_id;
        guard("body.getCfg", move || {
            with_scene_ref(&scene_handle, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(method_id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {method_id}")))?;
                Ok(method
                    .get_body()
                    .and_then(|body| body.get_cfg())
                    .map(|cfg_id| crate::api::cfg::NativeCfg { scene: scene_handle.clone(), cfg_id }))
            })
        })
    }

    #[napi(js_name = "getUsedGlobals")]
    pub fn get_used_globals(&self) -> napi::Result<Vec<String>> {
        let scene = self.scene.clone();
        let method_id = self.method_id;
        guard("body.getUsedGlobals", move || {
            with_scene_ref(&scene, |scene| {
                let method = scene
                    .registry
                    .method_sig_canonicalizer
                    .get_model(method_id as usize)
                    .ok_or_else(|| not_found(format!("method not found: {method_id}")))?;
                let body = method.get_body().ok_or_else(|| not_found(format!("method has no body: {method_id}")))?;
                Ok(body
                    .used_globals
                    .as_ref()
                    .map(|globals| globals.keys().map(|name| name.as_str().to_string()).collect())
                    .unwrap_or_default())
            })
        })
    }
}
