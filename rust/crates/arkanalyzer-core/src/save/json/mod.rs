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

mod extras;
mod model;
mod signatures;
mod value;

use crate::model::ark_file::ArkFile;
use crate::scene::Scene;
use model::serialize_file;
use serde_json::Map;
use serde_json::Value;

pub use extras::{StmtPositionEntry, field_initializer_json, file_jsdoc_json, file_stmt_positions};
pub use signatures::method_signature_json;

#[doc(alias = "dumpFileToJson")]
pub fn dump_file_to_json(scene: &mut Scene, file: &ArkFile) -> String {
    let string_type_id = scene.registry.string_type_id();
    dump_file_to_json_with(scene, file, string_type_id)
}

/// JSON dump that takes a read-only scene; the caller supplies the precomputed string type id.
#[doc(alias = "dumpFileToJsonWith")]
pub fn dump_file_to_json_with(scene: &Scene, file: &ArkFile, string_type_id: u32) -> String {
    let value = serialize_file(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, file);
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

#[doc(alias = "dumpSceneToJson")]
pub fn dump_scene_to_json(scene: &mut Scene) -> String {
    let string_type_id = scene.registry.string_type_id();
    let files = scene
        .get_files()
        .iter()
        .map(|file| serialize_file(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, file))
        .collect();
    let sdk_files = scene
        .get_sdk_files()
        .iter()
        .map(|file| serialize_file(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, file))
        .collect();
    let value = obj(vec![("files", Value::Array(files)), ("sdkFiles", Value::Array(sdk_files))]);
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

fn obj(entries: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

fn opt(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.to_string(), value);
    }
}
