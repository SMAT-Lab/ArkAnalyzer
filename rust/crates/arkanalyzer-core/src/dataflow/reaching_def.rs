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
