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

use super::obj;
use super::opt;
use super::value::serialize_type;
use crate::base::ir::IrArena;
use crate::base::names::synthetic::UNKNOWN_CLASS_NAME;
use crate::base::names::synthetic::UNKNOWN_FILE_NAME;
use crate::base::names::synthetic::UNKNOWN_PROJECT_NAME;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use crate::scene::Scene;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;

pub(super) fn file_signature(reg: &Registry, id: i32) -> Value {
    if id < 0 {
        return json!({"projectName": UNKNOWN_PROJECT_NAME, "fileName": UNKNOWN_FILE_NAME});
    }
    reg.file_sig_canonicalizer
        .get(id as usize)
        .map(|sig| json!({"projectName": sig.project_name, "fileName": sig.file_name}))
        .unwrap_or_else(|| json!({"projectName": UNKNOWN_PROJECT_NAME, "fileName": UNKNOWN_FILE_NAME}))
}

pub(super) fn namespace_signature(reg: &Registry, id: i32) -> Value {
    if id < 0 {
        return json!({"name": "%unk", "declaringFile": file_signature(reg, 0)});
    }
    let Some(sig) = reg.namespace_sig_canonicalizer.get(id as usize) else {
        return json!({"name": "%unk", "declaringFile": file_signature(reg, 0)});
    };
    let mut map = Map::new();
    map.insert("name".to_string(), json!(sig.namespace_name));
    map.insert("declaringFile".to_string(), file_signature(reg, sig.declaring_file_sig_id));
    opt(&mut map, "declaringNamespace", sig.declaring_namespace_sig_id.map(|id| namespace_signature(reg, id)));
    Value::Object(map)
}

pub(super) fn class_signature(reg: &Registry, id: i32, temp_id: Option<u32>) -> Value {
    if id >= 0 {
        if let Some(sig) = reg.class_sig_canonicalizer.get(id as usize) {
            return class_signature_value(reg, &sig);
        }
    }
    if let Some(temp_id) = temp_id {
        if let Some(sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
            return class_signature_value(reg, &sig);
        }
    }
    class_signature_value(reg, &ClassSignature::new(UNKNOWN_CLASS_NAME, 0, None))
}

fn class_signature_value(reg: &Registry, sig: &ClassSignature) -> Value {
    let mut map = Map::new();
    map.insert("name".to_string(), json!(sig.class_name));
    map.insert("declaringFile".to_string(), file_signature(reg, sig.declaring_file_sig_id));
    opt(&mut map, "declaringNamespace", sig.declaring_namespace_sig_id.map(|id| namespace_signature(reg, id)));
    Value::Object(map)
}

pub(super) fn field_signature_value(reg: &Registry, arena: &IrArena, sig: &FieldSignature) -> Value {
    let declaring = if let Some(id) = sig.declaring_class_sig_id {
        if id >= 0 {
            class_signature(reg, id, sig.declaring_class_temp_sig_id)
        } else {
            class_signature(reg, -1, sig.declaring_class_temp_sig_id)
        }
    } else if let Some(id) = sig.declaring_namespace_sig_id {
        namespace_signature(reg, id)
    } else {
        class_signature(reg, 0, None)
    };
    obj(vec![
        ("declaringClass", declaring),
        ("name", json!(sig.field_name)),
        ("type", serialize_type(reg, arena, sig.type_id, &mut HashSet::new())),
    ])
}

pub(super) fn field_signature(reg: &Registry, id: i32, temp_id: Option<crate::base::ids::TempFieldSigId>) -> FieldSignature {
    if id > 0 {
        if let Some(sig) = reg.field_sig_canonicalizer.get(id as usize) {
            return sig;
        }
    }
    if let Some(temp_id) = temp_id {
        if let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id.get() as usize) {
            return sig;
        }
    }
    FieldSignature::new_class("", 0, 0, false, None)
}

pub(super) fn invoke_signature(reg: &Registry, invoke: &crate::base::ir::InvokeExprData) -> MethodSignature {
    if let Some(signature) = &invoke.signature {
        if !signature.method_sub_signature.method_name.is_empty() {
            return MethodSignature::clone(signature);
        }
    }
    method_signature(reg, invoke.method_sig_id, invoke.temp_method_sig_id)
}

pub fn method_signature_json(scene: &Scene, id: i32, temp_id: Option<u32>) -> String {
    let signature = method_signature(&scene.registry, id, temp_id);
    method_signature_value(&scene.registry, &scene.ir_arena, &signature).to_string()
}

pub(super) fn method_signature(reg: &Registry, id: i32, temp_id: Option<u32>) -> MethodSignature {
    if id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(id as usize) {
            return sig;
        }
    }
    if let Some(temp_id) = temp_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return sig;
        }
    }
    MethodSignature::new(0, MethodSubSignature::new("", Vec::new(), 0, false), None)
}

pub(super) fn method_signature_value(reg: &Registry, arena: &IrArena, sig: &MethodSignature) -> Value {
    let mut map = Map::new();
    map.insert("declaringClass".to_string(), class_signature(reg, sig.declaring_class_sig_id, sig.declaring_class_temp_sig_id));
    map.insert("name".to_string(), json!(sig.method_sub_signature.method_name.as_str()));
    map.insert(
        "parameters".to_string(),
        Value::Array(
            sig.method_sub_signature
                .parameters
                .iter()
                .map(|parameter| {
                    obj(vec![
                        ("name", json!(parameter.name)),
                        ("type", serialize_type(reg, arena, parameter.type_id, &mut HashSet::new())),
                        ("isOptional", json!(parameter.optional)),
                        ("isRest", json!(parameter.rest_flag)),
                    ])
                })
                .collect(),
        ),
    );
    map.insert("returnType".to_string(), serialize_type(reg, arena, sig.method_sub_signature.return_type_id, &mut HashSet::new()));
    Value::Object(map)
}

pub(super) fn stub_method_signature(reg: &Registry, arena: &IrArena) -> Value {
    method_signature_value(reg, arena, &MethodSignature::new(0, MethodSubSignature::new("", Vec::new(), 0, false), None))
}
