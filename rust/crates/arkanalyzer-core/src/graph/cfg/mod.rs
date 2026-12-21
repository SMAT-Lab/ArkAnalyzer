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

mod block_order;
mod block_stmts;
mod edge_list;

use crate::base::def_use_chain::DefUseChain;
pub use crate::base::ids::{BlockId, CfgId};
use crate::base::ir::{IrArena, StmtId};
use crate::utils::lazy_collections::{LazySet, LazyVec};
pub use block_order::BlockOrder;
pub use block_stmts::BlockStmts;
pub use edge_list::EdgeList;
use std::collections::HashMap;

pub trait BlockIdArg {
    fn into_block_id(self) -> BlockId;
}

impl BlockIdArg for BlockId {
    fn into_block_id(self) -> BlockId {
        self
    }
}

impl BlockIdArg for &BlockId {
    fn into_block_id(self) -> BlockId {
        *self
    }
}

impl BlockIdArg for u32 {
    fn into_block_id(self) -> BlockId {
        BlockId::new(self).expect("invalid block id")
    }
}

/// Exceptional successor/predecessor blocks of a [`BasicBlock`].
///
/// Both lists share one box so a block without exceptional edges pays for a single pointer
/// and the lists share one allocation when they are present.
#[derive(Clone, Debug, Default)]
pub struct ExceptionalEdges {
    pub successors: Vec<BlockId>,
    pub predecessors: Vec<BlockId>,
}

#[derive(Clone, Debug)]
pub struct BasicBlock {
    pub id: i32,
    /// Owning CFG. `None` until the block is added to a `Cfg` (`Cfg::add_block` / `set_blocks`).
    pub cfg: Option<CfgId>,
    pub stmts: BlockStmts,
    pub predecessor_blocks: EdgeList,
    pub successor_blocks: EdgeList,
    pub exceptional_blocks: Option<Box<ExceptionalEdges>>,
}

impl Default for BasicBlock {
    fn default() -> Self {
        Self {
            id: -1,
            cfg: None,
            stmts: BlockStmts::new(),
            predecessor_blocks: EdgeList::Empty,
            successor_blocks: EdgeList::Empty,
            exceptional_blocks: None,
        }
    }
}

impl BasicBlock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Owning CFG, bound by `Cfg::add_block` / `Cfg::set_blocks`.
    #[doc(alias = "getCfg")]
    pub fn get_cfg(&self) -> Option<CfgId> {
        self.cfg
    }

    pub fn add_stmt(&mut self, stmt: StmtId) {
        self.stmts.push(stmt);
    }
    pub fn add_head(&mut self, stmts: &[StmtId]) {
        let mut new_stmts = Vec::with_capacity(stmts.len() + self.stmts.len());
        new_stmts.extend_from_slice(stmts);
        new_stmts.extend_from_slice(&self.stmts);
        self.stmts = BlockStmts::from_vec(new_stmts);
    }
    pub fn add_tail(&mut self, stmts: &[StmtId]) {
        self.stmts.extend_from_slice(stmts);
    }
    #[doc(alias = "getHead")]
    pub fn get_head(&self) -> Option<StmtId> {
        self.stmts.first().copied()
    }
    #[doc(alias = "getTail")]
    pub fn get_tail(&self) -> Option<StmtId> {
        self.stmts.last().copied()
    }
    pub fn insert_after(&mut self, to_insert: &[StmtId], point: StmtId) -> usize {
        match self.stmts.iter().position(|&s| s == point) {
            Some(index) => {
                for (i, &s) in to_insert.iter().enumerate() {
                    self.stmts.insert(index + 1 + i, s);
                }
                to_insert.len()
            }
            None => 0,
        }
    }
    pub fn insert_before(&mut self, to_insert: &[StmtId], point: StmtId) -> usize {
        match self.stmts.iter().position(|&s| s == point) {
            Some(index) => {
                for (i, &s) in to_insert.iter().enumerate() {
                    self.stmts.insert(index + i, s);
                }
                to_insert.len()
            }
            None => 0,
        }
    }
    pub fn remove(&mut self, stmt: StmtId) {
        if let Some(index) = self.stmts.iter().position(|&s| s == stmt) {
            self.stmts.remove(index);
        }
    }
    pub fn remove_head(&mut self) {
        if !self.stmts.is_empty() {
            self.stmts.remove(0);
        }
    }
    pub fn remove_tail(&mut self) {
        if !self.stmts.is_empty() {
            self.stmts.pop();
        }
    }
    pub fn add_successor_block(&mut self, block: BlockId) {
        self.successor_blocks.push(block);
    }
    pub fn add_predecessor_block(&mut self, block: BlockId) {
        self.predecessor_blocks.push(block);
    }
    #[doc(alias = "setSuccessorBlock")]
    pub fn set_successor_block(&mut self, index: usize, block: BlockId) -> bool {
        match self.successor_blocks.as_mut_slice().get_mut(index) {
            Some(slot) => {
                *slot = block;
                true
            }
            None => false,
        }
    }
    #[doc(alias = "setPredecessorBlock")]
    pub fn set_predecessor_block(&mut self, index: usize, block: BlockId) -> bool {
        match self.predecessor_blocks.as_mut_slice().get_mut(index) {
            Some(slot) => {
                *slot = block;
                true
            }
            None => false,
        }
    }
    pub fn remove_successor_block(&mut self, block: BlockId) -> bool {
        match self.successor_blocks.as_slice().iter().position(|&b| b == block) {
            Some(index) => {
                self.successor_blocks.remove(index);
                true
            }
            None => false,
        }
    }
    pub fn remove_predecessor_block(&mut self, block: BlockId) -> bool {
        match self.predecessor_blocks.as_slice().iter().position(|&b| b == block) {
            Some(index) => {
                self.predecessor_blocks.remove(index);
                true
            }
            None => false,
        }
    }
    #[doc(alias = "removePredecessorBlockAt")]
    pub fn remove_predecessor_block_at(&mut self, index: usize) -> bool {
        if index >= self.predecessor_blocks.as_slice().len() {
            return false;
        }
        self.predecessor_blocks.remove(index);
        true
    }
    pub fn exceptional_successor_blocks(&self) -> Option<&Vec<BlockId>> {
        self.exceptional_blocks.as_deref().map(|edges| &edges.successors)
    }
    pub fn exceptional_predecessor_blocks(&self) -> Option<&Vec<BlockId>> {
        self.exceptional_blocks.as_deref().map(|edges| &edges.predecessors)
    }
    pub fn add_exceptional_successor_block(&mut self, block: BlockId) {
        self.exceptional_blocks.get_or_insert_with(|| Box::new(ExceptionalEdges::default())).successors.push(block);
    }
    pub fn add_exceptional_predecessor_block(&mut self, block: BlockId) {
        self.exceptional_blocks.get_or_insert_with(|| Box::new(ExceptionalEdges::default())).predecessors.push(block);
    }
}

/// A hash map that only allocates its backing table on first insertion and can be released by
/// dropping the box. Build-phase CFG maps are empty in the finished scene; keeping them in
/// `Option<Box<HashMap>>` shrinks `Cfg` by 120 bytes per CFG (400k CFGs on scene_board).
#[derive(Clone, Debug)]
#[allow(clippy::box_collection)] // None is a pointer; a HashMap header would stay in every Cfg
pub struct LazyHashMap<K, V>(Option<Box<HashMap<K, V>>>);

impl<K, V> Default for LazyHashMap<K, V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: std::hash::Hash + Eq, V> LazyHashMap<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.0.get_or_insert_with(|| Box::new(HashMap::new())).insert(key, value)
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.0.as_deref().and_then(|map| map.get(key))
    }
    pub fn contains_key(&self, key: &K) -> bool {
        self.0.as_deref().map(|map| map.contains_key(key)).unwrap_or(false)
    }
    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.0.as_deref_mut().and_then(|map| map.remove(key))
    }
    pub fn clear(&mut self) {
        if let Some(map) = self.0.as_deref_mut() {
            map.clear();
        }
    }
    pub fn shrink_to_fit(&mut self) {
        if let Some(map) = self.0.as_deref_mut() {
            map.shrink_to_fit();
        }
    }
    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.0.as_deref().map(|map| map.is_empty()).unwrap_or(true)
    }
    pub fn len(&self) -> usize {
        self.0.as_deref().map(|map| map.len()).unwrap_or(0)
    }
    pub fn entry(&mut self, key: K) -> std::collections::hash_map::Entry<'_, K, V> {
        self.0.get_or_insert_with(|| Box::new(HashMap::new())).entry(key)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.0.as_deref().into_iter().flat_map(|map| map.iter())
    }
    pub fn as_map(&self) -> Option<&HashMap<K, V>> {
        self.0.as_deref()
    }
    /// Drop the backing allocation entirely (empty after build).
    pub fn release(&mut self) {
        self.0 = None;
    }
}

pub struct Cfg {
    /// Process-unique identity stored on every owned `BasicBlock::cfg`.
    pub id: CfgId,
    pub blocks: Vec<BasicBlock>,
    pub block_order: BlockOrder,
    pub starting_stmt: Option<crate::base::ids::StmtId>,
    pub def_use_chains: LazyVec<DefUseChain>,
    pub removed_blocks: LazySet<BlockId>,
    pub entry_block: crate::base::ids::BlockId,
    pub block_remap: LazyHashMap<crate::base::ids::BlockId, crate::base::ids::BlockId>,
    pub for_of_spliced: LazyHashMap<crate::base::ids::BlockId, usize>,
    pub traps: LazyVec<crate::base::trap::Trap>,
    pub switches: LazyVec<SwitchRegion>,
    pub try_regions: LazyVec<TryRegion>,
}

impl Default for Cfg {
    fn default() -> Self {
        Self {
            id: crate::base::ids::fresh_cfg_id(),
            blocks: Vec::new(),
            block_order: BlockOrder::default(),
            starting_stmt: None,
            def_use_chains: LazyVec::new(),
            removed_blocks: LazySet::new(),
            entry_block: BlockId::new(0).expect("zero is a valid block id"),
            block_remap: LazyHashMap::default(),
            for_of_spliced: LazyHashMap::default(),
            traps: LazyVec::new(),
            switches: LazyVec::new(),
            try_regions: LazyVec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TryRegion {
    pub try_blocks: Vec<crate::base::ids::BlockId>,
    pub catch_blocks: Vec<crate::base::ids::BlockId>,
    pub finally_blocks: Vec<crate::base::ids::BlockId>,
    pub exit: Option<crate::base::ids::BlockId>,
}

#[derive(Clone, Debug)]
pub struct SwitchRegion {
    pub head: crate::base::ids::BlockId,
    pub expression: crate::base::ids::ValueId,
    pub cases: Vec<(String, crate::base::ids::BlockId)>,
    pub default: Option<crate::base::ids::BlockId>,
    pub exit: Option<crate::base::ids::BlockId>,
}

impl Cfg {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a try/catch region discovered while rebuilding trap blocks.
    pub fn add_trap(&mut self, trap: crate::base::trap::Trap) {
        self.traps.push(trap);
    }

    /// Drops doubling tails on each block's statements and edges.
    /// Call once, after the last edit inside `build_cfg`.
    pub fn shrink_block_vecs(&mut self) {
        for block in &mut self.blocks {
            block.stmts.shrink_to_fit();
            block.predecessor_blocks.shrink_to_fit();
            block.successor_blocks.shrink_to_fit();
        }
    }

    /// Appends `block`, binds it to this CFG and stamps every statement in it with the block id.
    pub fn add_block(&mut self, arena: &mut IrArena, mut block: BasicBlock) -> BlockId {
        let index = u32::try_from(self.blocks.len()).expect("cfg block count exceeds u32");
        let id = BlockId::new(index).expect("cfg block id is full");
        block.cfg = Some(self.id);
        for &stmt in &block.stmts {
            arena.stmt_mut(stmt).common.set_block(Some(id));
        }
        self.blocks.push(block);
        self.block_order.push(id);
        id
    }

    pub fn block(&self, id: impl BlockIdArg) -> &BasicBlock {
        &self.blocks[id.into_block_id().get() as usize]
    }
    pub fn block_mut(&mut self, id: impl BlockIdArg) -> &mut BasicBlock {
        &mut self.blocks[id.into_block_id().get() as usize]
    }
    #[doc(alias = "getBlocks")]
    pub fn get_blocks(&self) -> impl Iterator<Item = BlockId> + '_ {
        self.block_order.iter()
    }

    #[doc(alias = "getStmts")]
    pub fn get_stmts(&self) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        for bid in &self.block_order {
            stmts.extend_from_slice(&self.blocks[bid.get() as usize].stmts);
        }
        stmts
    }

    pub fn iter_stmts(&self) -> impl DoubleEndedIterator<Item = StmtId> + '_ {
        self.block_order.iter().flat_map(move |bid| self.blocks[bid.get() as usize].stmts.iter().copied())
    }

    /// Starting block, derived from the stamp on `starting_stmt` (`Stmt.block` → block whose
    /// `cfg` is this CFG). There is no separate cached starting-block field.
    #[doc(alias = "getStartingBlock")]
    pub fn get_starting_block(&self, arena: &IrArena) -> Option<BlockId> {
        let block = arena.stmt(self.starting_stmt?).common.block()?;
        let owner = self.blocks.get(block.get() as usize)?;
        (owner.cfg == Some(self.id)).then_some(block)
    }

    #[doc(alias = "setStartingStmt")]
    pub fn set_starting_stmt(&mut self, stmt: StmtId) {
        self.starting_stmt = Some(stmt);
    }

    /// Stamps `changed` with `block` (mainline `updateStmt2BlockMap`). This only refreshes
    /// `Stmt.block`; the block layout itself is the caller's responsibility.
    pub fn update_stmt_to_block(&mut self, arena: &mut IrArena, block: impl BlockIdArg, changed: &[StmtId]) {
        let block = block.into_block_id();
        for &stmt in changed {
            arena.stmt_mut(stmt).common.set_block(Some(block));
        }
    }

    /// Block that owns `stmt` inside this CFG, derived from the `Stmt.block` stamp.
    fn owning_block(&self, arena: &IrArena, stmt: StmtId) -> Option<BlockId> {
        let block = arena.stmt(stmt).common.block()?;
        let owner = self.blocks.get(block.get() as usize)?;
        (owner.cfg == Some(self.id)).then_some(block)
    }

    /// Mainline `Stmt.getCfg`: `Stmt.block` → owning `BasicBlock` → `BasicBlock.cfg`.
    pub fn stmt_cfg(&self, arena: &IrArena, stmt: StmtId) -> Option<CfgId> {
        let block = arena.stmt(stmt).common.block()?;
        self.blocks.get(block.get() as usize).and_then(|block| block.cfg)
    }

    /// Mainline `BasicBlock.adoptStmts`: take `stmts` away from their previous blocks and stamp
    /// them with `block`. Previous blocks are only reachable when they live in this CFG.
    fn adopt_stmts(&mut self, arena: &mut IrArena, block: BlockId, stmts: &[StmtId]) {
        for &stmt in stmts {
            self.detach_stmt_from_previous_block(arena, stmt);
        }
        for &stmt in stmts {
            arena.stmt_mut(stmt).common.set_block(Some(block));
        }
    }

    fn detach_stmt_from_previous_block(&mut self, arena: &IrArena, stmt: StmtId) {
        let Some(previous) = arena.stmt(stmt).common.block() else {
            return;
        };
        let Some(owner) = self.blocks.get_mut(previous.get() as usize) else {
            return;
        };
        if owner.cfg == Some(self.id) {
            owner.remove(stmt);
        }
    }

    /// Mainline `BasicBlock.addStmt`: move `stmt` to `block` without duplicating it.
    pub fn add_stmt(&mut self, arena: &mut IrArena, block: impl BlockIdArg, stmt: StmtId) {
        let block = block.into_block_id();
        let current = arena.stmt(stmt).common.block();
        if current == Some(block) {
            if !self.blocks[block.get() as usize].stmts.contains(&stmt) {
                self.blocks[block.get() as usize].stmts.push(stmt);
            }
            return;
        }
        if current.is_some() {
            self.detach_stmt_from_previous_block(arena, stmt);
        }
        arena.stmt_mut(stmt).common.set_block(Some(block));
        self.blocks[block.get() as usize].stmts.push(stmt);
    }

    /// Mainline `BasicBlock.addHead`: adopt then prepend, repositioning already-owned stmts.
    pub fn add_head(&mut self, arena: &mut IrArena, block: impl BlockIdArg, stmts: &[StmtId]) {
        let block = block.into_block_id();
        self.adopt_stmts(arena, block, stmts);
        let target = &mut self.blocks[block.get() as usize].stmts;
        let mut new_stmts = Vec::with_capacity(stmts.len() + target.len());
        new_stmts.extend_from_slice(stmts);
        new_stmts.extend_from_slice(target);
        *target = BlockStmts::from_vec(new_stmts);
    }

    /// Mainline `BasicBlock.addTail`: adopt then append, repositioning already-owned stmts.
    pub fn add_tail(&mut self, arena: &mut IrArena, block: impl BlockIdArg, stmts: &[StmtId]) {
        let block = block.into_block_id();
        self.adopt_stmts(arena, block, stmts);
        self.blocks[block.get() as usize].stmts.extend_from_slice(stmts);
    }

    fn insert_into_block(&mut self, arena: &mut IrArena, block: BlockId, to_insert: &[StmtId], point: StmtId, after: bool) -> usize {
        // Mainline `BasicBlock.insertAfter`/`insertBefore` adopt before locating the point.
        self.adopt_stmts(arena, block, to_insert);
        let Some(index) = self.blocks[block.get() as usize].stmts.iter().position(|&s| s == point) else {
            return 0;
        };
        let at = if after { index + 1 } else { index };
        let target = &mut self.blocks[block.get() as usize].stmts;
        for (offset, &stmt) in to_insert.iter().enumerate() {
            target.insert(at + offset, stmt);
        }
        to_insert.len()
    }

    /// Inserts after `point`, locating the block via `point.block` (mainline `Cfg.insertAfter`).
    pub fn insert_after(&mut self, arena: &mut IrArena, to_insert: &[StmtId], point: StmtId) -> usize {
        let Some(block) = self.owning_block(arena, point) else {
            return 0;
        };
        self.insert_into_block(arena, block, to_insert, point, true)
    }

    /// Inserts before `point`, locating the block via `point.block` (mainline `Cfg.insertBefore`).
    pub fn insert_before(&mut self, arena: &mut IrArena, to_insert: &[StmtId], point: StmtId) -> usize {
        let Some(block) = self.owning_block(arena, point) else {
            return 0;
        };
        self.insert_into_block(arena, block, to_insert, point, false)
    }

    /// Removes `stmt` from its block but keeps the stale `Stmt.block` stamp (mainline `Cfg.remove`).
    pub fn remove(&mut self, arena: &mut IrArena, stmt: StmtId) {
        if let Some(block) = self.owning_block(arena, stmt) {
            self.blocks[block.get() as usize].remove(stmt);
        }
    }

    /// Removes the first statement of `block`; the removed statement keeps its stale block stamp.
    pub fn remove_head(&mut self, block: impl BlockIdArg) {
        self.blocks[block.into_block_id().get() as usize].remove_head();
    }

    /// Removes the last statement of `block`; the removed statement keeps its stale block stamp.
    pub fn remove_tail(&mut self, block: impl BlockIdArg) {
        self.blocks[block.into_block_id().get() as usize].remove_tail();
    }

    /// Rebuilds a fresh statement→block map from the block layout. Mainline `getStmtToBlock`
    /// keeps no resident cache; every call returns a new map.
    #[doc(alias = "getStmtToBlock")]
    pub fn get_stmt_to_block(&self) -> HashMap<StmtId, BlockId> {
        let mut map = HashMap::new();
        for bid in &self.block_order {
            if self.removed_blocks.contains(&bid) {
                continue;
            }
            for &stmt in &self.blocks[bid.get() as usize].stmts {
                map.insert(stmt, bid);
            }
        }
        map
    }

    /// Replaces the block set and binds every block to this CFG (mainline `setBlocks`).
    /// Statement ownership is preserved by stamping each replacement block's statements with
    /// its slot; statements outside the new set keep their stale block.
    #[doc(alias = "setBlocks")]
    pub fn set_blocks(&mut self, arena: &mut IrArena, blocks: Vec<BasicBlock>) {
        self.blocks = blocks;
        for (index, block) in self.blocks.iter_mut().enumerate() {
            block.cfg = Some(self.id);
            let id = BlockId::new(u32::try_from(index).expect("cfg block count exceeds u32")).expect("cfg block id is full");
            for &stmt in &block.stmts {
                arena.stmt_mut(stmt).common.set_block(Some(id));
            }
        }
        self.block_order = BlockOrder::identity(self.blocks.len());
        self.removed_blocks.clear();
        if self.entry_block.get() as usize >= self.blocks.len() {
            self.entry_block = BlockId::new(0).expect("zero is a valid block id");
        }
    }

    /// Legacy `Stmt.setCfg`: binds the owning block to this CFG. A statement without a block
    /// gets a fresh block in this CFG so `stmt_cfg` resolves again.
    #[doc(alias = "setStmtCfg")]
    pub fn set_stmt_cfg(&mut self, arena: &mut IrArena, stmt: StmtId) -> BlockId {
        if let Some(block) = arena.stmt(stmt).common.block() {
            if let Some(owner) = self.blocks.get_mut(block.get() as usize) {
                owner.cfg = Some(self.id);
            }
            return block;
        }
        let mut fresh = BasicBlock::new();
        fresh.add_stmt(stmt);
        self.add_block(arena, fresh)
    }

    pub fn link_basic_block(&mut self, predecessor: impl BlockIdArg, successor: impl BlockIdArg) {
        let predecessor = predecessor.into_block_id();
        let successor = successor.into_block_id();
        self.block_mut(predecessor).add_successor_block(successor);
        self.block_mut(successor).add_predecessor_block(predecessor);
    }

    pub fn unlink_basic_block(&mut self, predecessor: impl BlockIdArg, successor: impl BlockIdArg) {
        let predecessor = predecessor.into_block_id();
        let successor = successor.into_block_id();
        self.block_mut(predecessor).remove_successor_block(successor);
        self.block_mut(successor).remove_predecessor_block(predecessor);
    }

    pub fn link_exceptional_basic_block(&mut self, predecessor: impl BlockIdArg, exceptional_successor: impl BlockIdArg) {
        let predecessor = predecessor.into_block_id();
        let exceptional_successor = exceptional_successor.into_block_id();
        self.block_mut(predecessor).add_exceptional_successor_block(exceptional_successor);
        self.block_mut(exceptional_successor).add_exceptional_predecessor_block(predecessor);
    }

    pub fn link_predecessors_of_basic_block(&mut self, block: impl BlockIdArg, predecessors: &[BlockId]) {
        let block = block.into_block_id();
        for &predecessor in predecessors {
            self.link_basic_block(predecessor, block);
        }
    }

    pub fn replace_basic_block_in_predecessors(&mut self, old: impl BlockIdArg, new: impl BlockIdArg) {
        let old = old.into_block_id();
        let new = new.into_block_id();
        let predecessors = self.block(old).predecessor_blocks.clone();
        for predecessor in predecessors {
            let successor_index = self.block(predecessor).successor_blocks.iter().position(|&b| b == old);
            if let Some(index) = successor_index {
                self.block_mut(predecessor).successor_blocks[index] = new;
                self.block_mut(old).remove_predecessor_block(predecessor);
                self.block_mut(new).add_predecessor_block(predecessor);
            }
        }
    }

    pub fn unlink_predecessors_of_basic_block(&mut self, block: impl BlockIdArg) {
        let block = block.into_block_id();
        let predecessors = self.block(block).predecessor_blocks.clone();
        for predecessor in predecessors {
            self.unlink_basic_block(predecessor, block);
        }
    }

    pub fn unlink_successors_of_basic_block(&mut self, block: impl BlockIdArg) {
        let block = block.into_block_id();
        let successors = self.block(block).successor_blocks.clone();
        for successor in successors {
            self.unlink_basic_block(block, successor);
        }
    }

    pub fn unlink_predecessors_and_successors_of_basic_block(&mut self, block: impl BlockIdArg) {
        let block = block.into_block_id();
        self.unlink_predecessors_of_basic_block(block);
        self.unlink_successors_of_basic_block(block);
    }

    pub fn prune_basic_block(&mut self, block: impl BlockIdArg) -> bool {
        let block = block.into_block_id();
        let successors = self.block(block).successor_blocks.clone();
        if successors.len() > 1 {
            return false;
        } else if successors.len() == 1 {
            self.replace_basic_block_in_predecessors(block, successors[0]);
        }
        self.unlink_predecessors_and_successors_of_basic_block(block);
        self.removed_blocks.insert(block);
        true
    }

    fn visit_reachable_blocks(&self, start: BlockId, visited: &mut [bool], mut visit: impl FnMut(BlockId)) {
        let mut stack = vec![start];
        while let Some(b) = stack.pop() {
            if visited[b.get() as usize] {
                continue;
            }
            visited[b.get() as usize] = true;
            visit(b);
            stack.extend(self.blocks[b.get() as usize].successor_blocks.iter().rev().copied().filter(|&succ| !visited[succ.get() as usize]));
        }
    }

    #[doc(alias = "getUnreachableBlocks")]
    pub fn get_unreachable_blocks(&self, arena: &IrArena) -> Vec<BlockId> {
        let start = match self.get_starting_block(arena) {
            Some(b) => b,
            None => return Vec::new(),
        };
        let mut visited = vec![false; self.blocks.len()];
        self.visit_reachable_blocks(start, &mut visited, |_| {});
        self.block_order.iter().filter(|&b| !visited[b.get() as usize]).collect()
    }

    pub fn topological_sort_block_order(&mut self, arena: &IrArena) {
        let start = match self.get_starting_block(arena) {
            Some(b) => b,
            None => return,
        };
        let n = self.blocks.len();
        let live_count = n - self.removed_blocks.len();
        let mut visited = vec![false; n];
        let mut result: Vec<BlockId> = Vec::new();
        self.visit_reachable_blocks(start, &mut visited, |b| result.push(b));
        for index in 0..n {
            let b = BlockId::new(u32::try_from(index).expect("cfg block count exceeds u32")).expect("cfg block id is full");
            if self.removed_blocks.contains(&b) {
                continue;
            }
            if !visited[b.get() as usize] {
                self.visit_reachable_blocks(b, &mut visited, |block| result.push(block));
            }
        }
        if result.len() == live_count {
            self.block_order = BlockOrder::from_vec(result);
        }
    }
}

impl Cfg {
    #[doc(alias = "getDefUseChains")]
    pub fn get_def_use_chains(&self) -> &[DefUseChain] {
        &self.def_use_chains
    }

    #[doc(alias = "buildDefUseChains")]
    pub fn build_def_use_chains(&mut self, arena: &crate::base::ir::IrArena, reg: &mut crate::registry::Registry) {
        self.def_use_chains.clear();
        let string_type_id = reg.string_type_id();
        let mut uses: Vec<crate::base::ir::ValueId> = Vec::new();
        let mut scratch: Vec<crate::base::ir::StmtId> = Vec::new();
        for index in 0..self.blocks.len() {
            let block_id = BlockId::new(u32::try_from(index).expect("cfg block count exceeds u32")).expect("cfg block id is full");
            if self.removed_blocks.contains(&block_id) {
                continue;
            }
            self.build_def_use_chains_for_block(arena, reg, string_type_id, block_id, &mut uses, &mut scratch);
        }
    }

    fn build_def_use_chains_for_block(
        &mut self,
        arena: &crate::base::ir::IrArena,
        reg: &mut crate::registry::Registry,
        string_type_id: u32,
        block_id: BlockId,
        uses: &mut Vec<crate::base::ir::ValueId>,
        scratch: &mut Vec<crate::base::ir::StmtId>,
    ) {
        let stmt_count = self.blocks[block_id.get() as usize].stmts.len();
        for stmt_index in 0..stmt_count {
            let stmt = self.blocks[block_id.get() as usize].stmts[stmt_index];
            uses.clear();
            arena.stmt_uses(stmt, uses);
            if uses.len() <= 1 {
                continue;
            }
            for &value in uses.iter().skip(1) {
                self.handle_def_use_for_value(arena, reg, string_type_id, (value, block_id, stmt, stmt_index), scratch);
            }
        }
    }

    fn handle_def_use_for_value(
        &mut self,
        arena: &crate::base::ir::IrArena,
        reg: &mut crate::registry::Registry,
        string_type_id: u32,
        target: (crate::base::ir::ValueId, BlockId, crate::base::ir::StmtId, usize),
        scratch: &mut Vec<crate::base::ir::StmtId>,
    ) {
        let (value, block, stmt, stmt_index) = target;
        let name = arena.value_to_string(reg, value, string_type_id);
        scratch.clear();
        let block_stmts = self.blocks[block.get() as usize].stmts.clone();
        for index in (0..stmt_index).rev() {
            let before = block_stmts[index];
            let Some(def) = arena.stmt_def(before) else {
                continue;
            };
            if arena.value_to_string(reg, def, string_type_id) == name {
                scratch.push(before);
                break;
            }
        }
        if let Some(&def) = scratch.first() {
            self.def_use_chains.push(DefUseChain::new(value.get(), def.get(), stmt.get()));
            return;
        }
        let mut pending: Vec<BlockId> = self.blocks[block.get() as usize].predecessor_blocks.to_vec();
        let mut walked: std::collections::HashSet<BlockId> = std::collections::HashSet::new();
        while let Some(predecessor) = pending.pop() {
            if self.removed_blocks.contains(&predecessor) {
                continue;
            }
            let predecessor_stmts = self.blocks[predecessor.get() as usize].stmts.clone();
            let mut found = false;
            if let Some(before) = find_def_in_stmts(arena, reg, &predecessor_stmts, &name, string_type_id) {
                scratch.push(before);
                found = true;
            }
            walked.insert(predecessor);
            if found {
                continue;
            }
            for &more in &self.blocks[predecessor.get() as usize].predecessor_blocks {
                enqueue_predecessor(&mut pending, &walked, more);
            }
        }
        let definitions: Vec<crate::base::ir::StmtId> = scratch.clone();
        for def in definitions {
            self.def_use_chains.push(DefUseChain::new(value.get(), def.get(), stmt.get()));
        }
    }
}

fn enqueue_predecessor(pending: &mut Vec<BlockId>, walked: &std::collections::HashSet<BlockId>, more: BlockId) {
    if walked.contains(&more) || pending.contains(&more) {
        return;
    }
    pending.insert(0, more);
}

fn find_def_in_stmts(arena: &crate::base::ir::IrArena, reg: &crate::registry::Registry, stmts: &[crate::base::ir::StmtId], name: &str, string_type_id: u32) -> Option<crate::base::ir::StmtId> {
    for &before in stmts.iter().rev() {
        let Some(def) = arena.stmt_def(before) else {
            continue;
        };
        if arena.value_to_string(reg, def, string_type_id) == name {
            return Some(before);
        }
    }
    None
}
