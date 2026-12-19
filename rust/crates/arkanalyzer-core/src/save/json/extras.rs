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

use super::value::serialize_stmt;
use crate::scene::Scene;
use serde_json::Value;
use serde_json::json;

#[derive(Clone, Debug)]
pub struct StmtPositionEntry {
    pub class_name: String,
    pub method_name: String,
    pub parameter_count: u32,
    pub block_index: u32,
    pub stmt_index: u32,
    pub first_line: u32,
    pub first_col: u32,
    pub last_line: u32,
    pub last_col: u32,
}

pub fn file_stmt_positions(scene: &Scene, file_sig_id: i32) -> Vec<StmtPositionEntry> {
    let reg = &scene.registry;
    let mut entries = Vec::new();
    for class_id in 0..reg.class_sig_canonicalizer.size() {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id) else {
            continue;
        };
        if class.declaring_file_id != file_sig_id {
            continue;
        }
        let class_name = class.get_name(reg);
        for method in class.get_methods(reg, true) {
            let Some(cfg_id) = method.get_cfg_id() else {
                continue;
            };
            let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                continue;
            };
            let Some(signature) = method.get_signature(reg) else {
                continue;
            };
            let method_name = signature.method_sub_signature.method_name.to_string();
            let parameter_count = signature.method_sub_signature.parameters.len() as u32;
            for (block_index, block) in cfg.blocks.iter().enumerate() {
                push_block_stmt_positions(&mut entries, scene, &class_name, &method_name, parameter_count, block_index, &block.stmts);
            }
        }
    }
    entries
}

fn push_block_stmt_positions(entries: &mut Vec<StmtPositionEntry>, scene: &Scene, class_name: &str, method_name: &str, parameter_count: u32, block_index: usize, stmts: &[crate::base::ir::StmtId]) {
    for (stmt_index, stmt_id) in stmts.iter().enumerate() {
        let Some(position) = scene.ir_arena.stmt(*stmt_id).common.get_origin_full_position() else {
            continue;
        };
        entries.push(StmtPositionEntry {
            class_name: class_name.to_string(),
            method_name: method_name.to_string(),
            parameter_count,
            block_index: block_index as u32,
            stmt_index: stmt_index as u32,
            first_line: position.get_first_line().max(0) as u32,
            first_col: position.get_first_col().max(0) as u32,
            last_line: position.get_last_line().max(0) as u32,
            last_col: position.get_last_col().max(0) as u32,
        });
    }
}

pub fn field_initializer_json(scene: &mut Scene, field_sig_id: i32) -> Option<String> {
    let field = scene.registry.field_sig_canonicalizer.get_model(field_sig_id.max(0) as usize)?.clone();
    if field.get_initializer().is_empty() {
        return None;
    }
    let string_type_id = scene.registry.string_type_id();
    let stmts: Vec<Value> = field
        .get_initializer()
        .iter()
        .map(|&id| serialize_stmt(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, id))
        .collect();
    let body = json!({
        "locals": [],
        "cfg": { "blocks": [ { "id": 0, "successors": [], "predecessors": [], "stmts": stmts } ] },
    });
    Some(body.to_string())
}

fn jsdoc_value(metadata: Option<&crate::model::ark_metadata::ArkMetadata>) -> Option<serde_json::Value> {
    let blocks = match metadata?.get(crate::model::ark_metadata::ArkMetadataKind::JsDoc)? {
        crate::model::ark_metadata::ArkMetadataType::JsDoc(blocks) => blocks,
        _ => return None,
    };
    let values: Vec<serde_json::Value> = blocks
        .iter()
        .map(|block| {
            serde_json::json!({
                "description": block.description,
                "params": block.params.iter().map(|param| serde_json::json!({
                    "name": param.name,
                    "type": param.type_,
                    "description": param.description,
                })).collect::<Vec<_>>(),
                "tags": block.tags.iter().map(|tag| serde_json::json!({
                    "name": tag.name,
                    "description": tag.description,
                })).collect::<Vec<_>>(),
                "returns": block.returns.iter().map(|item| serde_json::json!({
                    "type": item.type_,
                    "description": item.description,
                })).collect::<Vec<_>>(),
                "throws": block.throws.iter().map(|item| serde_json::json!({
                    "type": item.type_,
                    "description": item.description,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Some(serde_json::Value::Array(values))
}

pub fn file_jsdoc_json(scene: &Scene, file_sig_id: i32) -> String {
    let reg = &scene.registry;
    let mut entries: Vec<serde_json::Value> = Vec::new();
    for namespace_id in 0..reg.namespace_sig_canonicalizer.size() {
        let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(namespace_id) else {
            continue;
        };
        if namespace.declaring_file_id != file_sig_id {
            continue;
        }
        if let Some(jsdoc) = jsdoc_value(namespace.base.metadata.as_deref()) {
            entries.push(serde_json::json!({
                "kind": "namespace",
                "name": namespace.get_name(reg),
                "jsdoc": jsdoc,
            }));
        }
    }
    for class_id in 0..reg.class_sig_canonicalizer.size() {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id) else {
            continue;
        };
        if class.declaring_file_id != file_sig_id {
            continue;
        }
        if let Some(jsdoc) = jsdoc_value(class.base.metadata.as_deref()) {
            let namespace = class
                .declaring_namespace_sig_id
                .and_then(|id| reg.namespace_sig_canonicalizer.get_model(id as usize))
                .map(|namespace| namespace.get_name(reg));
            entries.push(serde_json::json!({
                "kind": "class",
                "name": class.get_name(reg),
                "namespace": namespace,
                "jsdoc": jsdoc,
            }));
        }
        for method in class.get_methods(reg, true) {
            let Some(jsdoc) = jsdoc_value(method.base.metadata.as_deref()) else {
                continue;
            };
            let Some(signature) = method.get_signature(reg) else {
                continue;
            };
            entries.push(serde_json::json!({
                "kind": "method",
                "className": class.get_name(reg),
                "namespace": class
                    .declaring_namespace_sig_id
                    .and_then(|id| reg.namespace_sig_canonicalizer.get_model(id as usize))
                    .map(|namespace| namespace.get_name(reg)),
                "name": signature.method_sub_signature.method_name.as_str(),
                "parameterCount": signature.method_sub_signature.parameters.len(),
                "jsdoc": jsdoc,
            }));
        }
    }
    serde_json::Value::Array(entries).to_string()
}
