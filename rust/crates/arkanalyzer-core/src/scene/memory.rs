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

use super::Scene;
use crate::base::ir::InvokeArgsSpan;
use crate::base::ir::IrArena;
use crate::base::r#type::TypeData;
use crate::graph::cfg::Cfg;

const RELEASED_IR_ID: u32 = u32::MAX;

const RELEASED_IR_MARK: u32 = u32::MAX - 1;

fn collect_temp_method_references(ty: &TypeData, keep: &mut std::collections::HashSet<usize>) {
    if let TypeData::Function { temp_sig_id, .. } | TypeData::Closure { temp_sig_id, .. } | TypeData::LexicalEnv { temp_sig_id, .. } = ty {
        if let Some(id) = temp_sig_id {
            keep.insert(*id as usize);
        }
    }
}

fn collect_temp_class_references(ty: &TypeData, keep: &mut std::collections::HashSet<usize>) {
    if let TypeData::Class { temp_sig_id: Some(id), .. } = ty {
        keep.insert(*id as usize);
    }
}

fn shrink_ir_slab<T>(slab: &mut Vec<T>, full: bool) {
    let len = slab.len();
    let slack = (len / 4).max(16);
    if full || slab.capacity() > len + slack {
        slab.shrink_to_fit();
    }
}

/// What one IR release removed from a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IrReleaseStats {
    /// Method bodies dropped. `release_module_ir` keeps the method model itself.
    pub methods: usize,
    /// CFG slots whose blocks, edges and side tables were cleared. The slot stays so ids do not shift.
    pub cfgs: usize,
    /// Arena values removed by the renumbering pass.
    pub values: usize,
    /// Arena statements removed by the renumbering pass.
    pub stmts: usize,
}

impl IrReleaseStats {
    fn merge(&mut self, other: Self) {
        self.methods += other.methods;
        self.cfgs += other.cfgs;
        self.values += other.values;
        self.stmts += other.stmts;
    }
}

pub(super) struct ModuleIrScope {
    pub(super) file_ids: Vec<i32>,
    pub(super) class_ids: Vec<usize>,
    pub(super) method_ids: Vec<usize>,
    pub(super) field_ids: Vec<usize>,
    pub(super) cfg_ids: Vec<usize>,
}

#[track_caller]
fn remap_value_id(id: crate::base::ir::ValueId, map: &[u32]) -> crate::base::ir::ValueId {
    let mapped = map.get(id.get() as usize).copied().unwrap_or(RELEASED_IR_ID);
    assert!(mapped != RELEASED_IR_ID, "IR release kept a released value reference {}", id.get());
    crate::base::ir::ValueId::new(mapped).expect("remapped value id")
}

#[track_caller]
fn remap_value_u32(id: u32, map: &[u32]) -> u32 {
    let value = crate::base::ir::ValueId::new(id).expect("value id before release");
    remap_value_id(value, map).get()
}

#[track_caller]
fn remap_stmt_id(id: crate::base::ir::StmtId, map: &[u32]) -> crate::base::ir::StmtId {
    let mapped = map.get(id.get() as usize).copied().unwrap_or(RELEASED_IR_ID);
    assert!(mapped != RELEASED_IR_ID, "IR release kept a released statement reference {}", id.get());
    crate::base::ir::StmtId::new(mapped).expect("remapped statement id")
}

#[track_caller]
fn remap_stmt_u32(id: u32, map: &[u32]) -> u32 {
    let stmt = crate::base::ir::StmtId::new(id).expect("statement id before release");
    remap_stmt_id(stmt, map).get()
}

fn empty_stmt() -> crate::base::ir::Stmt {
    crate::base::ir::Stmt {
        common: crate::base::ir::StmtCommon::default(),
        kind: crate::base::ir::StmtKind::ReturnVoid,
    }
}

fn remap_stmt_kind(stmt: &mut crate::base::ir::Stmt, value_map: &[u32]) {
    use crate::base::ir::StmtKind;
    match &mut stmt.kind {
        StmtKind::Assign { left, right } => {
            *left = remap_value_id(*left, value_map);
            *right = remap_value_id(*right, value_map);
        }
        StmtKind::Invoke { invoke_expr } => *invoke_expr = remap_value_id(*invoke_expr, value_map),
        StmtKind::If { condition_expr } => *condition_expr = remap_value_id(*condition_expr, value_map),
        StmtKind::Return { op } | StmtKind::Throw { op } => *op = remap_value_id(*op, value_map),
        StmtKind::ReturnVoid | StmtKind::Dummy { .. } | StmtKind::AliasTypeDefine(_) => {}
    }
}

fn remap_local_originals(
    originals: &std::collections::HashMap<crate::base::ir::ValueId, crate::base::ir::ValueId>,
    value_map: &[u32],
) -> std::collections::HashMap<crate::base::ir::ValueId, crate::base::ir::ValueId> {
    let mut remapped = std::collections::HashMap::with_capacity(originals.len());
    for (&local, &original) in originals {
        let Some(new_local) = value_map.get(local.get() as usize).copied().filter(|&id| id != RELEASED_IR_ID) else {
            continue;
        };
        let Some(new_original) = value_map.get(original.get() as usize).copied().filter(|&id| id != RELEASED_IR_ID) else {
            continue;
        };
        remapped.insert(crate::base::ir::ValueId::from(new_local), crate::base::ir::ValueId::from(new_original));
    }
    remapped
}

fn remap_value_data(value: &mut crate::base::ir::ValueData, value_map: &[u32], stmt_map: &[u32]) {
    use crate::base::ir::ValueData;
    match value {
        ValueData::Local(local) => {
            if let Some(stmt) = local.get_declaring_stmt() {
                local.set_declaring_stmt(Some(remap_stmt_id(stmt, stmt_map)));
            }
        }
        ValueData::Constant(_)
        | ValueData::StaticFieldRef { .. }
        | ValueData::ParameterRef { .. }
        | ValueData::ThisRef { .. }
        | ValueData::CaughtExceptionRef { .. }
        | ValueData::NewExpr { .. }
        | ValueData::StaticInvokeExpr { .. } => {}
        ValueData::ArrayRef { base, index } => {
            *base = remap_value_id(*base, value_map);
            *index = remap_value_id(*index, value_map);
        }
        ValueData::InstanceFieldRef { base, .. } | ValueData::ClosureFieldRef { base, .. } => {
            *base = remap_value_id(*base, value_map);
        }
        ValueData::GlobalRef { reference, .. } => {
            if let Some(reference) = reference {
                *reference = remap_value_id(*reference, value_map);
            }
        }
        ValueData::InstanceInvokeExpr { base, .. } => {
            *base = remap_value_id(*base, value_map);
        }
        ValueData::PtrInvokeExpr { ptr, .. } => {
            *ptr = remap_value_id(*ptr, value_map);
        }
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
            binop.op1 = remap_value_id(binop.op1, value_map);
            binop.op2 = remap_value_id(binop.op2, value_map);
        }
        ValueData::NewArrayExpr { size, .. } => *size = remap_value_id(*size, value_map),
        ValueData::DeleteExpr { field } => *field = remap_value_id(*field, value_map),
        ValueData::AwaitExpr { promise } => *promise = remap_value_id(*promise, value_map),
        ValueData::YieldExpr { yield_value } => *yield_value = remap_value_id(*yield_value, value_map),
        ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => {
            *op = remap_value_id(*op, value_map);
        }
        ValueData::PhiExpr(phi) => {
            for arg in phi.args.iter_mut() {
                *arg = remap_value_id(*arg, value_map);
            }
            for (arg, _) in phi.arg_to_block.iter_mut() {
                *arg = remap_value_id(*arg, value_map);
            }
        }
    }
}

struct IrCompactionMarks {
    value_map: Vec<u32>,
    stmt_map: Vec<u32>,
    value_stack: Vec<u32>,
    stmt_stack: Vec<u32>,
}

impl IrCompactionMarks {
    fn new(value_count: usize, stmt_count: usize) -> Self {
        Self {
            value_map: vec![RELEASED_IR_ID; value_count],
            stmt_map: vec![RELEASED_IR_ID; stmt_count],
            value_stack: Vec::new(),
            stmt_stack: Vec::new(),
        }
    }

    fn mark_value(&mut self, value: u32) {
        let index = value as usize;
        if index < self.value_map.len() && self.value_map[index] == RELEASED_IR_ID {
            self.value_map[index] = RELEASED_IR_MARK;
            self.value_stack.push(index as u32);
        }
    }

    fn mark_stmt(&mut self, stmt: u32) {
        let index = stmt as usize;
        if index < self.stmt_map.len() && self.stmt_map[index] == RELEASED_IR_ID {
            self.stmt_map[index] = RELEASED_IR_MARK;
            self.stmt_stack.push(index as u32);
        }
    }
}

fn finalize_ir_slots(slots: &mut [u32]) -> Vec<u32> {
    let mut old_ids: Vec<u32> = Vec::new();
    for (old_id, slot) in slots.iter_mut().enumerate() {
        if *slot == RELEASED_IR_MARK {
            *slot = old_ids.len() as u32;
            old_ids.push(old_id as u32);
        } else {
            *slot = RELEASED_IR_ID;
        }
    }
    old_ids
}

struct CompactedOperandTables {
    positions: Vec<u8>,
    stmt_entries: Vec<u32>,
    overflow: std::collections::HashMap<crate::base::ir::StmtId, u32>,
    spill: std::collections::HashMap<crate::base::ir::StmtId, (u32, u32)>,
}

fn compact_operand_tables(
    old_operand_positions: Vec<u8>,
    old_stmt_operand_entries: Vec<u32>,
    old_operand_overflow: std::collections::HashMap<crate::base::ir::StmtId, u32>,
    old_operand_spill: std::collections::HashMap<crate::base::ir::StmtId, (u32, u32)>,
    old_stmt_ids: &[u32],
) -> CompactedOperandTables {
    let mut new_operand_positions: Vec<u8> = vec![0];
    let mut new_stmt_operand_entries = vec![0u32; old_stmt_ids.len()];
    let mut new_overflow: std::collections::HashMap<crate::base::ir::StmtId, u32> = std::collections::HashMap::new();
    let mut new_spill: std::collections::HashMap<crate::base::ir::StmtId, (u32, u32)> = std::collections::HashMap::new();
    let mut words = Vec::new();
    for (new_index, &old_index) in old_stmt_ids.iter().enumerate() {
        let old_index = old_index as usize;
        let Some(&entry) = old_stmt_operand_entries.get(old_index) else {
            continue;
        };
        if entry == 0 {
            continue;
        }
        let old_stmt = crate::base::ir::StmtId::new(old_index as u32).expect("old stmt id");
        let (old_offset, word_count) = crate::base::ir::operand_positions::unpack_stmt_operand_entry(old_stmt, entry, &old_operand_overflow, &old_operand_spill);
        if old_offset == 0 {
            continue;
        }
        if crate::base::ir::operand_positions::decode_words(&old_operand_positions, old_offset, word_count, &mut words).is_some() {
            let new_offset = new_operand_positions.len();
            crate::base::ir::operand_positions::encode_words(&words, &mut new_operand_positions);
            let new_stmt = crate::base::ir::StmtId::new(new_index as u32).expect("new stmt id");
            new_stmt_operand_entries[new_index] = crate::base::ir::operand_positions::pack_stmt_operand_entry(new_stmt, new_offset, word_count, &mut new_overflow, &mut new_spill);
        }
    }
    CompactedOperandTables {
        positions: new_operand_positions,
        stmt_entries: new_stmt_operand_entries,
        overflow: new_overflow,
        spill: new_spill,
    }
}

fn compact_value_slab(values: &mut Vec<crate::base::ir::ValueData>, value_map: &[u32], stmt_map: &[u32], full_shrink: bool) {
    let mut write = 0usize;
    for read in 0..values.len() {
        if value_map[read] != RELEASED_IR_ID {
            if write != read {
                let live = std::mem::replace(&mut values[read], crate::base::ir::ValueData::ThisRef { type_id: 0 });
                values[write] = live;
            }
            write += 1;
        } else {
            values[read] = crate::base::ir::ValueData::ThisRef { type_id: 0 };
        }
    }
    values.truncate(write);
    shrink_ir_slab(values, full_shrink);
    for value in values.iter_mut() {
        remap_value_data(value, value_map, stmt_map);
    }
}

fn compact_invoke_args(values: &mut [crate::base::ir::ValueData], old_pool: &[crate::base::ir::ValueId], value_map: &[u32], full_shrink: bool) -> Vec<crate::base::ir::ValueId> {
    let mut pool: Vec<crate::base::ir::ValueId> = Vec::new();
    for value in values.iter_mut() {
        let invoke = match value {
            crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } | crate::base::ir::ValueData::StaticInvokeExpr { invoke } | crate::base::ir::ValueData::PtrInvokeExpr { invoke, .. } => {
                invoke
            }
            _ => continue,
        };
        let old = &old_pool[invoke.args.range()];
        let start = pool.len() as u32;
        pool.reserve(old.len());
        for &arg in old {
            pool.push(remap_value_id(arg, value_map));
        }
        invoke.args = InvokeArgsSpan { start, len: old.len() as u32 };
    }
    shrink_ir_slab(&mut pool, full_shrink);
    pool
}

fn compact_stmt_slab(stmts: &mut Vec<crate::base::ir::Stmt>, value_map: &[u32], stmt_map: &[u32], full_shrink: bool) {
    let mut write = 0usize;
    for read in 0..stmts.len() {
        if stmt_map[read] != RELEASED_IR_ID {
            if write != read {
                let live = std::mem::replace(&mut stmts[read], empty_stmt());
                stmts[write] = live;
            }
            write += 1;
        } else {
            stmts[read] = empty_stmt();
        }
    }
    stmts.truncate(write);
    shrink_ir_slab(stmts, full_shrink);
    for stmt in stmts.iter_mut() {
        remap_stmt_kind(stmt, value_map);
    }
}

fn compact_alias_type_defines(stmts: &mut [crate::base::ir::Stmt], old: Vec<crate::base::ir::AliasTypeDefineData>) -> Vec<crate::base::ir::AliasTypeDefineData> {
    let mut compacted = Vec::new();
    for stmt in stmts {
        if let crate::base::ir::StmtKind::AliasTypeDefine(index) = &mut stmt.kind {
            let data = old[*index as usize].clone();
            *index = u32::try_from(compacted.len()).expect("alias type define count exceeds u32");
            compacted.push(data);
        }
    }
    compacted
}

type UsedStmtMap = std::collections::HashMap<crate::base::ir::ValueId, Box<Vec<crate::base::ir::StmtId>>>;

struct CompactedSideTables {
    used_stmts: UsedStmtMap,
    pending_invoke_positions: Vec<(crate::base::ir::ValueId, crate::base::position::FullPosition)>,
    operand_shape_rewrites: Vec<crate::base::ir::OperandShapeChange>,
}

fn compact_arena_side_tables(
    used_stmts: UsedStmtMap,
    pending_invoke_positions: Vec<(crate::base::ir::ValueId, crate::base::position::FullPosition)>,
    operand_shape_rewrites: Vec<crate::base::ir::OperandShapeChange>,
    value_map: &[u32],
    stmt_map: &[u32],
) -> CompactedSideTables {
    let mut new_used_stmts: UsedStmtMap = std::collections::HashMap::new();
    for (value, used) in used_stmts {
        let mapped_value = value_map.get(value.get() as usize).copied().unwrap_or(RELEASED_IR_ID);
        if mapped_value == RELEASED_IR_ID {
            continue;
        }
        let mapped_stmts: Vec<crate::base::ir::StmtId> = used
            .iter()
            .filter_map(|stmt| {
                let mapped = stmt_map.get(stmt.get() as usize).copied().unwrap_or(RELEASED_IR_ID);
                (mapped != RELEASED_IR_ID).then(|| crate::base::ir::StmtId::new(mapped).expect("used stmt id"))
            })
            .collect();
        if !mapped_stmts.is_empty() {
            new_used_stmts.insert(crate::base::ir::ValueId::new(mapped_value).expect("used value id"), Box::new(mapped_stmts));
        }
    }
    let mut new_pending_invoke_positions = Vec::with_capacity(pending_invoke_positions.len());
    for (value, position) in pending_invoke_positions {
        let mapped = value_map.get(value.get() as usize).copied().unwrap_or(RELEASED_IR_ID);
        if mapped != RELEASED_IR_ID {
            new_pending_invoke_positions.push((crate::base::ir::ValueId::new(mapped).expect("pending invoke value id"), position));
        }
    }
    let mut new_operand_shape_rewrites = Vec::with_capacity(operand_shape_rewrites.len());
    for mut change in operand_shape_rewrites {
        let mapped = value_map.get(change.value.get() as usize).copied().unwrap_or(RELEASED_IR_ID);
        if mapped != RELEASED_IR_ID {
            change.value = crate::base::ir::ValueId::new(mapped).expect("operand rewrite value id");
            new_operand_shape_rewrites.push(change);
        }
    }
    CompactedSideTables {
        used_stmts: new_used_stmts,
        pending_invoke_positions: new_pending_invoke_positions,
        operand_shape_rewrites: new_operand_shape_rewrites,
    }
}

impl Scene {
    pub(super) fn collect_module_ir_scope(&self, module_id: i32) -> Option<ModuleIrScope> {
        let module = self.modules.get(module_id as usize)?;
        let file_ids: std::collections::HashSet<i32> = module.get_file_sig_ids().iter().copied().collect();
        if file_ids.is_empty() {
            return None;
        }

        let mut class_ids: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut namespace_ids: Vec<u32> = Vec::new();
        for &file_id in &file_ids {
            let Some(file) = self.registry.file_sig_canonicalizer.get_model(file_id as usize) else {
                continue;
            };
            for &class_id in file.get_top_class_sig_ids() {
                class_ids.insert(class_id as usize);
            }
            if file.default_class_id >= 0 {
                class_ids.insert(file.default_class_id as usize);
            }
            namespace_ids.extend(file.get_top_namespace_sig_ids().iter().copied());
        }
        let mut visited_namespaces: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(namespace_id) = namespace_ids.pop() {
            if !visited_namespaces.insert(namespace_id) {
                continue;
            }
            let Some(namespace) = self.registry.namespace_sig_canonicalizer.get_model(namespace_id as usize) else {
                continue;
            };
            for &class_id in &namespace.top_class_sig_ids {
                class_ids.insert(class_id as usize);
            }
            if namespace.default_class_sig_id >= 0 {
                class_ids.insert(namespace.default_class_sig_id as usize);
            }
            namespace_ids.extend(namespace.top_namespace_sig_ids.iter().copied());
        }
        for class_id in 0..self.registry.class_sig_canonicalizer.size() {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model(class_id) else {
                continue;
            };
            if file_ids.contains(&class.get_declaring_file_id()) {
                class_ids.insert(class_id);
            }
        }
        class_ids.retain(|class_id| self.registry.class_sig_canonicalizer.get_model(*class_id).is_some());

        let mut method_ids: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for &class_id in &class_ids {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model(class_id) else {
                continue;
            };
            self.collect_class_method_ids(class, &mut method_ids);
        }
        for method_id in 0..self.registry.method_sig_canonicalizer.size() {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model(method_id) else {
                continue;
            };
            if class_ids.contains(&(method.get_declaring_class_id().max(0) as usize)) {
                method_ids.insert(method_id);
            }
        }
        method_ids.retain(|method_id| self.registry.method_sig_canonicalizer.get_model(*method_id).is_some());

        let mut cfg_ids: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for &method_id in &method_ids {
            let cfg_id = self
                .registry
                .method_sig_canonicalizer
                .get_model(method_id)
                .and_then(|method| method.get_body())
                .and_then(|body| body.get_cfg());
            let Some(cfg_id) = cfg_id else {
                continue;
            };
            if (cfg_id as usize) < self.cfgs.len() {
                cfg_ids.insert(cfg_id as usize);
            }
        }

        let mut field_ids: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for field_id in 0..self.registry.field_sig_canonicalizer.size() {
            let Some(field) = self.registry.field_sig_canonicalizer.get_model(field_id) else {
                continue;
            };
            if class_ids.contains(&(field.get_declaring_class_id().max(0) as usize)) {
                field_ids.insert(field_id);
            }
        }

        Some(ModuleIrScope {
            file_ids: file_ids.into_iter().collect(),
            class_ids: class_ids.into_iter().collect(),
            method_ids: method_ids.into_iter().collect(),
            field_ids: field_ids.into_iter().collect(),
            cfg_ids: cfg_ids.into_iter().collect(),
        })
    }

    fn collect_class_method_ids(&self, class: &crate::model::ark_class::ArkClass, method_ids: &mut std::collections::HashSet<usize>) {
        for method in class.get_methods(&self.registry, true) {
            let Some(method_id) = method.get_method_sig_id() else {
                continue;
            };
            method_ids.insert(method_id as usize);
        }
        for method_id in [class.default_method_sig_id, class.instance_init_method_sig_id, class.static_init_method_sig_id].into_iter().flatten() {
            method_ids.insert(method_id as usize);
        }
    }

    pub(super) fn release_module_ir_scope(&mut self, scope: &ModuleIrScope) -> IrReleaseStats {
        let mut stats = IrReleaseStats::default();
        for &method_id in &scope.method_ids {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model_mut(method_id) else {
                continue;
            };
            if method.body.is_some() || method.captured_globals.is_some() {
                method.body = None;
                method.captured_globals = None;
                stats.methods += 1;
            }
        }
        for &cfg_id in &scope.cfg_ids {
            if self.clear_cfg_slot(cfg_id) {
                stats.cfgs += 1;
            }
        }
        for &field_id in &scope.field_ids {
            let Some(field) = self.registry.field_sig_canonicalizer.get_model_mut(field_id) else {
                continue;
            };
            if !field.initializer.is_empty() {
                field.initializer.clear();
                field.initializer.shrink_to_fit();
            }
        }
        for &class_id in &scope.class_ids {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model_mut(class_id) else {
                continue;
            };
            let Some(defaults) = class.parameter_property_defaults.as_mut() else {
                continue;
            };
            defaults.clear();
            defaults.shrink_to_fit();
        }
        stats
    }

    fn clear_cfg_slot(&mut self, cfg_id: usize) -> bool {
        let Some(cfg) = self.cfgs.get_mut(cfg_id) else {
            return false;
        };
        let live = !cfg.blocks.is_empty()
            || !cfg.block_order.is_empty()
            || cfg.starting_stmt.is_some()
            || !cfg.def_use_chains.is_empty()
            || !cfg.removed_blocks.is_empty()
            || !cfg.traps.is_empty()
            || !cfg.switches.is_empty()
            || !cfg.try_regions.is_empty();
        if !live {
            return false;
        }
        let id = cfg.id;
        *cfg = Cfg::default();
        cfg.id = id;
        self.released_cfg_slots += 1;
        true
    }

    pub(super) fn remove_module_models(&mut self, module_id: i32, scope: &ModuleIrScope) -> usize {
        let mut released = 0;
        for &file_id in &scope.file_ids {
            let live = self.registry.file_sig_canonicalizer.get_model_mut(file_id as usize);
            if let Some(file) = live {
                file.source_code = None;
                file.line_starts = None;
            }
            if self.registry.file_sig_canonicalizer.archive_model(file_id as usize) {
                released += 1;
            }
        }
        let file_ids: std::collections::HashSet<i32> = scope.file_ids.iter().copied().collect();
        self.built_file_order.retain(|file_id| !file_ids.contains(file_id));
        for &method_id in &scope.method_ids {
            if let Some(method) = self.registry.method_sig_canonicalizer.get_model_mut(method_id) {
                method.source_code = None;
                method.impl_origin_full_position = None;
                method.declare_origin_full_positions = None;
                method.base.metadata = None;
            }
            self.registry.method_sig_canonicalizer.archive_model(method_id);
        }
        let empty_class_method_index = crate::model::method_name_index::MethodNameIndex::shared_empty();
        for &class_id in &scope.class_ids {
            if let Some(class) = self.registry.class_sig_canonicalizer.get_model_mut(class_id) {
                class.source_code = None;
                class.origin_full_position = None;
                class.base.metadata = None;
                let nonstatic: Vec<u32> = class.method_name_index.values().flat_map(|ids| ids.iter().map(|id| id.get())).collect();
                let static_ids: Vec<u32> = class.static_method_name_index.values().flat_map(|ids| ids.iter().map(|id| id.get())).collect();
                self.registry.archived_class_methods.record(class_id, &nonstatic, &static_ids);
                class.method_name_index = std::sync::Arc::clone(&empty_class_method_index);
                class.static_method_name_index = std::sync::Arc::clone(&empty_class_method_index);
            }
            self.registry.class_sig_canonicalizer.archive_model(class_id);
        }
        for &field_id in &scope.field_ids {
            if let Some(field) = self.registry.field_sig_canonicalizer.get_model_mut(field_id) {
                field.source_code = None;
                field.base.metadata = None;
            }
            self.registry.field_sig_canonicalizer.archive_model(field_id);
        }
        if let Some(slot) = self.modules.get_mut(module_id as usize) {
            slot.clear_files();
            slot.set_load_state(crate::model::ark_module::LOAD_STATE_NOT_LOADED);
        }
        released
    }

    /// Retires temporary method signatures that no retained IR value or canonical type can reach.
    ///
    /// Temp ids embedded in live invokes and in formal/temp `TypeData` stay resolvable; ids only
    /// referenced by released module IR become tombstones and the payload list shrinks to live rows.
    pub(crate) fn retire_released_temp_signatures(&mut self) -> usize {
        let mut keep: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut keep_class: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut keep_field: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for value in &self.ir_arena.values {
            collect_temp_signature_references(value, &mut keep, &mut keep_field);
        }
        self.registry.type_canonicalizer.for_each_formal(|ty| {
            collect_temp_method_references(ty, &mut keep);
            collect_temp_class_references(ty, &mut keep_class);
        });
        self.registry.type_canonicalizer.for_each_temp(|ty| {
            collect_temp_method_references(ty, &mut keep);
            collect_temp_class_references(ty, &mut keep_class);
        });
        for id in 0..self.registry.method_sig_canonicalizer.size() {
            let Some(signature) = self.registry.method_sig_canonicalizer.get_ref(id) else {
                continue;
            };
            if let Some(temp) = signature.declaring_class_temp_sig_id {
                keep_class.insert(temp as usize);
            }
        }
        self.registry.temp_method_sig_canonicalizer.for_each_live(|signature| {
            if let Some(temp) = signature.declaring_class_temp_sig_id {
                keep_class.insert(temp as usize);
            }
        });
        for id in 0..self.registry.field_sig_canonicalizer.size() {
            let Some(signature) = self.registry.field_sig_canonicalizer.get_ref(id) else {
                continue;
            };
            if let Some(temp) = signature.declaring_class_temp_sig_id {
                keep_class.insert(temp as usize);
            }
        }
        self.registry.temp_field_sig_canonicalizer.for_each_live(|signature| {
            if let Some(temp) = signature.declaring_class_temp_sig_id {
                keep_class.insert(temp as usize);
            }
        });
        let retired_method = self.registry.temp_method_sig_canonicalizer.retire_unreferenced(|id| keep.contains(&id));
        let retired_class = self.registry.temp_class_sig_canonicalizer.retire_unreferenced(|id| keep_class.contains(&id));
        let retired_field = self.registry.temp_field_sig_canonicalizer.retire_unreferenced(|id| keep_field.contains(&id));
        retired_method + retired_class + retired_field
    }

    pub(super) fn dispose_module_records(&mut self, module_id: i32) -> usize {
        let Some(scope) = self.collect_module_ir_scope(module_id) else {
            return 0;
        };
        self.release_module_ir_scope(&scope);
        let released = self.remove_module_models(module_id, &scope);
        self.retire_released_temp_signatures();
        released
    }

    pub(super) fn compact_released_ir(&mut self) -> IrReleaseStats {
        self.compact_released_ir_with(true)
    }

    pub(super) fn compact_released_ir_with(&mut self, full_shrink: bool) -> IrReleaseStats {
        let old_value_count = self.ir_arena.values.len();
        let old_stmt_count = self.ir_arena.stmts.len();
        if old_value_count == 0 && old_stmt_count == 0 {
            return IrReleaseStats::default();
        }
        let mut marks = self.mark_live_ir();
        let old_value_ids = finalize_ir_slots(&mut marks.value_map);
        let old_stmt_ids = finalize_ir_slots(&mut marks.stmt_map);
        if old_value_ids.len() == old_value_count && old_stmt_ids.len() == old_stmt_count {
            return IrReleaseStats::default();
        }
        let value_map = marks.value_map;
        let stmt_map = marks.stmt_map;

        let invoke_pairs = self.collect_compacted_invoke_pairs(&old_value_ids);
        let had_invoke_index = self.ir_arena.invoke_position_index.is_some();
        let old_arena = std::mem::take(&mut self.ir_arena);
        let IrArena {
            mut values,
            mut stmts,
            invoke_args: old_invoke_args,
            used_stmts,
            strings,
            local_original_values: old_local_originals,
            pending_invoke_positions,
            invoke_position_index: _,
            operand_positions: old_operand_positions,
            stmt_operand_entries: old_stmt_operand_entries,
            operand_positions_count_overflow: old_operand_overflow,
            stmt_operand_spill: old_operand_spill,
            operand_shape_rewrites,
            alias_type_defines: old_alias_type_defines,
        } = old_arena;

        let operand_tables = compact_operand_tables(old_operand_positions, old_stmt_operand_entries, old_operand_overflow, old_operand_spill, &old_stmt_ids);
        compact_value_slab(&mut values, &value_map, &stmt_map, full_shrink);
        compact_stmt_slab(&mut stmts, &value_map, &stmt_map, full_shrink);
        let local_original_values = remap_local_originals(&old_local_originals, &value_map);
        let alias_type_defines = compact_alias_type_defines(&mut stmts, old_alias_type_defines);
        let invoke_args = compact_invoke_args(&mut values, &old_invoke_args, &value_map, full_shrink);
        self.remap_compacted_cfgs(&value_map, &stmt_map);
        self.rebuild_cfg_stmt_pool();
        self.remap_compacted_models(&value_map, &stmt_map);
        let side_tables = compact_arena_side_tables(used_stmts, pending_invoke_positions, operand_shape_rewrites, &value_map, &stmt_map);
        let new_invoke_position_index = if had_invoke_index || !invoke_pairs.is_empty() {
            Some(crate::base::ir::InvokePositionIndex::build(&invoke_pairs))
        } else {
            None
        };
        self.ir_arena = IrArena {
            values,
            stmts,
            invoke_args,
            used_stmts: side_tables.used_stmts,
            strings,
            local_original_values,
            pending_invoke_positions: side_tables.pending_invoke_positions,
            invoke_position_index: new_invoke_position_index,
            operand_positions: operand_tables.positions,
            stmt_operand_entries: operand_tables.stmt_entries,
            operand_positions_count_overflow: operand_tables.overflow,
            stmt_operand_spill: operand_tables.spill,
            operand_shape_rewrites: side_tables.operand_shape_rewrites,
            alias_type_defines,
        };
        self.remap_compacted_comments(&stmt_map);
        self.rebuild_local_name_index();
        self.ir_compaction_epoch = self.ir_compaction_epoch.wrapping_add(1);
        IrReleaseStats {
            values: old_value_count - old_value_ids.len(),
            stmts: old_stmt_count - old_stmt_ids.len(),
            ..IrReleaseStats::default()
        }
    }

    fn mark_live_ir(&self) -> IrCompactionMarks {
        let mut marks = IrCompactionMarks::new(self.ir_arena.values.len(), self.ir_arena.stmts.len());
        self.mark_ir_roots(&mut marks);
        self.propagate_ir_marks(&mut marks);
        marks
    }

    fn mark_ir_roots(&self, marks: &mut IrCompactionMarks) {
        self.mark_method_roots(marks);
        self.mark_class_roots(marks);
        self.mark_field_roots(marks);
        self.mark_cfg_roots(marks);
    }

    fn mark_method_roots(&self, marks: &mut IrCompactionMarks) {
        for method_id in 0..self.registry.method_sig_canonicalizer.size() {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model(method_id) else {
                continue;
            };
            if let Some(body) = method.get_body() {
                mark_body_roots(body, marks);
            }
            let Some(globals) = method.captured_globals.as_deref() else {
                continue;
            };
            for &value in globals.values() {
                marks.mark_value(value);
            }
        }
    }

    fn mark_class_roots(&self, marks: &mut IrCompactionMarks) {
        for class_id in 0..self.registry.class_sig_canonicalizer.size() {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model(class_id) else {
                continue;
            };
            let Some(defaults) = &class.parameter_property_defaults else {
                continue;
            };
            for &value in defaults.values() {
                marks.mark_value(value);
            }
        }
    }

    fn mark_field_roots(&self, marks: &mut IrCompactionMarks) {
        for field_id in 0..self.registry.field_sig_canonicalizer.size() {
            let Some(field) = self.registry.field_sig_canonicalizer.get_model(field_id) else {
                continue;
            };
            for &stmt in &field.initializer {
                marks.mark_stmt(stmt);
            }
        }
    }

    fn mark_cfg_roots(&self, marks: &mut IrCompactionMarks) {
        for cfg in &self.cfgs {
            for &stmt in cfg.blocks.iter().flat_map(|block| block.stmts.iter()) {
                marks.mark_stmt(stmt.get());
            }
            if let Some(stmt) = cfg.starting_stmt {
                marks.mark_stmt(stmt.get());
            }
            for region in &cfg.switches {
                marks.mark_value(region.expression.get());
            }
        }
    }

    fn propagate_ir_marks(&self, marks: &mut IrCompactionMarks) {
        while !marks.stmt_stack.is_empty() || !marks.value_stack.is_empty() {
            while let Some(stmt_id) = marks.stmt_stack.pop() {
                self.propagate_stmt_marks(stmt_id, marks);
            }
            while let Some(value_id) = marks.value_stack.pop() {
                self.propagate_value_marks(value_id, marks);
            }
        }
    }

    fn propagate_stmt_marks(&self, stmt_id: u32, marks: &mut IrCompactionMarks) {
        match &self.ir_arena.stmts[stmt_id as usize].kind {
            crate::base::ir::StmtKind::Assign { left, right } => {
                marks.mark_value(left.get());
                marks.mark_value(right.get());
            }
            crate::base::ir::StmtKind::Invoke { invoke_expr } => marks.mark_value(invoke_expr.get()),
            crate::base::ir::StmtKind::If { condition_expr } => marks.mark_value(condition_expr.get()),
            crate::base::ir::StmtKind::Return { op } | crate::base::ir::StmtKind::Throw { op } => marks.mark_value(op.get()),
            crate::base::ir::StmtKind::ReturnVoid | crate::base::ir::StmtKind::Dummy { .. } | crate::base::ir::StmtKind::AliasTypeDefine(_) => {}
        }
    }

    fn propagate_value_marks(&self, value_id: u32, marks: &mut IrCompactionMarks) {
        use crate::base::ir::ValueData;
        match &self.ir_arena.values[value_id as usize] {
            ValueData::Local(local) => self.propagate_local_value_marks(value_id, local, marks),
            ValueData::ArrayRef { base, index } => {
                marks.mark_value(base.get());
                marks.mark_value(index.get());
            }
            ValueData::InstanceFieldRef { base, .. } | ValueData::ClosureFieldRef { base, .. } => marks.mark_value(base.get()),
            ValueData::GlobalRef { reference, .. } => self.propagate_global_reference_marks(reference, marks),
            ValueData::InstanceInvokeExpr { base, invoke } | ValueData::PtrInvokeExpr { ptr: base, invoke } => {
                marks.mark_value(base.get());
                self.propagate_args_marks(self.ir_arena.invoke_args_of(invoke), marks);
            }
            ValueData::StaticInvokeExpr { invoke } => self.propagate_args_marks(self.ir_arena.invoke_args_of(invoke), marks),
            ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
                marks.mark_value(binop.op1.get());
                marks.mark_value(binop.op2.get());
            }
            ValueData::NewArrayExpr { size, .. } => marks.mark_value(size.get()),
            ValueData::DeleteExpr { field } => marks.mark_value(field.get()),
            ValueData::AwaitExpr { promise } => marks.mark_value(promise.get()),
            ValueData::YieldExpr { yield_value } => marks.mark_value(yield_value.get()),
            ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => marks.mark_value(op.get()),
            ValueData::PhiExpr(phi) => self.propagate_phi_marks(&phi.args, &phi.arg_to_block, marks),
            ValueData::Constant(_)
            | ValueData::StaticFieldRef { .. }
            | ValueData::ParameterRef { .. }
            | ValueData::ThisRef { .. }
            | ValueData::CaughtExceptionRef { .. }
            | ValueData::NewExpr { .. } => {}
        }
    }

    fn propagate_args_marks(&self, args: &[crate::base::ir::ValueId], marks: &mut IrCompactionMarks) {
        for &arg in args {
            marks.mark_value(arg.get());
        }
    }

    fn propagate_phi_marks(&self, args: &[crate::base::ir::ValueId], arg_to_block: &[(crate::base::ir::ValueId, crate::base::ids::BlockId)], marks: &mut IrCompactionMarks) {
        for &arg in args {
            marks.mark_value(arg.get());
        }
        for &(arg, _) in arg_to_block {
            marks.mark_value(arg.get());
        }
    }

    fn propagate_local_value_marks(&self, value_id: u32, local: &crate::base::ir::LocalData, marks: &mut IrCompactionMarks) {
        if let Some(original) = self.ir_arena.local_original_value(crate::base::ir::ValueId::from(value_id)) {
            marks.mark_value(original.get());
        }
        if let Some(stmt) = local.get_declaring_stmt() {
            marks.mark_stmt(stmt.get());
        }
    }

    fn propagate_global_reference_marks(&self, reference: &Option<crate::base::ir::ValueId>, marks: &mut IrCompactionMarks) {
        if let Some(reference) = reference {
            marks.mark_value(reference.get());
        }
    }

    fn collect_compacted_invoke_pairs(&self, old_value_ids: &[u32]) -> Vec<(crate::base::ir::ValueId, crate::base::position::FullPosition)> {
        let mut invoke_pairs: Vec<(crate::base::ir::ValueId, crate::base::position::FullPosition)> = Vec::new();
        for (new_id, &old_id) in old_value_ids.iter().enumerate() {
            if !matches!(
                self.ir_arena.values[old_id as usize],
                crate::base::ir::ValueData::InstanceInvokeExpr { .. } | crate::base::ir::ValueData::StaticInvokeExpr { .. } | crate::base::ir::ValueData::PtrInvokeExpr { .. }
            ) {
                continue;
            }
            let old_value = crate::base::ir::ValueId::new(old_id).expect("old value id");
            if let Some(position) = self.ir_arena.get_invoke_full_position(old_value) {
                invoke_pairs.push((crate::base::ir::ValueId::new(new_id as u32).expect("new value id"), position));
            }
        }
        invoke_pairs
    }

    fn remap_compacted_cfgs(&mut self, value_map: &[u32], stmt_map: &[u32]) {
        for cfg in &mut self.cfgs {
            for stmt in cfg.blocks.iter_mut().flat_map(|block| block.stmts.iter_mut()) {
                *stmt = remap_stmt_id(*stmt, stmt_map);
            }
            if let Some(stmt) = cfg.starting_stmt {
                cfg.starting_stmt = Some(remap_stmt_id(stmt, stmt_map));
            }
            for region in &mut cfg.switches {
                region.expression = remap_value_id(region.expression, value_map);
            }
            remap_cfg_def_use_chains(cfg, value_map, stmt_map);
        }
    }

    fn remap_compacted_models(&mut self, value_map: &[u32], stmt_map: &[u32]) {
        self.remap_compacted_method_models(value_map, stmt_map);
        self.remap_compacted_class_models(value_map);
        self.remap_compacted_field_models(stmt_map);
    }

    fn remap_compacted_method_models(&mut self, value_map: &[u32], stmt_map: &[u32]) {
        for method_id in 0..self.registry.method_sig_canonicalizer.size() {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model_mut(method_id) else {
                continue;
            };
            if let Some(body_arc) = method.body.as_mut() {
                let body = std::sync::Arc::make_mut(body_arc);
                remap_body_value_ids(body, value_map, stmt_map);
            }
            let Some(globals) = method.captured_globals.as_deref_mut() else {
                continue;
            };
            for value in globals.values_mut() {
                *value = remap_value_u32(*value, value_map);
            }
        }
    }

    fn remap_compacted_class_models(&mut self, value_map: &[u32]) {
        for class_id in 0..self.registry.class_sig_canonicalizer.size() {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model_mut(class_id) else {
                continue;
            };
            let Some(defaults) = class.parameter_property_defaults.as_mut() else {
                continue;
            };
            for value in defaults.values_mut() {
                *value = remap_value_u32(*value, value_map);
            }
        }
    }

    fn remap_compacted_field_models(&mut self, stmt_map: &[u32]) {
        for field_id in 0..self.registry.field_sig_canonicalizer.size() {
            let Some(field) = self.registry.field_sig_canonicalizer.get_model_mut(field_id) else {
                continue;
            };
            if field.initializer.is_empty() {
                continue;
            }
            for stmt in &mut field.initializer {
                *stmt = remap_stmt_u32(*stmt, stmt_map);
            }
        }
    }

    fn remap_compacted_comments(&mut self, stmt_map: &[u32]) {
        if self.stmt_leading_comments.is_empty() {
            return;
        }
        let old_comments = std::mem::take(&mut self.stmt_leading_comments);
        let mut new_comments = std::collections::HashMap::new();
        for (old_stmt, comments) in old_comments {
            let Some(&mapped) = stmt_map.get(old_stmt as usize) else {
                continue;
            };
            if mapped == RELEASED_IR_ID {
                continue;
            }
            new_comments.insert(mapped, comments);
        }
        self.stmt_leading_comments = new_comments;
    }

    /// Releases the IR owned by a module while keeping its file, class and method models.
    ///
    /// Method bodies, CFG slabs, field initializer references and arena entries without a
    /// live owner are dropped; surviving value and statement ids are renumbered. Cached
    /// `ValueId` and `StmtId` values from before the call are not valid afterwards.
    pub fn release_module_ir(&mut self, module_id: i32) -> IrReleaseStats {
        let Some(scope) = self.collect_module_ir_scope(module_id) else {
            return IrReleaseStats::default();
        };
        let mut stats = self.release_module_ir_scope(&scope);
        stats.merge(self.compact_released_ir());
        let retired_temp = self.retire_released_temp_signatures();
        if stats.methods > 0 || stats.values > 0 || stats.stmts > 0 || retired_temp > 0 {
            crate::dfx::statistics::release_free_memory();
        }
        stats
    }
}

fn mark_body_roots(body: &crate::model::ark_body::ArkBody, marks: &mut IrCompactionMarks) {
    for &value in body.locals.values() {
        marks.mark_value(value);
    }
    if let Some(globals) = &body.used_globals {
        for &value in globals.values() {
            marks.mark_value(value);
        }
    }
    if let Some(aliases) = &body.alias_type_map {
        for &(_, stmt) in aliases.values() {
            marks.mark_stmt(stmt);
        }
    }
}

fn collect_temp_signature_references(value: &crate::base::ir::ValueData, keep: &mut std::collections::HashSet<usize>, keep_field: &mut std::collections::HashSet<usize>) {
    match value {
        crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } | crate::base::ir::ValueData::StaticInvokeExpr { invoke } | crate::base::ir::ValueData::PtrInvokeExpr { invoke, .. } => {
            if let Some(id) = invoke.temp_method_sig_id {
                keep.insert(id as usize);
            }
        }
        crate::base::ir::ValueData::InstanceFieldRef { field, .. } | crate::base::ir::ValueData::StaticFieldRef { field } => {
            if let Some(id) = field.temp_sig() {
                keep_field.insert(id.get() as usize);
            }
        }
        _ => {}
    }
}

fn remap_cfg_def_use_chains(cfg: &mut crate::graph::cfg::Cfg, value_map: &[u32], stmt_map: &[u32]) {
    if cfg.def_use_chains.is_empty() {
        return;
    }
    let chains = std::mem::take(&mut cfg.def_use_chains);
    cfg.def_use_chains = chains
        .into_iter()
        .filter_map(|mut chain| {
            let value = value_map.get(chain.value as usize).copied().unwrap_or(RELEASED_IR_ID);
            let def = stmt_map.get(chain.def as usize).copied().unwrap_or(RELEASED_IR_ID);
            let use_stmt = stmt_map.get(chain.r#use as usize).copied().unwrap_or(RELEASED_IR_ID);
            if value == RELEASED_IR_ID || def == RELEASED_IR_ID || use_stmt == RELEASED_IR_ID {
                return None;
            }
            chain.value = value;
            chain.def = def;
            chain.r#use = use_stmt;
            Some(chain)
        })
        .collect();
}

fn remap_body_value_ids(body: &mut crate::model::ark_body::ArkBody, value_map: &[u32], stmt_map: &[u32]) {
    for value in body.locals.values_mut() {
        *value = remap_value_u32(*value, value_map);
    }
    if let Some(globals) = body.used_globals.as_mut() {
        for value in globals.values_mut() {
            *value = remap_value_u32(*value, value_map);
        }
    }
    if let Some(aliases) = body.alias_type_map.as_mut() {
        for (_, (_, stmt)) in aliases.iter_mut() {
            *stmt = remap_stmt_u32(*stmt, stmt_map);
        }
    }
}
