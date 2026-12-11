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
    pub stmt_to_block: HashMap<StmtId, BlockId>,
    pub starting_stmt: Option<StmtId>,
    pub def_use_chains: Vec<DefUseChain>,
    pub removed_blocks: std::collections::HashSet<BlockId>,
    pub entry_block: u32,
    pub block_remap: std::collections::HashMap<BlockId, BlockId>,
    pub for_of_spliced: std::collections::HashMap<BlockId, usize>,
}

impl Cfg {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_block(&mut self, block: BasicBlock) -> BlockId {
        let id = self.blocks.len() as BlockId;
        for &stmt in &block.stmts {
            self.stmt_to_block.insert(stmt, id);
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
        if let Some(block) = self.starting_stmt.and_then(|s| self.stmt_to_block.get(&s).copied()) {
            return Some(block);
        }
        if self.blocks.is_empty() {
            return None;
        }
        if !self.removed_blocks.contains(&self.entry_block) {
            return Some(self.entry_block);
        }
        self.block_order.iter().copied().find(|block| !self.removed_blocks.contains(block))
    }
    pub fn set_starting_stmt(&mut self, stmt: StmtId) {
        self.starting_stmt = Some(stmt);
    }

    pub fn update_stmt_to_block(&mut self, block: BlockId, changed: &[StmtId]) {
        for &stmt in changed {
            self.stmt_to_block.insert(stmt, block);
        }
    }

    pub fn insert_after(&mut self, to_insert: &[StmtId], point: StmtId) -> usize {
        let block = match self.stmt_to_block.get(&point).copied() {
            Some(b) => b,
            None => return 0,
        };
        self.update_stmt_to_block(block, to_insert);
        self.blocks[block as usize].insert_after(to_insert, point)
    }
    pub fn insert_before(&mut self, to_insert: &[StmtId], point: StmtId) -> usize {
        let block = match self.stmt_to_block.get(&point).copied() {
            Some(b) => b,
            None => return 0,
        };
        self.update_stmt_to_block(block, to_insert);
        self.blocks[block as usize].insert_before(to_insert, point)
    }
    pub fn remove(&mut self, stmt: StmtId) {
        if let Some(block) = self.stmt_to_block.remove(&stmt) {
            self.blocks[block as usize].remove(stmt);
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
