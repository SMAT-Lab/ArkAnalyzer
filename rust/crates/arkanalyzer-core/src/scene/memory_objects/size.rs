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

use crate::base::ids::BlockId;
use crate::base::ir::BinopExprData;
use crate::base::ir::FieldRefData;
use crate::base::ir::InvokeExprData;
use crate::base::ir::SharedStr;
use crate::base::trap::Trap;
use crate::base::r#type::LiteralValue;
use crate::base::r#type::TypeData;
use crate::graph::cfg::Cfg;
use crate::graph::cfg::EdgeList;
use crate::model::ark_base_model::BaseModel;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::ArkClass;
use crate::model::ark_export::ExportInfo;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_metadata::ArkMetadata;
use crate::model::ark_metadata::ArkMetadataKind;
use crate::model::ark_metadata::ArkMetadataType;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::FileSignature;
use crate::model::ark_signature::MethodParameter;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::NamespaceSignature;
use crate::scene::NameIds;
use indexmap::IndexMap;
use indexmap::IndexSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::mem::size_of;

pub(super) fn field_ref_heap(field: &FieldRefData) -> u64 {
    let _ = field;
    0
}

pub(super) fn binop_heap(_binop: &BinopExprData) -> u64 {
    // Operators are `&'static str` from `base::operators`, not a per-value String.
    0
}

pub(super) fn invoke_heap(invoke: &InvokeExprData) -> u64 {
    let mut heap = size_of::<InvokeExprData>() as u64;
    if let Some(ids) = &invoke.real_generic_type_ids {
        heap += size_of::<Vec<u32>>() as u64 + vec_buf(ids);
    }
    if let Some(flags) = &invoke.spread_flags {
        heap += size_of::<Vec<bool>>() as u64 + vec_buf(flags);
    }
    heap
}

pub(super) fn cfg_heap(cfg: &Cfg) -> u64 {
    let mut heap = vec_buf(&cfg.blocks) + cfg.block_order.heap_bytes();
    heap += cfg.def_use_chains.allocated_bytes() + cfg.traps.allocated_bytes() + cfg.switches.allocated_bytes() + cfg.try_regions.allocated_bytes();
    heap += cfg.block_remap.as_map().map(map_buf).unwrap_or(0) + cfg.for_of_spliced.as_map().map(map_buf).unwrap_or(0) + cfg.removed_blocks.allocated_bytes();
    for block in &cfg.blocks {
        heap += block.stmts.owned_capacity().map(|cap| cap as u64 * size_of::<crate::base::ir::StmtId>() as u64).unwrap_or(0);
        heap += edge_buf(&block.predecessor_blocks) + edge_buf(&block.successor_blocks);
        if let Some(edges) = &block.exceptional_blocks {
            heap += size_of::<crate::graph::cfg::ExceptionalEdges>() as u64 + vec_buf(&edges.successors) + vec_buf(&edges.predecessors);
        }
    }
    for trap in &cfg.traps {
        heap += trap_inner(trap);
    }
    for region in &cfg.switches {
        heap += vec_buf(&region.cases);
        for (label, _) in &region.cases {
            heap += bytes_len(label);
        }
    }
    for region in &cfg.try_regions {
        heap += vec_buf(&region.try_blocks) + vec_buf(&region.catch_blocks) + vec_buf(&region.finally_blocks);
    }
    heap
}

fn trap_inner(trap: &Trap) -> u64 {
    (trap.get_try_blocks().len() + trap.get_catch_blocks().len()) as u64 * size_of::<u32>() as u64
}

pub(super) fn method_heap(method: &ArkMethod) -> u64 {
    let mut heap = base_heap(&method.base);
    heap += opt_boxed_vec(&method.declare_sig_ids);
    heap += opt_boxed_vec(&method.generic_type_ids);
    heap += opt_boxed_vec(&method.declare_origin_full_positions);
    heap += opt_boxed_str(&method.source_code);
    if let Some(classes) = &method.local_class_sig_ids {
        heap += size_of::<IndexMap<String, u32>>() as u64 + index_map_str_keys(classes);
    }
    if let Some(globals) = method.captured_globals.as_deref() {
        heap += index_map_buf(globals);
    }
    if let Some(body) = &method.body {
        heap += body_heap(body);
    }
    heap
}

fn body_heap(body: &ArkBody) -> u64 {
    // Local names live in the arena string table; only the `(name id, value id)` slab is counted here.
    let mut heap = body.locals.allocated_bytes();
    if let Some(globals) = &body.used_globals {
        heap += index_map_buf(globals);
    }
    if let Some(aliases) = &body.alias_type_map {
        heap += index_map_buf(aliases);
        for name in aliases.keys() {
            heap += bytes_len(name);
        }
    }
    if let Some(traps) = &body.traps {
        heap += vec_buf(traps);
        for trap in traps.iter() {
            heap += trap_inner(trap);
        }
    }
    heap
}

pub(super) fn class_heap(class: &ArkClass) -> u64 {
    let mut heap = base_heap(&class.base) + opt_boxed_str(&class.source_code);
    heap += index_map_buf(&class.heritage_classes);
    for (name, info) in &class.heritage_classes {
        heap += bytes_len(name);
        if let Some(info) = info {
            heap += bytes_len(&info.access);
        }
    }
    heap += opt_boxed_vec(&class.generic_type_ids);
    heap += opt_boxed_vec(&class.real_type_ids);
    heap += class.method_name_index.heap_bytes();
    heap += class.static_method_name_index.heap_bytes();
    heap += vec_buf(&class.extended_class_sig_ids);
    heap += vec_buf(&class.top_field_sig_ids);
    heap += vec_buf(&class.top_static_field_sig_ids);
    if let Some(defaults) = &class.parameter_property_defaults {
        heap += std::mem::size_of::<IndexMap<String, u32>>() as u64 + index_map_str_keys(defaults);
    }
    heap
}

pub(super) fn field_heap(field: &ArkField) -> u64 {
    base_heap(&field.base) + opt_str(&field.source_code) + vec_buf(&field.initializer)
}

pub(super) fn file_heap(file: &ArkFile) -> u64 {
    let mut heap = bytes_len(&file.absolute_file_path) + bytes_len(&file.project_dir) + opt_str(&file.source_code);
    heap += opt_vec(&file.line_starts);
    heap += vec_buf(&file.top_namespace_sig_ids);
    heap += vec_buf(&file.oh_package_json5_path);
    for path in &file.oh_package_json5_path {
        heap += bytes_len(path);
    }
    heap += size_of::<IndexSet<u32>>() as u64 + index_set_buf(file.top_class_sig_ids.as_ref());
    heap += owned_shared_index_map(&file.import_infos, import_heap);
    heap += owned_shared_index_map(&file.export_infos, export_heap);
    heap
}

pub(super) fn namespace_heap(namespace: &ArkNamespace) -> u64 {
    let mut heap = base_heap(&namespace.base);
    if let Some(codes) = &namespace.source_codes {
        heap += vec_buf(codes);
        for code in codes {
            heap += bytes_len(code);
        }
    }
    heap += vec_buf(&namespace.origin_full_positions);
    heap += shared_index_map_values(&namespace.export_infos, export_heap);
    heap += vec_buf(&namespace.top_class_sig_ids);
    heap += vec_buf(&namespace.top_namespace_sig_ids);
    heap
}

fn base_heap(base: &BaseModel) -> u64 {
    let mut heap = base.decorators.allocated_bytes();
    for decorator in &base.decorators {
        heap += bytes_len(&decorator.kind) + bytes_len(&decorator.content) + bytes_len(&decorator.param);
    }
    if let Some(metadata) = base.metadata.as_deref() {
        heap += metadata_heap(metadata);
    }
    heap
}

fn metadata_heap(metadata: &ArkMetadata) -> u64 {
    let mut heap = 0u64;
    for kind in [
        ArkMetadataKind::LeadingComments,
        ArkMetadataKind::TrailingComments,
        ArkMetadataKind::JsDoc,
        ArkMetadataKind::EnumInitTypeUser,
    ] {
        if let Some(value) = metadata.get(kind) {
            heap += metadata_type_heap(value);
        }
    }
    heap
}

fn metadata_type_heap(value: &ArkMetadataType) -> u64 {
    match value {
        ArkMetadataType::Comments(items) => {
            let mut heap = vec_buf(items);
            for item in items {
                heap += bytes_len(&item.content);
            }
            heap
        }
        ArkMetadataType::JsDoc(blocks) => {
            let mut heap = vec_buf(blocks);
            for block in blocks {
                heap += bytes_len(&block.description);
                heap += vec_buf(&block.params) + vec_buf(&block.tags) + vec_buf(&block.returns) + vec_buf(&block.throws);
                for param in &block.params {
                    heap += bytes_len(&param.name) + opt_str(&param.type_) + bytes_len(&param.description);
                }
                for tag in &block.tags {
                    heap += bytes_len(&tag.name) + bytes_len(&tag.description);
                }
                for item in &block.returns {
                    heap += opt_str(&item.type_) + bytes_len(&item.description);
                }
                for item in &block.throws {
                    heap += opt_str(&item.type_) + bytes_len(&item.description);
                }
            }
            heap
        }
        ArkMetadataType::EnumInitTypeUser(_) => 0,
    }
}

fn import_heap(info: &ImportInfo) -> u64 {
    let mut heap = base_heap(&info.base);
    if let Some(export) = &info.lazy_export_info {
        heap += size_of::<ExportInfo>() as u64 + export_heap(export);
    }
    heap
}

fn export_heap(info: &ExportInfo) -> u64 {
    base_heap(&info.base)
}

pub(super) fn class_sig_heap(sig: &ClassSignature) -> u64 {
    bytes_len(&sig.class_name)
}

pub(super) fn file_sig_heap(sig: &FileSignature) -> u64 {
    bytes_len(&sig.project_name) + bytes_len(&sig.file_name)
}

pub(super) fn namespace_sig_heap(sig: &NamespaceSignature) -> u64 {
    bytes_len(&sig.namespace_name)
}

pub(super) fn field_sig_heap(sig: &FieldSignature) -> u64 {
    bytes_len(&sig.field_name)
}

pub(super) fn method_sig_heap(sig: &MethodSignature) -> u64 {
    let sub = &sig.method_sub_signature;
    let mut heap = bytes_len(&sub.method_name) + vec_buf(&sub.parameters);
    for param in &sub.parameters {
        heap += param_heap(param);
    }
    heap
}

fn param_heap(param: &MethodParameter) -> u64 {
    let mut heap = bytes_len(&param.name) + vec_buf(&param.obj_elements) + vec_buf(&param.array_elements);
    for element in param.obj_elements.iter().chain(param.array_elements.iter()) {
        heap += bytes_len(&element.property_name) + bytes_len(&element.name);
    }
    heap
}

pub(super) fn type_heap(ty: &TypeData) -> u64 {
    match ty {
        TypeData::Any
        | TypeData::Unknown
        | TypeData::Boolean
        | TypeData::Number
        | TypeData::BigInt
        | TypeData::String
        | TypeData::Null
        | TypeData::Undefined
        | TypeData::Void
        | TypeData::Never
        | TypeData::Array { .. }
        | TypeData::Keyof { .. }
        | TypeData::AnnotationNamespace { .. }
        | TypeData::EnumValue { .. } => 0,
        TypeData::Literal { literal: LiteralValue::Str(text) } => bytes_len(text),
        TypeData::Literal { .. } => 0,
        TypeData::UnclearReference { name, real_generic_type_ids } => bytes_len(name) + opt_vec(real_generic_type_ids),
        TypeData::Union { type_ids, .. } => vec_buf(type_ids),
        TypeData::Intersection { type_ids } => vec_buf(type_ids),
        TypeData::Tuple { type_ids, .. } => vec_buf(type_ids),
        TypeData::Class { real_generic_type_ids, .. } | TypeData::Function { real_generic_type_ids, .. } => opt_vec(real_generic_type_ids),
        TypeData::Generic { name, .. } => bytes_len(name),
        TypeData::Closure { real_generic_type_ids, .. } => opt_vec(real_generic_type_ids),
        TypeData::TypeQuery { op_name, generic_type_ids, .. } => bytes_len(op_name) + opt_vec(generic_type_ids),
        TypeData::AliasType {
            alias_name,
            generic_type_ids,
            real_generic_type_ids,
            ..
        } => bytes_len(alias_name) + opt_vec(generic_type_ids) + opt_vec(real_generic_type_ids),
        TypeData::LexicalEnv { closures, .. } => {
            let mut heap = vec_buf(closures);
            for (name, _) in closures {
                heap += bytes_len(name);
            }
            heap
        }
    }
}

pub(super) fn add_string_vec_map<T>(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &HashMap<String, Vec<T>>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
    for (key, values) in map {
        *heap += bytes_len(key) + vec_buf(values);
    }
}

pub(super) fn add_name_ids_map<I: Copy>(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &HashMap<Box<str>, NameIds<I>>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
    for (key, ids) in map {
        *heap += bytes_len(key) + ids.heap_bytes();
    }
}

pub(super) fn add_string_map<V>(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &HashMap<String, V>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
    for key in map.keys() {
        *heap += bytes_len(key);
    }
}

pub(super) fn add_map_slab<K, V>(count: &mut u64, slab: &mut u64, map: &HashMap<K, V>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
}

pub(super) fn add_set<T>(count: &mut u64, slab: &mut u64, set: &HashSet<T>) {
    *count += set.len() as u64;
    *slab += set_buf(set);
}

pub(super) fn add_ns_name_index(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &HashMap<(crate::base::ids::NamespaceId, String), Vec<crate::base::ids::ClassId>>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
    for ((_, name), classes) in map {
        *heap += bytes_len(name) + vec_buf(classes);
    }
}

pub(super) fn add_file_scopes(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &HashMap<i32, HashMap<String, u32>>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
    for inner in map.values() {
        *heap += map_buf(inner);
        for name in inner.keys() {
            *heap += bytes_len(name);
        }
    }
}

pub(super) fn add_pair_string_map(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &HashMap<(String, String), u32>) {
    *count += map.len() as u64;
    *slab += map_buf(map);
    for (left, right) in map.keys() {
        *heap += bytes_len(left) + bytes_len(right);
    }
}

pub(super) fn add_component_map(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &IndexMap<String, ClassSignature>) {
    *count += map.len() as u64;
    *slab += index_map_buf(map);
    for (name, sig) in map {
        *heap += bytes_len(name) + bytes_len(&sig.class_name);
    }
}

pub(super) fn add_sdk_global_map(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &IndexMap<String, Vec<crate::registry::SdkGlobal>>) {
    *count += map.len() as u64;
    *slab += index_map_buf(map);
    for (name, values) in map {
        *heap += bytes_len(name) + vec_buf(values);
    }
}

pub(super) fn add_index_vec(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &IndexMap<i32, Vec<u32>>) {
    *count += map.len() as u64;
    *slab += index_map_buf(map);
    for values in map.values() {
        *heap += vec_buf(values);
    }
}

pub(super) fn add_index_slab<K, V>(count: &mut u64, slab: &mut u64, map: &IndexMap<K, V>) {
    *count += map.len() as u64;
    *slab += index_map_buf(map);
}

pub(super) fn add_string_map_index(count: &mut u64, slab: &mut u64, heap: &mut u64, map: &IndexMap<String, String>) {
    *count += map.len() as u64;
    *slab += index_map_buf(map);
    for (left, right) in map {
        *heap += bytes_len(left) + bytes_len(right);
    }
}

pub(super) fn add_string_list(count: &mut u64, slab: &mut u64, heap: &mut u64, values: &Vec<String>) {
    *count += values.len() as u64;
    *slab += vec_buf(values);
    for text in values {
        *heap += bytes_len(text);
    }
}

pub(super) fn index_map_str_keys<V>(map: &IndexMap<String, V>) -> u64 {
    let mut heap = index_map_buf(map);
    for key in map.keys() {
        heap += bytes_len(key);
    }
    heap
}

fn shared_index_map_values<V>(map: &IndexMap<SharedStr, V>, mut value_heap: impl FnMut(&V) -> u64) -> u64 {
    let mut heap = index_map_buf(map);
    for value in map.values() {
        heap += value_heap(value);
    }
    heap
}

fn owned_shared_index_map<V>(map: &IndexMap<SharedStr, V>, value_heap: impl FnMut(&V) -> u64) -> u64 {
    size_of::<IndexMap<SharedStr, V>>() as u64 + shared_index_map_values(map, value_heap)
}

fn opt_vec<T>(values: &Option<Vec<T>>) -> u64 {
    values.as_ref().map(vec_buf).unwrap_or(0)
}

#[allow(clippy::box_collection)]
fn opt_boxed_vec<T>(values: &Option<Box<Vec<T>>>) -> u64 {
    values.as_ref().map(|values| std::mem::size_of::<Vec<T>>() as u64 + vec_buf(values)).unwrap_or(0)
}

#[allow(clippy::box_collection)]
fn opt_boxed_str(value: &Option<Box<String>>) -> u64 {
    value.as_ref().map(|text| std::mem::size_of::<String>() as u64 + bytes_len(text)).unwrap_or(0)
}

fn opt_str(text: &Option<String>) -> u64 {
    text.as_ref().map(|value| bytes_len(value)).unwrap_or(0)
}

pub(super) fn bytes_len(text: &str) -> u64 {
    text.len() as u64
}

pub(super) fn vec_buf<T>(values: &Vec<T>) -> u64 {
    values.capacity() as u64 * size_of::<T>() as u64
}

fn edge_buf(edges: &EdgeList) -> u64 {
    match edges {
        EdgeList::Many(blocks) => size_of::<Vec<BlockId>>() as u64 + vec_buf(blocks),
        _ => 0,
    }
}

fn hash_buckets(capacity: usize) -> u64 {
    if capacity == 0 { 0 } else { (capacity.saturating_mul(8) / 7).next_power_of_two().max(8) as u64 }
}

pub(super) fn map_buf<K, V, S>(map: &HashMap<K, V, S>) -> u64 {
    hash_buckets(map.capacity()) * (size_of::<(K, V)>() as u64 + 1)
}

fn set_buf<T, S>(set: &HashSet<T, S>) -> u64 {
    hash_buckets(set.capacity()) * (size_of::<T>() as u64 + 1)
}

pub(super) fn index_map_buf<K, V>(map: &IndexMap<K, V>) -> u64 {
    let capacity = map.capacity();
    if capacity == 0 {
        return 0;
    }
    capacity as u64 * size_of::<(K, V)>() as u64 + hash_buckets(capacity) * (size_of::<usize>() as u64 + 1)
}

fn index_set_buf<T>(set: &IndexSet<T>) -> u64 {
    let capacity = set.capacity();
    if capacity == 0 {
        return 0;
    }
    capacity as u64 * size_of::<T>() as u64 + hash_buckets(capacity) * (size_of::<usize>() as u64 + 1)
}
