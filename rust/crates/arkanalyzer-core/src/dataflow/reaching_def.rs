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

use crate::base::ir::{IrArena, StmtId, ValueId};
use crate::graph::cfg::{BlockId, Cfg};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct ReachingDefResult {
    incoming: HashMap<BlockId, HashSet<StmtId>>,
    outgoing: HashMap<BlockId, HashSet<StmtId>>,
}

impl ReachingDefResult {
    #[doc(alias = "getIn")]
    pub fn get_in(&self, block: BlockId) -> HashSet<StmtId> {
        self.incoming.get(&block).cloned().unwrap_or_default()
    }

    #[doc(alias = "getOut")]
    pub fn get_out(&self, block: BlockId) -> HashSet<StmtId> {
        self.outgoing.get(&block).cloned().unwrap_or_default()
    }

    pub fn reaching_definitions_at(&self, arena: &IrArena, reg: &crate::registry::Registry, string_type_id: u32, cfg: &Cfg, block: BlockId, stmt: StmtId) -> HashSet<StmtId> {
        let mut current = self.get_in(block);
        let Some(target) = cfg.blocks.get(block.get() as usize) else {
            return current;
        };
        for &candidate in &target.stmts {
            if candidate == stmt {
                break;
            }
            current = apply_stmt(arena, reg, string_type_id, current, candidate);
        }
        current
    }
}

fn def_key(arena: &IrArena, reg: &crate::registry::Registry, string_type_id: u32, stmt: StmtId) -> String {
    arena.stmt_def(stmt).map(|value| arena.value_to_string(reg, value, string_type_id)).unwrap_or_default()
}

fn apply_stmt(arena: &IrArena, reg: &crate::registry::Registry, string_type_id: u32, mut state: HashSet<StmtId>, stmt: StmtId) -> HashSet<StmtId> {
    let Some(_def) = arena.stmt_def(stmt) else {
        return state;
    };
    let key = def_key(arena, reg, string_type_id, stmt);
    state.retain(|&existing| def_key(arena, reg, string_type_id, existing) != key);
    state.insert(stmt);
    state
}

pub fn compute_reaching_definitions(arena: &IrArena, registry: &crate::registry::Registry, cfg: &Cfg) -> ReachingDefResult {
    let string_type_id = 0;
    let mut result = ReachingDefResult::default();
    for index in 0..cfg.blocks.len() {
        let block = BlockId::new(u32::try_from(index).expect("cfg block count exceeds u32")).expect("cfg block id is valid");
        result.incoming.insert(block, HashSet::new());
        result.outgoing.insert(block, HashSet::new());
    }
    let mut changed = true;
    while changed {
        changed = false;
        for index in 0..cfg.blocks.len() {
            let block = BlockId::new(u32::try_from(index).expect("cfg block count exceeds u32")).expect("cfg block id is valid");
            let predecessors = &cfg.blocks[block.get() as usize].predecessor_blocks;
            let input: HashSet<StmtId> = predecessors.iter().filter_map(|predecessor| result.outgoing.get(predecessor)).flatten().copied().collect();
            let mut output = input.clone();
            for &stmt in &cfg.blocks[block.get() as usize].stmts {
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
    /// Statement sequence in mainline `cfg.getStmts()` order (the CFG block order).
    pub fn statement_ids(cfg: &Cfg) -> Vec<StmtId> {
        cfg.iter_stmts().collect()
    }

    /// Statement-level reaching definitions with mainline `ReachingDefProblem` semantics.
    ///
    /// Each index in the returned sets is a statement position in mainline `cfg.getStmts()` order;
    /// the synthetic `BlockId(i)` keys the statement-level `in`/`out` sets. The entry statement has
    /// no predecessors, every assignment generates its own definition, and an assignment kills
    /// earlier definitions of the same left value (identity, as in the TypeScript map: distinct
    /// field/array refs do not kill each other).
    pub fn compute_statement_level(arena: &IrArena, _reg: &crate::registry::Registry, cfg: &Cfg) -> ReachingDefResult {
        let stmts = Self::statement_ids(cfg);
        let index_of: HashMap<StmtId, usize> = stmts.iter().enumerate().map(|(index, &stmt)| (stmt, index)).collect();
        let mut pred: Vec<Vec<usize>> = vec![Vec::new(); stmts.len()];
        for block in &cfg.blocks {
            let edges = block.stmts.windows(2).filter_map(|window| Some((*index_of.get(&window[0])?, *index_of.get(&window[1])?)));
            for (from, to) in edges {
                add_predecessor_edge(&mut pred, from, to);
            }
            let Some(&last) = block.stmts.last() else { continue };
            let Some(&last_index) = index_of.get(&last) else { continue };
            add_statement_successor_edges(cfg, &index_of, block, last_index, &mut pred);
        }
        let mut def_indices_by_value: HashMap<ValueId, Vec<usize>> = HashMap::new();
        let mut generated: Vec<bool> = vec![false; stmts.len()];
        for (index, &stmt) in stmts.iter().enumerate() {
            if let Some(def) = arena.stmt_def(stmt) {
                generated[index] = true;
                def_indices_by_value.entry(def).or_default().push(index);
            }
        }
        let mut kills: Vec<Vec<usize>> = vec![Vec::new(); stmts.len()];
        for indices in def_indices_by_value.values() {
            for &index in indices {
                kills[index].extend(indices.iter().copied().filter(|&other| other != index));
            }
        }
        let mut incoming: Vec<HashSet<usize>> = vec![HashSet::new(); stmts.len()];
        let mut outgoing: Vec<HashSet<usize>> = vec![HashSet::new(); stmts.len()];
        let mut changed = true;
        while changed {
            changed = relax_statement_level(&pred, &generated, &kills, &mut incoming, &mut outgoing);
        }
        let mut result = ReachingDefResult::default();
        for index in 0..stmts.len() {
            let block = BlockId::new(u32::try_from(index).expect("statement count exceeds u32")).expect("block id is valid");
            result.incoming.entry(block).or_default().extend(incoming[index].iter().map(|&item| stmts[item]));
            result.outgoing.entry(block).or_default().extend(outgoing[index].iter().map(|&item| stmts[item]));
        }
        result
    }
}

fn add_predecessor_edge(pred: &mut [Vec<usize>], from: usize, to: usize) {
    if !pred[to].contains(&from) {
        pred[to].push(from);
    }
}

fn add_statement_successor_edges(cfg: &Cfg, index_of: &HashMap<StmtId, usize>, block: &crate::graph::cfg::BasicBlock, last_index: usize, pred: &mut [Vec<usize>]) {
    let exceptional = block.exceptional_successor_blocks().into_iter().flat_map(|blocks| blocks.iter().copied());
    for successor_block in block.successor_blocks.iter().copied().chain(exceptional) {
        let Some(next) = cfg.blocks.get(successor_block.get() as usize).and_then(|next_block| next_block.stmts.first()) else {
            continue;
        };
        let Some(&next_index) = index_of.get(next) else {
            continue;
        };
        add_predecessor_edge(pred, last_index, next_index);
    }
}

fn relax_statement_level(pred: &[Vec<usize>], generated: &[bool], kills: &[Vec<usize>], incoming: &mut [HashSet<usize>], outgoing: &mut [HashSet<usize>]) -> bool {
    let mut changed = false;
    for index in 0..incoming.len() {
        let mut input: HashSet<usize> = HashSet::new();
        for &predecessor in &pred[index] {
            input.extend(outgoing[predecessor].iter().copied());
        }
        let mut output = input.clone();
        if generated[index] {
            output.insert(index);
        }
        for &killer in &kills[index] {
            output.remove(&killer);
        }
        if incoming[index] != input || outgoing[index] != output {
            incoming[index] = input;
            outgoing[index] = output;
            changed = true;
        }
    }
    changed
}
