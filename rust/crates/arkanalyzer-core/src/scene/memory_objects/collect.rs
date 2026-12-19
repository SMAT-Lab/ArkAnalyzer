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

use super::model::MemoryObjects;
use super::model::ObjectMemory;
use super::model::ValueMix;
use super::model::VecHole;
use super::model::VecLenBound;
use super::report::grouped;
use super::report::mb;
use super::size::add_component_map;
use super::size::add_file_scopes;
use super::size::add_index_slab;
use super::size::add_index_vec;
use super::size::add_map_slab;
use super::size::add_name_ids_map;
use super::size::add_ns_name_index;
use super::size::add_pair_string_map;
use super::size::add_sdk_global_map;
use super::size::add_set;
use super::size::add_string_list;
use super::size::add_string_map;
use super::size::add_string_map_index;
use super::size::add_string_vec_map;
use super::size::binop_heap;
use super::size::bytes_len;
use super::size::cfg_heap;
use super::size::class_heap;
use super::size::class_sig_heap;
use super::size::field_heap;
use super::size::field_ref_heap;
use super::size::field_sig_heap;
use super::size::file_heap;
use super::size::file_sig_heap;
use super::size::index_map_buf;
use super::size::index_map_str_keys;
use super::size::invoke_heap;
use super::size::map_buf;
use super::size::method_heap;
use super::size::method_sig_heap;
use super::size::namespace_heap;
use super::size::namespace_sig_heap;
use super::size::type_heap;
use super::size::vec_buf;
use crate::base::ir::InvokeExprData;
use crate::base::ir::LocalData;
use crate::base::ir::ValueData;
use crate::base::r#type::TypeData;
use crate::graph::cfg::EdgeList;
use crate::model::ark_signature::MethodSignature;
use crate::scene::Scene;
use crate::utils::canonicalizer::CanonBufferBytes;
use std::mem::size_of;

/// Walks `scene` and returns the live object rows.
pub fn collect(scene: &Scene) -> MemoryObjects {
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    let value_tally = push_values(&mut rows, scene);
    push_stmts(&mut rows, scene);
    push_cfgs(&mut rows, &mut notes, scene);
    push_models(&mut rows, &mut notes, scene);
    push_signatures(&mut rows, &mut notes, scene);
    push_types(&mut rows, &mut notes, scene);
    push_indexes(&mut rows, scene);
    let mut archived_rows = Vec::new();
    push_archived_models(&mut archived_rows, scene);
    rows.retain(|row| row.count > 0 || row.slab_bytes > 0 || row.heap_bytes > 0);
    rows.sort_by(|left, right| {
        let left_total = left.slab_bytes.saturating_add(left.heap_bytes);
        let right_total = right.slab_bytes.saturating_add(right.heap_bytes);
        right_total.cmp(&left_total).then_with(|| left.name.cmp(right.name))
    });
    let rss_bytes = crate::dfx::statistics::current_rss_bytes().unwrap_or(0);
    let mut rss_peak_bytes = crate::dfx::statistics::current_rss_peak_bytes().unwrap_or(rss_bytes);
    if rss_peak_bytes < rss_bytes {
        rss_peak_bytes = rss_bytes;
    }
    MemoryObjects {
        rss_bytes,
        rss_peak_bytes,
        rows,
        archived_rows,
        value_mix: value_tally.mix,
        value_sizeof: size_of::<ValueData>(),
        local_sizeof: size_of::<LocalData>(),
        invoke_sizeof: size_of::<InvokeExprData>(),
        method_signature_sizeof: size_of::<MethodSignature>(),
        invoke_count: value_tally.invokes,
        vec_holes: collect_vec_holes(scene),
        notes,
    }
}

struct ValueTally {
    mix: Vec<ValueMix>,
    invokes: u64,
}

#[derive(Default)]
struct NestedHole {
    vecs: u64,
    len: u64,
    capacity: u64,
    spare_bytes: u64,
}

fn collect_vec_holes(scene: &Scene) -> Vec<VecHole> {
    let mut holes = Vec::new();
    push_span(&mut holes, "ir.values", &scene.ir_arena.values, VecLenBound::Open);
    push_span(&mut holes, "ir.stmts", &scene.ir_arena.stmts, VecLenBound::Phase);
    push_span(&mut holes, "ir.invoke_args", &scene.ir_arena.invoke_args, VecLenBound::Open);
    push_span(&mut holes, "ir.operand_positions", &scene.ir_arena.operand_positions, VecLenBound::Phase);
    push_span(&mut holes, "ir.stmt_operand_entries", &scene.ir_arena.stmt_operand_entries, VecLenBound::Phase);
    push_span(&mut holes, "cfg", &scene.cfgs, VecLenBound::Phase);
    let registry = &scene.registry;
    collect_model_and_signature_holes(&mut holes, registry);
    collect_nested_vec_holes(scene, registry, &mut holes);
    holes.retain(|hole| hole.len > 0 || hole.spare_bytes > 0);
    holes.sort_by(|left, right| right.spare_bytes.cmp(&left.spare_bytes).then_with(|| left.name.cmp(right.name)));
    holes
}

fn collect_model_and_signature_holes(holes: &mut Vec<VecHole>, registry: &crate::registry::Registry) {
    push_model(holes, "model.method", &registry.method_sig_canonicalizer);
    push_model(holes, "model.class", &registry.class_sig_canonicalizer);
    push_model(holes, "model.field", &registry.field_sig_canonicalizer);
    push_model(holes, "model.file", &registry.file_sig_canonicalizer);
    push_model(holes, "model.namespace", &registry.namespace_sig_canonicalizer);
    push_sig(
        holes,
        "sig.method",
        registry.method_sig_canonicalizer.signature_span(),
        size_of::<Option<MethodSignature>>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.class",
        registry.class_sig_canonicalizer.signature_span(),
        size_of::<Option<crate::model::ark_signature::ClassSignature>>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.field",
        registry.field_sig_canonicalizer.signature_span(),
        size_of::<Option<crate::model::ark_signature::FieldSignature>>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.file",
        registry.file_sig_canonicalizer.signature_span(),
        size_of::<Option<crate::model::ark_signature::FileSignature>>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.namespace",
        registry.namespace_sig_canonicalizer.signature_span(),
        size_of::<Option<crate::model::ark_signature::NamespaceSignature>>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.method.temp",
        registry.temp_method_sig_canonicalizer.list_span(),
        size_of::<MethodSignature>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.class.temp",
        registry.temp_class_sig_canonicalizer.list_span(),
        size_of::<crate::model::ark_signature::ClassSignature>(),
        VecLenBound::Open,
    );
    push_sig(
        holes,
        "sig.field.temp",
        registry.temp_field_sig_canonicalizer.list_span(),
        size_of::<crate::model::ark_signature::FieldSignature>(),
        VecLenBound::Open,
    );
    push_sig(holes, "type.formal", registry.type_canonicalizer.formal_list_span(), size_of::<Option<TypeData>>(), VecLenBound::Open);
    push_sig(holes, "type.temp", registry.type_canonicalizer.temp_list_span(), size_of::<Option<TypeData>>(), VecLenBound::Open);
}

fn collect_nested_vec_holes(scene: &Scene, registry: &crate::registry::Registry, holes: &mut Vec<VecHole>) {
    let mut blocks = NestedHole::default();
    let mut order = NestedHole::default();
    let mut block_stmts = NestedHole::default();
    let mut preds = NestedHole::default();
    let mut succs = NestedHole::default();
    for cfg in &scene.cfgs {
        add_nested(&mut blocks, &cfg.blocks);
        if let Some(explicit) = cfg.block_order.explicit() {
            add_nested(&mut order, explicit);
        }
        for block in &cfg.blocks {
            if let Some(capacity) = block.stmts.owned_capacity() {
                add_nested_span(&mut block_stmts, block.stmts.len() as u64, capacity as u64);
            }
            add_nested_edges(&mut preds, &block.predecessor_blocks);
            add_nested_edges(&mut succs, &block.successor_blocks);
        }
    }
    push_nested(holes, "cfg.blocks", blocks, VecLenBound::Phase);
    push_nested(holes, "cfg.block_order", order, VecLenBound::Phase);
    push_nested(holes, "block.stmts", block_stmts, VecLenBound::Phase);
    let pool = &scene.cfg_stmt_pool;
    if !pool.is_empty() {
        holes.push(VecHole {
            name: "cfg.stmt_pool",
            vecs: 1,
            len: pool.len() as u64,
            capacity: pool.len() as u64,
            spare_bytes: 0,
            bound: VecLenBound::Phase,
        });
    }
    push_nested(holes, "block.preds", preds, VecLenBound::Phase);
    push_nested(holes, "block.succs", succs, VecLenBound::Phase);

    let mut params = NestedHole::default();
    registry
        .method_sig_canonicalizer
        .for_each_signature(|sig| add_nested(&mut params, &sig.method_sub_signature.parameters));
    push_nested(holes, "sig.method.params", params, VecLenBound::Exact);
    let mut temp_params = NestedHole::default();
    registry
        .temp_method_sig_canonicalizer
        .for_each_live(|sig| add_nested(&mut temp_params, &sig.method_sub_signature.parameters));
    push_nested(holes, "sig.method.temp.params", temp_params, VecLenBound::Exact);
}

fn push_span<T>(holes: &mut Vec<VecHole>, name: &'static str, values: &Vec<T>, bound: VecLenBound) {
    push_sig(holes, name, (values.len(), values.capacity()), size_of::<T>(), bound);
}

fn push_model<S, M>(holes: &mut Vec<VecHole>, name: &'static str, table: &crate::registry::signature_canonicalizer::SignatureModelCanonicalizer<S, M>)
where
    S: crate::utils::canonicalizer::CanonKey + Clone,
{
    push_sig(holes, name, table.model_span(), size_of::<M>(), VecLenBound::Phase);
}

fn push_sig(holes: &mut Vec<VecHole>, name: &'static str, span: (usize, usize), elem: usize, bound: VecLenBound) {
    let (len, capacity) = span;
    if len == 0 && capacity == 0 {
        return;
    }
    holes.push(VecHole {
        name,
        vecs: 1,
        len: len as u64,
        capacity: capacity as u64,
        spare_bytes: capacity.saturating_sub(len) as u64 * elem as u64,
        bound,
    });
}

fn push_nested(holes: &mut Vec<VecHole>, name: &'static str, hole: NestedHole, bound: VecLenBound) {
    if hole.vecs == 0 {
        return;
    }
    holes.push(VecHole {
        name,
        vecs: hole.vecs,
        len: hole.len,
        capacity: hole.capacity,
        spare_bytes: hole.spare_bytes,
        bound,
    });
}

fn add_nested<T>(hole: &mut NestedHole, values: &Vec<T>) {
    if values.capacity() == 0 {
        return;
    }
    hole.vecs += 1;
    hole.len += values.len() as u64;
    hole.capacity += values.capacity() as u64;
    hole.spare_bytes += values.capacity().saturating_sub(values.len()) as u64 * size_of::<T>() as u64;
}

fn add_nested_span(hole: &mut NestedHole, len: u64, capacity: u64) {
    if capacity == 0 {
        return;
    }
    hole.vecs += 1;
    hole.len += len;
    hole.capacity += capacity;
    hole.spare_bytes += capacity.saturating_sub(len) * size_of::<crate::base::ir::StmtId>() as u64;
}

fn add_nested_edges(hole: &mut NestedHole, edges: &EdgeList) {
    if let EdgeList::Many(blocks) = edges {
        add_nested(hole, blocks);
    }
}

fn push_values(rows: &mut Vec<ObjectMemory>, scene: &Scene) -> ValueTally {
    const NAMES: [&str; 25] = [
        "Local",
        "Constant",
        "ArrayRef",
        "InstanceFieldRef",
        "StaticFieldRef",
        "ParameterRef",
        "ThisRef",
        "CaughtExceptionRef",
        "ClosureFieldRef",
        "GlobalRef",
        "InstanceInvoke",
        "StaticInvoke",
        "PtrInvoke",
        "Condition",
        "Binop",
        "NewExpr",
        "NewArray",
        "Delete",
        "Await",
        "Yield",
        "TypeOf",
        "InstanceOf",
        "Cast",
        "Phi",
        "Unop",
    ];
    let mut counts = [0u64; 25];
    let mut heap = 0u64;
    let mut invokes = 0u64;
    for value in &scene.ir_arena.values {
        let (index, value_heap, is_invoke) = value_parts(value);
        counts[index] += 1;
        heap += value_heap;
        if is_invoke {
            invokes += 1;
        }
    }
    heap += scene.ir_arena.strings.byte_len();
    heap += vec_buf(&scene.ir_arena.invoke_args);
    heap += vec_buf(&scene.ir_arena.pending_invoke_positions);
    if let Some(index) = &scene.ir_arena.invoke_position_index {
        heap += vec_buf(&index.bits) + vec_buf(&index.block_prefix) + vec_buf(&index.positions);
    }
    heap += map_buf(&scene.ir_arena.local_original_values);
    rows.push(ObjectMemory {
        name: "ir.values",
        count: scene.ir_arena.values.len() as u64,
        slab_bytes: vec_buf(&scene.ir_arena.values),
        heap_bytes: heap,
    });
    let mut mix: Vec<ValueMix> = counts.into_iter().zip(NAMES).filter(|(count, _)| *count > 0).map(|(count, name)| ValueMix { name, count }).collect();
    mix.sort_by(|left, right| right.count.cmp(&left.count).then_with(|| left.name.cmp(right.name)));
    ValueTally { mix, invokes }
}

fn value_parts(value: &ValueData) -> (usize, u64, bool) {
    match value {
        ValueData::Local(_) => (0, 0, false),
        ValueData::Constant(_) => (1, 0, false),
        ValueData::ArrayRef { .. } => (2, 0, false),
        ValueData::InstanceFieldRef { field, .. } => (3, field_ref_heap(field), false),
        ValueData::StaticFieldRef { field } => (4, field_ref_heap(field), false),
        ValueData::ParameterRef { .. } => (5, 0, false),
        ValueData::ThisRef { .. } => (6, 0, false),
        ValueData::CaughtExceptionRef { .. } => (7, 0, false),
        ValueData::ClosureFieldRef { .. } => (8, 0, false),
        ValueData::GlobalRef { .. } => (9, 0, false),
        ValueData::InstanceInvokeExpr { invoke, .. } => (10, invoke_heap(invoke), true),
        ValueData::StaticInvokeExpr { invoke } => (11, invoke_heap(invoke), true),
        ValueData::PtrInvokeExpr { invoke, .. } => (12, invoke_heap(invoke), true),
        ValueData::ConditionExpr { binop } => (13, binop_heap(binop), false),
        ValueData::NormalBinopExpr { binop } => (14, binop_heap(binop), false),
        ValueData::NewExpr { .. } => (15, 0, false),
        ValueData::NewArrayExpr { .. } => (16, 0, false),
        ValueData::DeleteExpr { .. } => (17, 0, false),
        ValueData::AwaitExpr { .. } => (18, 0, false),
        ValueData::YieldExpr { .. } => (19, 0, false),
        ValueData::TypeOfExpr { .. } => (20, 0, false),
        ValueData::InstanceOfExpr { .. } => (21, 0, false),
        ValueData::CastExpr { .. } => (22, 0, false),
        ValueData::PhiExpr(phi) => (23, vec_buf(&phi.args) + vec_buf(&phi.arg_to_block), false),
        ValueData::UnopExpr { .. } => (24, 0, false),
    }
}

fn push_stmts(rows: &mut Vec<ObjectMemory>, scene: &Scene) {
    let mut heap = vec_buf(&scene.ir_arena.alias_type_defines);
    heap += vec_buf(&scene.ir_arena.operand_positions);
    heap += vec_buf(&scene.ir_arena.stmt_operand_entries);
    rows.push(ObjectMemory {
        name: "ir.stmts",
        count: scene.ir_arena.stmts.len() as u64,
        slab_bytes: vec_buf(&scene.ir_arena.stmts),
        heap_bytes: heap,
    });
}

fn push_cfgs(rows: &mut Vec<ObjectMemory>, _notes: &mut Vec<String>, scene: &Scene) {
    let mut heap = 0u64;
    for cfg in &scene.cfgs {
        heap += cfg_heap(cfg);
    }
    heap += scene.cfg_stmt_pool.len() as u64 * size_of::<crate::base::ir::StmtId>() as u64;
    rows.push(ObjectMemory {
        name: "cfg",
        count: scene.cfgs.len() as u64,
        slab_bytes: vec_buf(&scene.cfgs),
        heap_bytes: heap,
    });
}

fn push_models(rows: &mut Vec<ObjectMemory>, notes: &mut Vec<String>, scene: &Scene) {
    let registry = &scene.registry;
    push_model_row(rows, "model.method", &registry.method_sig_canonicalizer, method_heap);
    push_model_row(rows, "model.class", &registry.class_sig_canonicalizer, class_heap);
    push_model_row(rows, "model.field", &registry.field_sig_canonicalizer, field_heap);
    push_model_row(rows, "model.file", &registry.file_sig_canonicalizer, file_heap);
    push_model_row(rows, "model.namespace", &registry.namespace_sig_canonicalizer, namespace_heap);
    for (name, bytes) in [
        ("model.method", registry.method_sig_canonicalizer.model_id_map_bytes()),
        ("model.class", registry.class_sig_canonicalizer.model_id_map_bytes()),
        ("model.field", registry.field_sig_canonicalizer.model_id_map_bytes()),
        ("model.file", registry.file_sig_canonicalizer.model_id_map_bytes()),
        ("model.namespace", registry.namespace_sig_canonicalizer.model_id_map_bytes()),
    ] {
        if bytes >= 64 * 1024 {
            notes.push(format!("{name} compact id map is {} MB of its slab", mb(bytes)));
        }
    }
}

fn push_archived_models(rows: &mut Vec<ObjectMemory>, scene: &Scene) {
    let registry = &scene.registry;
    push_archived_row(rows, "archive.method", &registry.method_sig_canonicalizer, method_heap);
    push_archived_row(rows, "archive.class", &registry.class_sig_canonicalizer, class_heap);
    push_archived_row(rows, "archive.field", &registry.field_sig_canonicalizer, field_heap);
    push_archived_row(rows, "archive.file", &registry.file_sig_canonicalizer, file_heap);
    push_archived_row(rows, "archive.namespace", &registry.namespace_sig_canonicalizer, namespace_heap);
}

fn push_archived_row<S, M>(rows: &mut Vec<ObjectMemory>, name: &'static str, table: &crate::registry::signature_canonicalizer::SignatureModelCanonicalizer<S, M>, mut heap_of: impl FnMut(&M) -> u64)
where
    S: crate::utils::canonicalizer::CanonKey + Clone,
{
    let mut count = 0u64;
    let mut heap = 0u64;
    table.for_each_archived_model(|model| {
        count += 1;
        heap += heap_of(model);
    });
    if count == 0 && table.archived_buffer_bytes() == 0 {
        return;
    }
    rows.push(ObjectMemory {
        name,
        count,
        slab_bytes: table.archived_buffer_bytes(),
        heap_bytes: heap,
    });
}

fn push_model_row<S, M>(rows: &mut Vec<ObjectMemory>, name: &'static str, table: &crate::registry::signature_canonicalizer::SignatureModelCanonicalizer<S, M>, mut heap_of: impl FnMut(&M) -> u64)
where
    S: crate::utils::canonicalizer::CanonKey + Clone,
{
    let mut count = 0u64;
    let mut heap = 0u64;
    table.for_each_model(|model| {
        count += 1;
        heap += heap_of(model);
    });
    rows.push(ObjectMemory {
        name,
        count,
        slab_bytes: table.model_buffer_bytes(),
        heap_bytes: heap,
    });
}

fn push_signatures(rows: &mut Vec<ObjectMemory>, notes: &mut Vec<String>, scene: &Scene) {
    let registry = &scene.registry;
    push_formal_sig(rows, notes, "sig.method", &registry.method_sig_canonicalizer, method_sig_heap);
    push_formal_sig(rows, notes, "sig.class", &registry.class_sig_canonicalizer, class_sig_heap);
    push_formal_sig(rows, notes, "sig.field", &registry.field_sig_canonicalizer, field_sig_heap);
    push_formal_sig(rows, notes, "sig.file", &registry.file_sig_canonicalizer, file_sig_heap);
    push_formal_sig(rows, notes, "sig.namespace", &registry.namespace_sig_canonicalizer, namespace_sig_heap);
    push_temp_sig(rows, notes, "sig.method.temp", &registry.temp_method_sig_canonicalizer, method_sig_heap);
    push_temp_sig(rows, notes, "sig.class.temp", &registry.temp_class_sig_canonicalizer, class_sig_heap);
    push_temp_sig(rows, notes, "sig.field.temp", &registry.temp_field_sig_canonicalizer, field_sig_heap);
}

fn push_formal_sig<S, M>(
    rows: &mut Vec<ObjectMemory>,
    notes: &mut Vec<String>,
    name: &'static str,
    table: &crate::registry::signature_canonicalizer::SignatureModelCanonicalizer<S, M>,
    mut heap_of: impl FnMut(&S) -> u64,
) where
    S: crate::utils::canonicalizer::CanonKey + Clone,
{
    let mut count = 0u64;
    let mut heap = 0u64;
    table.for_each_signature(|sig| {
        count += 1;
        heap += heap_of(sig);
    });
    let buffers = table.buffer_bytes();
    note_table(notes, name, &buffers);
    rows.push(ObjectMemory {
        name,
        count,
        slab_bytes: buffers.total(),
        heap_bytes: heap,
    });
}

fn push_temp_sig<S: Clone>(
    rows: &mut Vec<ObjectMemory>,
    notes: &mut Vec<String>,
    name: &'static str,
    table: &crate::registry::temp_signature_canonicalizer::TempSignatureCanonicalizer<S>,
    mut heap_of: impl FnMut(&S) -> u64,
) {
    let mut count = 0u64;
    let mut heap = 0u64;
    table.for_each_live(|sig| {
        count += 1;
        heap += heap_of(sig);
    });
    let issued = table.total_registered() as u64;
    let retired = table.retired_count() as u64;
    let dense_bytes = issued * size_of::<Option<S>>() as u64;
    let compact_bytes = table.buffer_bytes();
    if dense_bytes.saturating_sub(compact_bytes) >= 1024 * 1024 {
        notes.push(format!(
            "{name} holds {} live rows in {} issued ids with {} retired; compact storage is {} MB vs {} MB dense payload",
            grouped(count),
            grouped(issued),
            grouped(retired),
            mb(compact_bytes),
            mb(dense_bytes)
        ));
    }
    rows.push(ObjectMemory {
        name,
        count,
        slab_bytes: table.buffer_bytes(),
        heap_bytes: heap,
    });
}

fn push_types(rows: &mut Vec<ObjectMemory>, notes: &mut Vec<String>, scene: &Scene) {
    let types = &scene.registry.type_canonicalizer;
    let mut formal_count = 0u64;
    let mut formal_heap = 0u64;
    types.for_each_formal(|ty| {
        formal_count += 1;
        formal_heap += type_heap(ty);
    });
    let formal = types.formal_buffer_bytes();
    note_table(notes, "type.formal", &formal);
    rows.push(ObjectMemory {
        name: "type.formal",
        count: formal_count,
        slab_bytes: formal.total() + types.formal_count_buffer_bytes(),
        heap_bytes: formal_heap,
    });
    let mut temp_count = 0u64;
    let mut temp_heap = 0u64;
    types.for_each_temp(|ty| {
        temp_count += 1;
        temp_heap += type_heap(ty);
    });
    let temp = types.temp_buffer_bytes();
    note_table(notes, "type.temp", &temp);
    rows.push(ObjectMemory {
        name: "type.temp",
        count: temp_count,
        slab_bytes: temp.total() + types.temp_count_buffer_bytes(),
        heap_bytes: temp_heap,
    });
}

fn push_indexes(rows: &mut Vec<ObjectMemory>, scene: &Scene) {
    let mut count = 0u64;
    let mut slab = 0u64;
    let mut heap = 0u64;
    let registry = &scene.registry;
    add_string_map(&mut count, &mut slab, &mut heap, &registry.builtin_class_type_cache);
    add_map_slab(&mut count, &mut slab, &registry.class_type_id_cache);
    add_string_map(&mut count, &mut slab, &mut heap, &registry.type_alias_defs);
    add_ns_name_index(&mut count, &mut slab, &mut heap, &registry.class_ns_name_index);
    add_string_vec_map(&mut count, &mut slab, &mut heap, &registry.class_sig_name_index);
    add_file_scopes(&mut count, &mut slab, &mut heap, &registry.file_scope_types);
    add_pair_string_map(&mut count, &mut slab, &mut heap, &registry.namespace_var_types);
    add_component_map(&mut count, &mut slab, &mut heap, &registry.custom_component_map);
    add_sdk_global_map(&mut count, &mut slab, &mut heap, &registry.sdk_global_map);
    add_set(&mut count, &mut slab, &registry.implicit_builder_methods);
    add_index_vec(&mut count, &mut slab, &mut heap, &registry.pending_ns_class_ids);
    add_index_slab(&mut count, &mut slab, &registry.pending_ns_anon_numbers);
    add_string_map_index(&mut count, &mut slab, &mut heap, &registry.module_name2path_map);
    add_string_map_index(&mut count, &mut slab, &mut heap, &registry.module_name2main_map);
    slab += vec_buf(&registry.deferred_class_bodies);
    slab += vec_buf(&registry.deferred_function_bodies);
    add_name_ids_map(&mut count, &mut slab, &mut heap, &scene.class_name_index);
    add_name_ids_map(&mut count, &mut slab, &mut heap, &scene.method_name_index);
    add_string_map(&mut count, &mut slab, &mut heap, &scene.type_alias_index);
    count += scene.anonymous_class_names.len() as u64;
    slab += vec_buf(&scene.anonymous_class_names);
    slab += vec_buf(&scene.built_file_order);
    add_string_list(&mut count, &mut slab, &mut heap, &scene.include_dirs);
    add_string_list(&mut count, &mut slab, &mut heap, &scene.unhandled_file_paths);
    add_string_list(&mut count, &mut slab, &mut heap, &scene.syntax_error_file_paths);
    add_string_map_index(&mut count, &mut slab, &mut heap, &scene.module_path2name_map);
    add_string_map_index(&mut count, &mut slab, &mut heap, &scene.overrides);
    add_map_slab(&mut count, &mut slab, &scene.module_path_to_id);
    slab += vec_buf(&scene.parse_diagnostics);
    for record in &scene.parse_diagnostics {
        heap += bytes_len(&record.file_path) + bytes_len(&record.code) + bytes_len(&record.message);
        count += 1;
    }
    slab += vec_buf(&scene.modules);
    for module in &scene.modules {
        count += 1;
        heap += bytes_len(module.get_module_path()) + bytes_len(module.get_module_name()) + bytes_len(module.get_package_name());
        heap += module.get_file_sig_ids().len() as u64 * size_of::<i32>() as u64;
        heap += index_map_str_keys(module.get_dependency_aliases());
        heap += index_map_buf(module.get_unresolved_dependencies());
        for (left, right) in module.get_unresolved_dependencies() {
            heap += bytes_len(left) + bytes_len(right);
        }
    }
    heap += bytes_len(&scene.project_name) + bytes_len(&scene.real_project_dir) + bytes_len(&scene.es_version);
    rows.push(ObjectMemory {
        name: "indexes",
        count,
        slab_bytes: slab,
        heap_bytes: heap,
    });
}

fn note_table(notes: &mut Vec<String>, name: &str, buffers: &CanonBufferBytes) {
    if buffers.table_bytes >= 1024 * 1024 {
        notes.push(format!("{name} open-addressing table is {} MB of its slab", mb(buffers.table_bytes)));
    }
}
