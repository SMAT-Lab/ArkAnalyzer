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

use crate::base::ir::{IrArena, StmtId, StmtKind, ValueData, ValueId};
use crate::graph::cfg::{BlockId, Cfg};
use crate::graph::dominance::{DominanceFinder, DominanceTree};
use crate::model::ark_body::ArkBody;
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, Default)]
pub struct SsaResult {
    /// Blocks that end up holding `PhiExpr` assignments, mapped to the original local names
    /// in statement order.
    pub phi_blocks: HashMap<BlockId, Vec<String>>,
    /// Number of local definitions that were replaced by versioned locals.
    pub renamed_locals: usize,
}

/// Port of mainline `StaticSingleAssignmentFormer.transformBody`: collect local definitions,
/// place phis on the dominance frontiers, prune phis that only receive one predecessor argument,
/// then rename uses and definitions in dominance-tree order.
pub fn transform_body(body: &mut ArkBody, cfg: &mut Cfg, arena: &mut IrArena) -> SsaResult {
    let originals: Vec<ValueId> = body.get_locals().values().map(|&local| ValueId::from(local)).collect();
    let (result, new_locals) = Former::new(cfg, arena, originals).run();
    body.locals.clear();
    for local in new_locals {
        if let ValueData::Local(data) = arena.value(local) {
            body.locals.insert(data.name_id, local.get());
        }
    }
    result
}

/// Compatibility entry point for callers that only hold a CFG and arena. The original locals
/// are recovered from their first appearance in block order; [`transform_body`] is preferred
/// because mainline iterates the body's local map when it places phi statements.
pub fn transform_to_ssa(cfg: &mut Cfg, arena: &mut IrArena) -> SsaResult {
    let originals = locals_in_cfg(cfg, arena);
    Former::new(cfg, arena, originals).run().0
}

fn locals_in_cfg(cfg: &Cfg, arena: &IrArena) -> Vec<ValueId> {
    let mut seen = HashSet::new();
    let mut locals = Vec::new();
    let ordered: Vec<BlockId> = if cfg.block_order.is_empty() {
        (0..cfg.blocks.len()).filter_map(|index| BlockId::new(u32::try_from(index).ok()?)).collect()
    } else {
        cfg.block_order.to_vec()
    };
    let mut uses = Vec::new();
    for block in ordered {
        for &stmt in &cfg.blocks[block.get() as usize].stmts {
            collect_stmt_locals(arena, stmt, &mut uses, &mut seen, &mut locals);
        }
    }
    locals
}

fn collect_stmt_locals(arena: &IrArena, stmt: StmtId, uses: &mut Vec<ValueId>, seen: &mut HashSet<ValueId>, locals: &mut Vec<ValueId>) {
    if let Some(def) = arena.stmt_def(stmt)
        && matches!(arena.value(def), ValueData::Local(_))
        && seen.insert(def)
    {
        locals.push(def);
    }
    uses.clear();
    arena.stmt_uses(stmt, uses);
    locals.extend(uses.iter().copied().filter(|&id| matches!(arena.value(id), ValueData::Local(_)) && seen.insert(id)));
}

struct Former<'a> {
    cfg: &'a mut Cfg,
    arena: &'a mut IrArena,
    originals: Vec<ValueId>,
    original_set: HashSet<ValueId>,
    original_by_name: HashMap<String, ValueId>,
    block_to_defs: HashMap<BlockId, HashSet<ValueId>>,
    local_to_blocks: IndexMap<ValueId, Vec<BlockId>>,
    block_to_phi_stmts: IndexMap<BlockId, Vec<StmtId>>,
    local_to_name_stack: HashMap<ValueId, Vec<ValueId>>,
    new_locals: Vec<ValueId>,
    next_free_idx: u32,
}

impl<'a> Former<'a> {
    fn new(cfg: &'a mut Cfg, arena: &'a mut IrArena, originals: Vec<ValueId>) -> Self {
        let original_set: HashSet<ValueId> = originals.iter().copied().collect();
        let mut original_by_name = HashMap::new();
        let mut local_to_name_stack = HashMap::new();
        for &local in &originals {
            if let ValueData::Local(data) = arena.value(local) {
                original_by_name.entry(arena.strings.get(data.name_id).to_string()).or_insert(local);
            }
            local_to_name_stack.insert(local, Vec::new());
        }
        let new_locals = originals.clone();
        Self {
            cfg,
            arena,
            originals,
            original_set,
            original_by_name,
            block_to_defs: HashMap::new(),
            local_to_blocks: IndexMap::new(),
            block_to_phi_stmts: IndexMap::new(),
            local_to_name_stack,
            new_locals,
            next_free_idx: 0,
        }
    }

    fn run(mut self) -> (SsaResult, Vec<ValueId>) {
        self.collect_defs();
        let finder = DominanceFinder::new(self.cfg);
        self.decide_block_to_phi_stmts(&finder);
        self.add_phi_stmts();
        let tree = DominanceTree::new(&finder, self.cfg);
        self.rename_locals(&tree);
        let result = self.build_result();
        (result, self.new_locals)
    }

    fn live_blocks(&self) -> Vec<BlockId> {
        if self.cfg.block_order.is_empty() {
            (0..self.cfg.blocks.len())
                .filter_map(|index| BlockId::new(u32::try_from(index).ok()?))
                .filter(|block| !self.cfg.removed_blocks.contains(block))
                .collect()
        } else {
            self.cfg.block_order.iter().filter(|block| !self.cfg.removed_blocks.contains(block)).collect()
        }
    }

    fn collect_defs(&mut self) {
        for block in self.live_blocks() {
            let stmts = self.cfg.blocks[block.get() as usize].stmts.clone();
            let defs = self.collect_stmt_defs(block, &stmts);
            self.block_to_defs.insert(block, defs);
        }
    }

    fn collect_stmt_defs(&mut self, block: BlockId, stmts: &[StmtId]) -> HashSet<ValueId> {
        let mut defs = HashSet::new();
        for &stmt in stmts {
            let Some(def) = self.arena.stmt_def(stmt) else {
                continue;
            };
            if !matches!(self.arena.value(def), ValueData::Local(_)) {
                continue;
            }
            defs.insert(def);
            let def_blocks = self.local_to_blocks.entry(def).or_default();
            if !def_blocks.contains(&block) {
                def_blocks.push(block);
            }
        }
        defs
    }

    fn decide_block_to_phi_stmts(&mut self, finder: &DominanceFinder) {
        for local in self.originals.clone() {
            let mut phi_blocks: HashSet<BlockId> = HashSet::new();
            let mut blocks: VecDeque<BlockId> = self.local_to_blocks.get(&local).cloned().unwrap_or_default().into_iter().collect();
            while let Some(block) = blocks.pop_front() {
                self.place_phis_for_block(local, block, &mut phi_blocks, finder);
            }
        }
    }

    fn place_phis_for_block(&mut self, local: ValueId, block: BlockId, phi_blocks: &mut HashSet<BlockId>, finder: &DominanceFinder) {
        let frontiers = finder.get_dominance_frontiers(block, &*self.cfg);
        for df in frontiers {
            if !phi_blocks.insert(df) {
                continue;
            }
            let phi_stmt = self.create_empty_phi_stmt(local, df);
            self.block_to_phi_stmts.entry(df).or_default().push(phi_stmt);
            self.block_to_defs.entry(df).or_default().insert(local);
        }
    }

    fn create_empty_phi_stmt(&mut self, local: ValueId, block: BlockId) -> StmtId {
        let phi_expr = self.arena.add_value(ValueData::PhiExpr(Box::new(crate::base::ir::PhiData {
            args: Vec::new(),
            arg_to_block: Vec::new(),
        })));
        let stmt = self.arena.add_stmt(StmtKind::Assign { left: local, right: phi_expr });
        self.cfg.add_stmt(self.arena, block, stmt);
        stmt
    }

    fn add_phi_stmts(&mut self) {
        let mut phi_args_num: HashMap<StmtId, usize> = HashMap::new();
        for block in self.live_blocks() {
            let successors: Vec<BlockId> = self.cfg.blocks[block.get() as usize].successor_blocks.iter().copied().collect();
            for succ in successors {
                self.count_phi_args(block, succ, &mut phi_args_num);
            }
        }
        let phi_blocks: Vec<BlockId> = self.block_to_phi_stmts.keys().copied().collect();
        let mut insertion_order: Vec<(BlockId, Vec<StmtId>)> = Vec::with_capacity(phi_blocks.len());
        for block in phi_blocks {
            let Some(phis) = self.block_to_phi_stmts.get_mut(&block) else {
                continue;
            };
            let to_check = phis.clone();
            let prune: Vec<StmtId> = to_check.into_iter().filter(|phi| phi_args_num.get(phi).is_some_and(|&count| count < 2)).collect();
            phis.retain(|candidate| !prune.contains(candidate));
            insertion_order.push((block, phis.clone()));
        }
        for (block, phis) in insertion_order {
            for phi in phis {
                self.insert_phi_before_head(block, phi);
            }
        }
    }

    fn count_phi_args(&mut self, block: BlockId, succ: BlockId, phi_args_num: &mut HashMap<StmtId, usize>) {
        let Some(phis) = self.block_to_phi_stmts.get(&succ).cloned() else {
            return;
        };
        for phi in phis {
            let Some(local) = self.arena.stmt_def(phi) else {
                continue;
            };
            if self.block_to_defs.get(&block).is_some_and(|defs| defs.contains(&local)) {
                *phi_args_num.entry(phi).or_insert(0) += 1;
            }
        }
    }

    fn insert_phi_before_head(&mut self, block: BlockId, phi: StmtId) {
        let head = self.cfg.blocks[block.get() as usize].stmts.first().copied();
        if let Some(head) = head {
            let stmts = &mut self.cfg.blocks[block.get() as usize].stmts;
            stmts.retain(|&stmt| stmt != phi);
            if let Some(index) = stmts.iter().position(|&stmt| stmt == head) {
                stmts.insert(index, phi);
            }
        }
        self.arena.stmt_mut(phi).common.set_block(Some(block));
    }

    fn rename_locals(&mut self, tree: &DominanceTree) {
        let mut block_stack: Vec<BlockId> = Vec::new();
        let mut visited: HashSet<BlockId> = HashSet::new();
        for block in tree.get_preorder().to_vec() {
            let mut new_phi_stmts: Vec<StmtId> = Vec::new();
            let stmts = self.cfg.blocks[block.get() as usize].stmts.clone();
            for stmt in stmts.iter().copied() {
                self.rename_use_and_def(stmt, &mut new_phi_stmts);
            }
            visited.insert(block);
            block_stack.push(block);
            if self.block_to_phi_stmts.contains_key(&block) {
                self.block_to_phi_stmts.insert(block, new_phi_stmts);
            }
            let successors: Vec<BlockId> = self.cfg.blocks[block.get() as usize].successor_blocks.iter().copied().collect();
            for succ in successors {
                self.add_args_for_successor(succ, block);
            }
            self.remove_visited_tree(&mut block_stack, tree, &visited);
        }
    }

    fn add_args_for_successor(&mut self, succ: BlockId, block: BlockId) {
        if !self.block_to_phi_stmts.contains_key(&succ) {
            return;
        }
        let phi_stmts = self.block_to_phi_stmts.get(&succ).cloned().unwrap_or_default();
        for phi_stmt in phi_stmts {
            let Some(def) = self.arena.stmt_def(phi_stmt) else {
                continue;
            };
            let Some(original) = self.get_original_local(def) else {
                continue;
            };
            let Some(arg) = self.local_to_name_stack.get(&original).and_then(|stack| stack.last().copied()) else {
                continue;
            };
            add_new_arg_to_phi(&mut *self.arena, phi_stmt, arg, block);
        }
    }

    fn rename_use_and_def(&mut self, stmt: StmtId, new_phi_stmts: &mut Vec<StmtId>) {
        let mut uses = Vec::new();
        self.arena.stmt_uses(stmt, &mut uses);
        let is_phi = stmt_contains_phi_expr(self.arena, stmt);
        if !uses.is_empty() && !is_phi {
            self.replace_uses(stmt, uses);
        }
        let Some(def) = self.arena.stmt_def(stmt) else {
            return;
        };
        if !matches!(self.arena.value(def), ValueData::Local(_)) {
            return;
        }
        let new_name = format!("{}#{}", local_name(self.arena, def), self.next_free_idx);
        self.next_free_idx += 1;
        let new_def = self.arena.add_named_local(&new_name, 0);
        self.arena.set_local_original_value(new_def, Some(def));
        self.new_locals.push(new_def);
        if let Some(stack) = self.local_to_name_stack.get_mut(&def) {
            stack.push(new_def);
        }
        if let StmtKind::Assign { left, .. } = &mut self.arena.stmt_mut(stmt).kind {
            *left = new_def;
        }
        if is_phi {
            new_phi_stmts.push(stmt);
        }
    }

    fn replace_uses(&mut self, stmt: StmtId, uses: Vec<ValueId>) {
        for use_id in uses {
            if !matches!(self.arena.value(use_id), ValueData::Local(_)) {
                continue;
            }
            let Some(&new_use) = self.local_to_name_stack.get(&use_id).and_then(|stack| stack.last()) else {
                continue;
            };
            replace_local_use(&mut *self.arena, stmt, use_id, new_use);
        }
    }

    fn remove_visited_tree(&mut self, block_stack: &mut Vec<BlockId>, tree: &DominanceTree, visited: &HashSet<BlockId>) {
        let Some(mut top) = block_stack.last().copied() else {
            return;
        };
        let mut children: Vec<BlockId> = tree.get_children(top).to_vec();
        while children.iter().all(|child| visited.contains(child)) {
            block_stack.pop();
            self.pop_local_names_for_block(top);
            let Some(&next) = block_stack.last() else {
                break;
            };
            top = next;
            children = tree.get_children(top).to_vec();
        }
    }

    fn pop_local_names_for_block(&mut self, block: BlockId) {
        let stmts = self.cfg.blocks[block.get() as usize].stmts.clone();
        for stmt in stmts.iter().copied() {
            let Some(def) = self.arena.stmt_def(stmt) else {
                continue;
            };
            if !matches!(self.arena.value(def), ValueData::Local(_)) {
                continue;
            }
            let Some(original) = self.get_original_local(def) else {
                continue;
            };
            if let Some(stack) = self.local_to_name_stack.get_mut(&original) {
                stack.pop();
            }
        }
    }

    fn get_original_local(&self, local: ValueId) -> Option<ValueId> {
        if self.original_set.contains(&local) {
            return Some(local);
        }
        let ValueData::Local(data) = self.arena.value(local) else {
            return None;
        };
        let name = self.arena.strings.get(data.name_id);
        let original_name = name.find('#').map(|position| &name[..position]).unwrap_or("");
        self.original_by_name.get(original_name).copied()
    }

    fn build_result(&self) -> SsaResult {
        let mut phi_blocks: HashMap<BlockId, Vec<String>> = HashMap::new();
        for block in self.live_blocks() {
            let locals: Vec<String> = self.cfg.blocks[block.get() as usize].stmts.iter().filter_map(|&stmt| self.phi_local_name(stmt)).collect();
            if !locals.is_empty() {
                phi_blocks.insert(block, locals);
            }
        }
        SsaResult {
            phi_blocks,
            renamed_locals: self.next_free_idx as usize,
        }
    }

    fn phi_local_name(&self, stmt: StmtId) -> Option<String> {
        let def = self.arena.stmt_def(stmt)?;
        let ValueData::Local(data) = self.arena.value(def) else {
            return None;
        };
        let is_phi = matches!(&self.arena.stmt(stmt).kind, StmtKind::Assign { right, .. } if matches!(self.arena.value(*right), ValueData::PhiExpr(_)));
        if !is_phi {
            return None;
        }
        let name = self.arena.strings.get(data.name_id);
        let original = name.split_once('#').map(|(original, _)| original).unwrap_or(name);
        Some(original.to_string())
    }
}

fn local_name(arena: &IrArena, local: ValueId) -> &str {
    match arena.value(local) {
        ValueData::Local(data) => arena.strings.get(data.name_id),
        _ => "",
    }
}

fn stmt_contains_phi_expr(arena: &IrArena, stmt: StmtId) -> bool {
    if !matches!(arena.stmt(stmt).kind, StmtKind::Assign { .. }) {
        return false;
    }
    let mut uses = Vec::new();
    arena.stmt_uses(stmt, &mut uses);
    if uses.is_empty() {
        return false;
    }
    uses.iter().any(|&use_id| matches!(arena.value(use_id), ValueData::PhiExpr(_)))
}

fn add_new_arg_to_phi(arena: &mut IrArena, phi_stmt: StmtId, arg: ValueId, block: BlockId) {
    let mut uses = Vec::new();
    arena.stmt_uses(phi_stmt, &mut uses);
    for use_id in uses {
        if let ValueData::PhiExpr(phi) = arena.value_mut(use_id) {
            phi.args.push(arg);
            if let Some(entry) = phi.arg_to_block.iter_mut().find(|(value, _)| *value == arg) {
                entry.1 = block;
            } else {
                phi.arg_to_block.push((arg, block));
            }
            break;
        }
    }
}

fn is_abstract_ref(value: &ValueData) -> bool {
    matches!(
        value,
        ValueData::ArrayRef { .. }
            | ValueData::InstanceFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::ParameterRef { .. }
            | ValueData::ThisRef { .. }
            | ValueData::CaughtExceptionRef { .. }
            | ValueData::ClosureFieldRef { .. }
            | ValueData::GlobalRef { .. }
    )
}

fn is_abstract_expr(value: &ValueData) -> bool {
    matches!(
        value,
        ValueData::InstanceInvokeExpr { .. }
            | ValueData::StaticInvokeExpr { .. }
            | ValueData::PtrInvokeExpr { .. }
            | ValueData::NewExpr { .. }
            | ValueData::NewArrayExpr { .. }
            | ValueData::DeleteExpr { .. }
            | ValueData::AwaitExpr { .. }
            | ValueData::YieldExpr { .. }
            | ValueData::ConditionExpr { .. }
            | ValueData::NormalBinopExpr { .. }
            | ValueData::TypeOfExpr { .. }
            | ValueData::InstanceOfExpr { .. }
            | ValueData::CastExpr { .. }
            | ValueData::PhiExpr(_)
            | ValueData::UnopExpr { .. }
    )
}

/// Local-only subset of mainline `StmtUseReplacer`: assigns replace an `AbstractRef` on both
/// sides and an `AbstractExpr` on the right, invokes and conditions recurse through
/// `ExprUseReplacer`, while returns and throws only swap their direct operand.
fn replace_local_use(arena: &mut IrArena, stmt: StmtId, old: ValueId, new: ValueId) {
    let mut kind = arena.stmt(stmt).kind.clone();
    match &mut kind {
        StmtKind::Assign { left, right } => {
            if is_abstract_ref(arena.value(*left)) {
                replace_in_ref(arena, *left, old, new);
            }
            if *right == old {
                *right = new;
            } else if is_abstract_ref(arena.value(*right)) {
                replace_in_ref(arena, *right, old, new);
            } else if is_abstract_expr(arena.value(*right)) {
                replace_in_expr(arena, *right, old, new);
            }
        }
        StmtKind::Invoke { invoke_expr } => replace_in_expr(arena, *invoke_expr, old, new),
        StmtKind::If { condition_expr } => replace_in_expr(arena, *condition_expr, old, new),
        StmtKind::Return { op } | StmtKind::Throw { op } => {
            if *op == old {
                *op = new;
            }
        }
        StmtKind::ReturnVoid | StmtKind::Dummy { .. } | StmtKind::AliasTypeDefine(_) => {}
    }
    arena.stmt_mut(stmt).kind = kind;
}

fn replace_in_ref(arena: &mut IrArena, value: ValueId, old: ValueId, new: ValueId) {
    match arena.value_mut(value) {
        ValueData::ArrayRef { base, .. } if *base == old => *base = new,
        ValueData::ArrayRef { index, .. } if *index == old => *index = new,
        ValueData::InstanceFieldRef { base, .. } if *base == old => *base = new,
        _ => {}
    }
}

fn replace_in_expr(arena: &mut IrArena, value: ValueId, old: ValueId, new: ValueId) {
    let new_is_field_ref = matches!(arena.value(new), ValueData::InstanceFieldRef { .. } | ValueData::StaticFieldRef { .. });
    let invoke = match arena.value(value) {
        ValueData::InstanceInvokeExpr { base, invoke } => Some((Some(*base), invoke.args)),
        ValueData::StaticInvokeExpr { invoke } => Some((None, invoke.args)),
        ValueData::PtrInvokeExpr { ptr, invoke } => Some((Some(*ptr), invoke.args)),
        _ => None,
    };
    if let Some((receiver, span)) = invoke {
        if receiver == Some(old) {
            match arena.value_mut(value) {
                ValueData::InstanceInvokeExpr { base, .. } => *base = new,
                ValueData::PtrInvokeExpr { ptr, .. } => *ptr = new,
                _ => {}
            }
        }
        for arg in arena.invoke_args_mut(span) {
            if *arg == old {
                *arg = new;
            }
        }
        return;
    }
    match arena.value_mut(value) {
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
            if binop.op1 == old {
                binop.op1 = new;
            }
            if binop.op2 == old {
                binop.op2 = new;
            }
        }
        ValueData::NewArrayExpr { size, .. } => {
            if *size == old {
                *size = new;
            }
        }
        ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => {
            if *op == old {
                *op = new;
            }
        }
        ValueData::AwaitExpr { promise } => {
            if *promise == old {
                *promise = new;
            }
        }
        ValueData::YieldExpr { yield_value } => {
            if *yield_value == old {
                *yield_value = new;
            }
        }
        ValueData::DeleteExpr { field } if *field == old && new_is_field_ref => *field = new,
        _ => {}
    }
}
