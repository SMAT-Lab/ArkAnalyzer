use crate::base::ir::{IrArena, StmtId};
use crate::graph::cfg::{BlockId, Cfg};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct ReachingDefResult {
    incoming: HashMap<BlockId, HashSet<StmtId>>,
    outgoing: HashMap<BlockId, HashSet<StmtId>>,
}

impl ReachingDefResult {
    pub fn get_in(&self, block: BlockId) -> HashSet<StmtId> {
        self.incoming.get(&block).cloned().unwrap_or_default()
    }

    pub fn get_out(&self, block: BlockId) -> HashSet<StmtId> {
        self.outgoing.get(&block).cloned().unwrap_or_default()
    }

    pub fn reaching_definitions_at(&self, arena: &IrArena, reg: &crate::common::registry::Registry, string_type_id: u32, cfg: &Cfg, block: BlockId, stmt: StmtId) -> HashSet<StmtId> {
        let mut current = self.get_in(block);
        if let Some(target) = cfg.blocks.get(block as usize) {
            for &candidate in &target.stmts {
                if candidate == stmt {
                    break;
                }
                current = apply_stmt(arena, reg, string_type_id, current, candidate);
            }
        }
        current
    }
}

fn def_key(arena: &IrArena, reg: &crate::common::registry::Registry, string_type_id: u32, stmt: StmtId) -> String {
    arena.stmt_def(stmt).map(|value| arena.value_to_string(reg, value, string_type_id)).unwrap_or_default()
}

fn apply_stmt(arena: &IrArena, reg: &crate::common::registry::Registry, string_type_id: u32, mut state: HashSet<StmtId>, stmt: StmtId) -> HashSet<StmtId> {
    let Some(_def) = arena.stmt_def(stmt) else {
        return state;
    };
    let key = def_key(arena, reg, string_type_id, stmt);
    state.retain(|&existing| def_key(arena, reg, string_type_id, existing) != key);
    state.insert(stmt);
    state
}

pub fn compute_reaching_definitions(arena: &IrArena, registry: &crate::common::registry::Registry, cfg: &Cfg) -> ReachingDefResult {
    let string_type_id = 0;
    let mut result = ReachingDefResult::default();
    for block in 0..cfg.blocks.len() as u32 {
        result.incoming.insert(block, HashSet::new());
        result.outgoing.insert(block, HashSet::new());
    }
    let mut changed = true;
    while changed {
        changed = false;
        for block in 0..cfg.blocks.len() as u32 {
            let mut input: HashSet<StmtId> = HashSet::new();
            for &predecessor in &cfg.blocks[block as usize].predecessor_blocks {
                for &definition in result.outgoing.get(&predecessor).into_iter().flatten() {
                    input.insert(definition);
                }
            }
            let mut output = input.clone();
            for &stmt in &cfg.blocks[block as usize].stmts {
                output = apply_stmt(arena, registry, string_type_id, output, stmt);
            }
            if result.incoming.get(&block) != Some(&input) || result.outgoing.get(&block) != Some(&output) {
                result.incoming.insert(block, input);
                result.outgoing.insert(block, output);
                changed = true;
            }
        }
    }
    result
}

impl ReachingDefResult {
    pub fn statement_ids(cfg: &Cfg) -> Vec<StmtId> {
        let mut ids = Vec::new();
        for block in &cfg.blocks {
            ids.extend(block.stmts.iter().copied());
        }
        ids
    }

    pub fn compute_statement_level(arena: &IrArena, reg: &crate::common::registry::Registry, cfg: &Cfg) -> ReachingDefResult {
        let stmts = Self::statement_ids(cfg);
        let index_of: HashMap<StmtId, usize> = stmts.iter().enumerate().map(|(index, &stmt)| (stmt, index)).collect();
        let mut succ: Vec<Vec<usize>> = vec![Vec::new(); stmts.len()];
        let mut pred: Vec<Vec<usize>> = vec![Vec::new(); stmts.len()];
        for (block_index, block) in cfg.blocks.iter().enumerate() {
            for window in block.stmts.windows(2) {
                if let (Some(&from), Some(&to)) = (index_of.get(&window[0]), index_of.get(&window[1])) {
                    succ[from].push(to);
                    pred[to].push(from);
                }
            }
            let Some(&last) = block.stmts.last() else { continue };
            let Some(&last_index) = index_of.get(&last) else { continue };
            let _ = block_index;
            for &successor_block in &block.successor_blocks {
                if let Some(next) = cfg.blocks.get(successor_block as usize).and_then(|next_block| next_block.stmts.first()) {
                    if let Some(&next_index) = index_of.get(next) {
                        succ[last_index].push(next_index);
                        pred[next_index].push(last_index);
                    }
                }
            }
        }
        let mut incoming: Vec<HashSet<usize>> = vec![HashSet::new(); stmts.len()];
        let mut outgoing: Vec<HashSet<usize>> = vec![HashSet::new(); stmts.len()];
        if let Some(first) = incoming.first_mut() {
            first.insert(0);
        }
        let mut changed = true;
        while changed {
            changed = false;
            for index in 0..stmts.len() {
                let mut input: HashSet<usize> = HashSet::new();
                for &predecessor in &pred[index] {
                    input.extend(outgoing[predecessor].iter().copied());
                }
                if index == 0 {
                    input.insert(0);
                }
                let mut output = input.clone();
                if let Some(def) = arena.stmt_def(stmts[index]) {
                    let key = def_key(arena, reg, 0, stmts[index]);
                    let killers: Vec<usize> = output.iter().copied().filter(|&definition| def_key(arena, reg, 0, stmts[definition]) == key).collect();
                    for killer in killers {
                        output.remove(&killer);
                    }
                    let _ = def;
                }
                output.insert(index);
                if incoming[index] != input || outgoing[index] != output {
                    incoming[index] = input;
                    outgoing[index] = output;
                    changed = true;
                }
            }
        }
        let mut result = ReachingDefResult::default();
        for index in 0..stmts.len() {
            let block = cfg.blocks.iter().position(|block| block.stmts.contains(&stmts[index])).unwrap_or(0) as u32;
            let _ = block;
            result.incoming.entry(index as u32).or_default().extend(incoming[index].iter().map(|&item| stmts[item]));
            result.outgoing.entry(index as u32).or_default().extend(outgoing[index].iter().map(|&item| stmts[item]));
        }
        result
    }
}
