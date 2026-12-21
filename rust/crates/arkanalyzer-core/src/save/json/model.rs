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
use super::signatures::class_signature;
use super::signatures::field_signature_value;
use super::signatures::file_signature;
use super::signatures::method_signature_value;
use super::signatures::namespace_signature;
use super::signatures::stub_method_signature;
use super::value::serialize_local;
use super::value::serialize_stmt;
use super::value::serialize_type;
use crate::base::ir::IrArena;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::ArkClass;
use crate::model::ark_export::ExportInfo;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::registry::Registry;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;

pub(super) fn serialize_file(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, file: &ArkFile) -> Value {
    obj(vec![
        ("signature", file_signature(reg, file.get_file_sig_id())),
        (
            "namespaces",
            Value::Array(file.get_namespaces(reg).iter().map(|ns| serialize_namespace(reg, arena, cfgs, string_type_id, ns)).collect()),
        ),
        (
            "classes",
            Value::Array(file.get_classes(reg).iter().map(|class| serialize_class(reg, arena, cfgs, string_type_id, class)).collect()),
        ),
        ("importInfos", Value::Array(file.get_import_infos().iter().map(serialize_import).collect())),
        ("exportInfos", Value::Array(file.get_export_infos().iter().map(serialize_export).collect())),
    ])
}

fn serialize_namespace(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, namespace: &ArkNamespace) -> Value {
    let mut map = Map::new();
    map.insert("signature".to_string(), namespace_signature(reg, namespace.get_namespace_sig_id()));
    map.insert(
        "classes".to_string(),
        Value::Array(namespace.get_classes(reg).iter().map(|class| serialize_class(reg, arena, cfgs, string_type_id, class)).collect()),
    );
    map.insert(
        "namespaces".to_string(),
        Value::Array(namespace.get_namespaces(reg).iter().map(|child| serialize_namespace(reg, arena, cfgs, string_type_id, child)).collect()),
    );
    Value::Object(map)
}

fn serialize_class(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, class: &ArkClass) -> Value {
    let mut map = Map::new();
    map.insert("signature".to_string(), class_signature(reg, class.get_class_sig_id(), None));
    map.insert("modifiers".to_string(), json!(class.get_modifiers()));
    map.insert(
        "decorators".to_string(),
        Value::Array(class.get_decorators().iter().map(|decorator| json!({"kind": decorator.get_kind()})).collect()),
    );
    opt(
        &mut map,
        "typeParameters",
        class
            .get_generic_type_ids()
            .map(|ids| Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, &mut HashSet::new())).collect())),
    );
    map.insert("category".to_string(), json!(class.get_category()));
    map.insert("superClassName".to_string(), json!(class.get_super_class_name()));
    map.insert("implementedInterfaceNames".to_string(), json!(class.get_implemented_interface_names()));
    map.insert(
        "fields".to_string(),
        Value::Array(class.get_fields(reg).iter().map(|field| serialize_field(reg, arena, field)).collect()),
    );
    map.insert(
        "methods".to_string(),
        Value::Array(class.get_methods(reg, true).iter().map(|method| serialize_method(reg, arena, cfgs, string_type_id, method)).collect()),
    );
    Value::Object(map)
}

fn serialize_field(reg: &Registry, arena: &IrArena, field: &ArkField) -> Value {
    obj(vec![
        ("signature", field_signature_value(reg, arena, field.get_signature(reg))),
        ("modifiers", json!(field.get_modifiers())),
        (
            "decorators",
            Value::Array(field.get_decorators().iter().map(|decorator| json!({"kind": decorator.get_kind()})).collect()),
        ),
        ("questionToken", json!(field.get_question_token())),
        ("exclamationToken", json!(field.get_exclamation_token())),
    ])
}

fn serialize_method(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, method: &ArkMethod) -> Value {
    let mut map = Map::new();
    map.insert(
        "signature".to_string(),
        method
            .get_signature(reg)
            .map(|sig| method_signature_value(reg, arena, sig))
            .unwrap_or_else(|| stub_method_signature(reg, arena)),
    );
    map.insert("modifiers".to_string(), json!(method.get_modifiers()));
    map.insert(
        "decorators".to_string(),
        Value::Array(method.get_decorators().iter().map(|decorator| json!({"kind": decorator.get_kind()})).collect()),
    );
    opt(
        &mut map,
        "typeParameters",
        method
            .get_generic_type_ids()
            .map(|ids| Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, &mut HashSet::new())).collect())),
    );
    opt(&mut map, "body", method.get_body().map(|body| serialize_body(reg, arena, cfgs, string_type_id, body)));
    Value::Object(map)
}

fn serialize_body(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, body: &ArkBody) -> Value {
    let locals = body.get_locals().values().map(|&id| serialize_local(reg, arena, id)).collect();
    let mut map = Map::new();
    map.insert("locals".to_string(), Value::Array(locals));
    map.insert(
        "cfg".to_string(),
        body.get_cfg()
            .map(|id| serialize_cfg(reg, arena, cfgs, string_type_id, &cfgs[id as usize]))
            .unwrap_or_else(|| json!({"blocks": []})),
    );
    Value::Object(map)
}

fn serialize_cfg(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, cfg: &Cfg) -> Value {
    let creation_order: Vec<u32> = cfg.get_blocks().map(|id| cfg.blocks[id.get() as usize].id.max(0) as u32).collect();
    let mut blocks: Vec<&BasicBlock> = cfg.get_blocks().map(|id| &cfg.blocks[id.get() as usize]).collect();
    blocks.sort_by_key(|block| block.id);
    let id_of = |index: u32| -> u32 { cfg.blocks.get(index as usize).map(|block| block.id.max(0) as u32).unwrap_or(index) };
    let blocks: Vec<Value> = blocks
        .iter()
        .map(|block| {
            let successors: Vec<u32> = block.successor_blocks.iter().map(|&index| id_of(index.into())).collect();
            let predecessors: Vec<u32> = block.predecessor_blocks.iter().map(|&index| id_of(index.into())).collect();
            obj(vec![
                ("id", json!(block.id)),
                ("successors", json!(successors)),
                ("predecessors", json!(predecessors)),
                (
                    "stmts",
                    Value::Array(block.stmts.iter().map(|&id| serialize_stmt(reg, arena, cfgs, string_type_id, id.into())).collect()),
                ),
            ])
        })
        .collect();
    let _ = cfgs;
    if reg.emit_block_order {
        json!({ "blocks": blocks, "blockOrder": creation_order })
    } else {
        json!({ "blocks": blocks })
    }
}

fn serialize_import(info: &ImportInfo) -> Value {
    let mut map = Map::new();
    map.insert("importName".to_string(), json!(info.get_import_clause_name()));
    map.insert("importType".to_string(), json!(info.get_import_type()));
    opt(&mut map, "importFrom", info.get_from().map(|value| json!(value)));
    opt(&mut map, "nameBeforeAs", info.get_name_before_as().map(|value| json!(value)));
    map.insert("modifiers".to_string(), json!(info.base.get_modifiers()));
    Value::Object(map)
}

fn serialize_export(info: &ExportInfo) -> Value {
    let mut map = Map::new();
    map.insert("exportName".to_string(), json!(info.get_export_clause_name()));
    map.insert("exportType".to_string(), json!(info.get_export_clause_type()));
    opt(&mut map, "exportFrom", info.get_from().map(|value| json!(value)));
    opt(&mut map, "nameBeforeAs", info.get_name_before_as().map(|value| json!(value)));
    map.insert("modifiers".to_string(), json!(info.base.get_modifiers()));
    Value::Object(map)
}
