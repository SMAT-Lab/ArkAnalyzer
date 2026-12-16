use crate::base::def_use_chain::DefUseChain;
use crate::base::ir::StmtId;
use std::collections::HashMap;

pub type BlockId = u32;

#[derive(Clone, Debug)]
pub struct BasicBlock {
    pub id: i32,
    pub stmts: Vec<StmtId>,
    pub predecessor_blocks: Vec<BlockId>,
    pub successor_blocks: Vec<BlockId>,
    pub exceptional_successor_blocks: Option<Box<Vec<BlockId>>>,
    pub exceptional_predecessor_blocks: Option<Box<Vec<BlockId>>>,
}

impl Default for BasicBlock {
    fn default() -> Self {
        Self {
            id: -1,
            stmts: Vec::new(),
            predecessor_blocks: Vec::new(),
            successor_blocks: Vec::new(),
            exceptional_successor_blocks: None,
            exceptional_predecessor_blocks: None,
        }
    }
}

impl BasicBlock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_stmt(&mut self, stmt: StmtId) {
        self.stmts.push(stmt);
    }
    pub fn add_head(&mut self, stmts: &[StmtId]) {
        let mut new_stmts = stmts.to_vec();
        new_stmts.append(&mut self.stmts);
        self.stmts = new_stmts;
    }
    pub fn add_tail(&mut self, stmts: &[StmtId]) {
        self.stmts.extend_from_slice(stmts);
    }
    pub fn get_head(&self) -> Option<StmtId> {
        self.stmts.first().copied()
    }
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
    pub fn set_successor_block(&mut self, index: usize, block: BlockId) -> bool {
        match self.successor_blocks.get_mut(index) {
            Some(slot) => {
                *slot = block;
                true
            }
            None => false,
        }
    }
    pub fn set_predecessor_block(&mut self, index: usize, block: BlockId) -> bool {
        match self.predecessor_blocks.get_mut(index) {
            Some(slot) => {
                *slot = block;
                true
            }
            None => false,
        }
    }
    pub fn remove_successor_block(&mut self, block: BlockId) -> bool {
        match self.successor_blocks.iter().position(|&b| b == block) {
            Some(index) => {
                self.successor_blocks.remove(index);
                true
            }
            None => false,
        }
    }
    pub fn remove_predecessor_block(&mut self, block: BlockId) -> bool {
        match self.predecessor_blocks.iter().position(|&b| b == block) {
            Some(index) => {
                self.predecessor_blocks.remove(index);
                true
            }
            None => false,
        }
    }
    pub fn add_exceptional_successor_block(&mut self, block: BlockId) {
        self.exceptional_successor_blocks.get_or_insert_with(|| Box::new(Vec::new())).push(block);
    }
    pub fn add_exceptional_predecessor_block(&mut self, block: BlockId) {
        self.exceptional_predecessor_blocks.get_or_insert_with(|| Box::new(Vec::new())).push(block);
    }
}

#[derive(Default)]
pub struct Cfg {
    pub blocks: Vec<BasicBlock>,
    pub block_order: Vec<BlockId>,
    pub stmt_to_block: HashMap<crate::base::ids::StmtId, crate::base::ids::BlockId>,
    pub starting_stmt: Option<crate::base::ids::StmtId>,
    pub starting_block: Option<crate::base::ids::BlockId>,
    pub def_use_chains: Vec<DefUseChain>,
    pub removed_blocks: std::collections::HashSet<BlockId>,
    pub entry_block: crate::base::ids::BlockId,
    pub block_remap: std::collections::HashMap<crate::base::ids::BlockId, crate::base::ids::BlockId>,
    pub for_of_spliced: std::collections::HashMap<crate::base::ids::BlockId, usize>,
    pub traps: Vec<crate::base::trap::Trap>,
    pub switches: Vec<SwitchRegion>,
    pub try_regions: Vec<TryRegion>,
}

#[derive(Clone, Debug, Default)]
pub struct TryRegion {
    pub try_blocks: Vec<crate::base::ids::BlockId>,
    pub catch_blocks: Vec<crate::base::ids::BlockId>,
    pub finally_blocks: Vec<crate::base::ids::BlockId>,
    pub exit: Option<crate::base::ids::BlockId>,
}

#[derive(Clone, Debug, Default)]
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

    pub fn add_block(&mut self, block: BasicBlock) -> BlockId {
        let id = self.blocks.len() as BlockId;
        for &stmt in &block.stmts {
            self.stmt_to_block.insert(crate::base::ids::StmtId::new(stmt), crate::base::ids::BlockId::new(id));
        }
        self.blocks.push(block);
        self.block_order.push(id);
        id
    }

    pub fn block(&self, id: BlockId) -> &BasicBlock {
        &self.blocks[id as usize]
    }
    pub fn block_mut(&mut self, id: BlockId) -> &mut BasicBlock {
        &mut self.blocks[id as usize]
    }
    pub fn get_blocks(&self) -> &[BlockId] {
        &self.block_order
    }

    pub fn get_stmts(&self) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        for &bid in &self.block_order {
            stmts.extend_from_slice(&self.blocks[bid as usize].stmts);
        }
        stmts
    }

    pub fn get_starting_block(&self) -> Option<BlockId> {
        if let Some(block) = self.starting_stmt.and_then(|s| self.stmt_to_block.get(&s).map(|block| block.get())) {
            return Some(block);
        }
        if let Some(block) = self.starting_block.map(|block| block.get()) {
            if !self.removed_blocks.contains(&block) {
                return Some(block);
            }
        }
        if self.blocks.is_empty() {
            return None;
        }
        if !self.removed_blocks.contains(&self.entry_block.get()) {
            return Some(self.entry_block.get());
        }
        self.block_order.iter().copied().find(|block| !self.removed_blocks.contains(block))
    }

    /// Caches the starting block before the build-phase statement index is released.
    pub fn cache_starting_block(&mut self) {
        if self.starting_block.is_none() {
            self.starting_block = self.get_starting_block().map(crate::base::ids::BlockId::new);
        }
    }

    /// Rebuilds `stmt_to_block` from the block layout after the build-phase index has been released.
    pub fn rebuild_stmt_maps(&mut self) {
        self.stmt_to_block.clear();
        for (index, block) in self.blocks.iter().enumerate() {
            let id = index as BlockId;
            if self.removed_blocks.contains(&id) {
                continue;
            }
            for &stmt in &block.stmts {
                self.stmt_to_block.insert(crate::base::ids::StmtId::new(stmt), crate::base::ids::BlockId::new(id));
            }
        }
        self.starting_block = self.get_starting_block().map(crate::base::ids::BlockId::new);
    }
    pub fn set_starting_stmt(&mut self, stmt: StmtId) {
        self.starting_stmt = Some(crate::base::ids::StmtId::new(stmt));
    }

    pub fn update_stmt_to_block(&mut self, block: BlockId, changed: &[StmtId]) {
        for &stmt in changed {
            self.stmt_to_block.insert(crate::base::ids::StmtId::new(stmt), crate::base::ids::BlockId::new(block));
        }
    }

    pub fn insert_after(&mut self, to_insert: &[StmtId], point: StmtId) -> usize {
        let block = match self.stmt_to_block.get(&crate::base::ids::StmtId::new(point)).map(|block| block.get()) {
            Some(b) => b,
            None => return 0,
        };
        self.update_stmt_to_block(block, to_insert);
        self.blocks[block as usize].insert_after(to_insert, point)
    }
    pub fn insert_before(&mut self, to_insert: &[StmtId], point: StmtId) -> usize {
        let block = match self.stmt_to_block.get(&crate::base::ids::StmtId::new(point)).map(|block| block.get()) {
            Some(b) => b,
            None => return 0,
        };
        self.update_stmt_to_block(block, to_insert);
        self.blocks[block as usize].insert_before(to_insert, point)
    }
    pub fn remove(&mut self, stmt: StmtId) {
        if let Some(block) = self.stmt_to_block.remove(&crate::base::ids::StmtId::new(stmt)) {
            self.blocks[block.get() as usize].remove(stmt);
        }
    }

    pub fn link_basic_block(&mut self, predecessor: BlockId, successor: BlockId) {
        self.block_mut(predecessor).add_successor_block(successor);
        self.block_mut(successor).add_predecessor_block(predecessor);
    }

    pub fn unlink_basic_block(&mut self, predecessor: BlockId, successor: BlockId) {
        self.block_mut(predecessor).remove_successor_block(successor);
        self.block_mut(successor).remove_predecessor_block(predecessor);
    }

    pub fn link_exceptional_basic_block(&mut self, predecessor: BlockId, exceptional_successor: BlockId) {
        self.block_mut(predecessor).add_exceptional_successor_block(exceptional_successor);
        self.block_mut(exceptional_successor).add_exceptional_predecessor_block(predecessor);
    }

    pub fn link_predecessors_of_basic_block(&mut self, block: BlockId, predecessors: &[BlockId]) {
        for &predecessor in predecessors {
            self.link_basic_block(predecessor, block);
        }
    }

    pub fn replace_basic_block_in_predecessors(&mut self, old: BlockId, new: BlockId) {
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

    pub fn unlink_predecessors_of_basic_block(&mut self, block: BlockId) {
        let predecessors = self.block(block).predecessor_blocks.clone();
        for predecessor in predecessors {
            self.unlink_basic_block(predecessor, block);
        }
    }

    pub fn unlink_successors_of_basic_block(&mut self, block: BlockId) {
        let successors = self.block(block).successor_blocks.clone();
        for successor in successors {
            self.unlink_basic_block(block, successor);
        }
    }

    pub fn unlink_predecessors_and_successors_of_basic_block(&mut self, block: BlockId) {
        self.unlink_predecessors_of_basic_block(block);
        self.unlink_successors_of_basic_block(block);
    }

    pub fn prune_basic_block(&mut self, block: BlockId) -> bool {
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

    pub fn get_unreachable_blocks(&self) -> Vec<BlockId> {
        let start = match self.get_starting_block() {
            Some(b) => b,
            None => return Vec::new(),
        };
        let mut visited = vec![false; self.blocks.len()];
        let mut stack = vec![start];
        while let Some(b) = stack.pop() {
            if visited[b as usize] {
                continue;
            }
            visited[b as usize] = true;
            for &succ in &self.blocks[b as usize].successor_blocks {
                if !visited[succ as usize] {
                    stack.push(succ);
                }
            }
        }
        self.block_order.iter().copied().filter(|&b| !visited[b as usize]).collect()
    }

    pub fn topological_sort_block_order(&mut self) {
        let start = match self.get_starting_block() {
            Some(b) => b,
            None => return,
        };
        let n = self.blocks.len();
        let live_count = n - self.removed_blocks.len();
        let mut visited = vec![false; n];
        let mut result: Vec<BlockId> = Vec::new();
        let mut stack = vec![start];
        while let Some(b) = stack.pop() {
            if visited[b as usize] {
                continue;
            }
            visited[b as usize] = true;
            result.push(b);
            for &succ in self.blocks[b as usize].successor_blocks.iter().rev() {
                if !visited[succ as usize] {
                    stack.push(succ);
                }
            }
        }
        for b in 0..n as BlockId {
            if self.removed_blocks.contains(&b) {
                continue;
            }
            if !visited[b as usize] {
                let mut stack2 = vec![b];
                while let Some(cur) = stack2.pop() {
                    if visited[cur as usize] {
                        continue;
                    }
                    visited[cur as usize] = true;
                    result.push(cur);
                    for &succ in self.blocks[cur as usize].successor_blocks.iter().rev() {
                        if !visited[succ as usize] {
                            stack2.push(succ);
                        }
                    }
                }
            }
        }
        if result.len() == live_count {
            self.block_order = result;
        }
    }
}

impl Cfg {
    pub fn get_def_use_chains(&self) -> &[DefUseChain] {
        &self.def_use_chains
    }

    pub fn build_def_use_chains(&mut self, arena: &crate::base::ir::IrArena, reg: &mut crate::common::registry::Registry) {
        self.def_use_chains.clear();
        let string_type_id = reg.string_type_id();
        let mut uses: Vec<crate::base::ir::ValueId> = Vec::new();
        let mut scratch: Vec<crate::base::ir::ValueId> = Vec::new();
        for block_id in 0..self.blocks.len() as u32 {
            if self.removed_blocks.contains(&block_id) {
                continue;
            }
            let stmt_count = self.blocks[block_id as usize].stmts.len();
            for stmt_index in 0..stmt_count {
                let stmt = self.blocks[block_id as usize].stmts[stmt_index];
                uses.clear();
                arena.stmt_uses(stmt, &mut uses);
                if uses.len() <= 1 {
                    continue;
                }
                for &value in uses.iter().skip(1) {
                    self.handle_def_use_for_value(arena, reg, string_type_id, (value, block_id, stmt, stmt_index), &mut scratch);
                }
            }
        }
    }

    fn handle_def_use_for_value(
        &mut self,
        arena: &crate::base::ir::IrArena,
        reg: &mut crate::common::registry::Registry,
        string_type_id: u32,
        target: (crate::base::ir::ValueId, u32, crate::base::ir::StmtId, usize),
        scratch: &mut Vec<crate::base::ir::StmtId>,
    ) {
        let (value, block, stmt, stmt_index) = target;
        let name = arena.value_to_string(reg, value, string_type_id);
        scratch.clear();
        let block_stmts = self.blocks[block as usize].stmts.clone();
        for index in (0..stmt_index).rev() {
            let before = block_stmts[index];
            if let Some(def) = arena.stmt_def(before) {
                if arena.value_to_string(reg, def, string_type_id) == name {
                    scratch.push(before);
                    break;
                }
            }
        }
        if let Some(&def) = scratch.first() {
            self.def_use_chains.push(DefUseChain::new(value, def, stmt));
            return;
        }
        let mut pending: Vec<u32> = self.blocks[block as usize].predecessor_blocks.to_vec();
        let mut walked: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(predecessor) = pending.pop() {
            if self.removed_blocks.contains(&predecessor) {
                continue;
            }
            let predecessor_stmts = self.blocks[predecessor as usize].stmts.clone();
            let mut found = false;
            for &before in predecessor_stmts.iter().rev() {
                if let Some(def) = arena.stmt_def(before) {
                    if arena.value_to_string(reg, def, string_type_id) == name {
                        scratch.push(before);
                        found = true;
                        break;
                    }
                }
            }
            walked.insert(predecessor);
            if found {
                continue;
            }
            for &more in &self.blocks[predecessor as usize].predecessor_blocks {
                if !walked.contains(&more) && !pending.contains(&more) {
                    pending.insert(0, more);
                }
            }
        }
        let definitions: Vec<crate::base::ir::StmtId> = scratch.clone();
        for def in definitions {
            self.def_use_chains.push(DefUseChain::new(value, def, stmt));
        }
    }
}
