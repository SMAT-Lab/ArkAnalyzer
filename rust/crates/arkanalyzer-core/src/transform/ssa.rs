use crate::base::ir::{IrArena, StmtKind, ValueData};
use crate::graph::cfg::{BlockId, Cfg};
use crate::graph::dominance::{DominanceFinder, DominanceTree};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct SsaResult {
    pub phi_blocks: HashMap<BlockId, Vec<String>>,
    pub renamed_locals: usize,
}

pub fn transform_to_ssa(cfg: &mut Cfg, arena: &mut IrArena) -> SsaResult {
    let finder = DominanceFinder::new(cfg);
    let tree = DominanceTree::new(&finder, cfg);
    let mut block_defs: HashMap<BlockId, Vec<String>> = HashMap::new();
    let mut local_blocks: HashMap<String, Vec<BlockId>> = HashMap::new();
    for block in 0..cfg.blocks.len() as u32 {
        let mut defs: Vec<String> = Vec::new();
        for &stmt in &cfg.blocks[block as usize].stmts {
            if let Some(def) = arena.stmt_def(stmt) {
                if let ValueData::Local(local) = arena.value(def) {
                    let name = local.name.clone();
                    defs.push(name.clone());
                    local_blocks.entry(name).or_default().push(block);
                }
            }
        }
        block_defs.insert(block, defs);
    }
    let mut phi_blocks: HashMap<BlockId, Vec<String>> = HashMap::new();
    for (local, blocks) in &local_blocks {
        if blocks.len() < 2 {
            continue;
        }
        let mut placed: HashSet<BlockId> = HashSet::new();
        let mut work: Vec<BlockId> = blocks.clone();
        while let Some(block) = work.pop() {
            for frontier in finder.get_dominance_frontiers(block, cfg) {
                if !placed.insert(frontier) {
                    continue;
                }
                phi_blocks.entry(frontier).or_default().push(local.clone());
                work.push(frontier);
            }
        }
    }
    for (block, locals) in &phi_blocks {
        for local_name in locals {
            let local_id = arena.add_value(ValueData::Local(crate::base::ir::LocalData {
                name: local_name.clone(),
                type_id: 0,
                original_value: None,
                declaring_stmt: None,
                used_stmts: Vec::new(),
                const_flag: false,
            }));
            let args: Vec<u32> = cfg.blocks[*block as usize].predecessor_blocks.iter().map(|_| local_id).collect();
            let arg_to_block: Vec<(u32, u32)> = cfg.blocks[*block as usize].predecessor_blocks.iter().map(|&predecessor| (local_id, predecessor)).collect();
            let phi_id = arena.add_value(ValueData::PhiExpr { args, arg_to_block });
            let stmt_id = arena.add_stmt(StmtKind::Assign { left: local_id, right: phi_id });
            cfg.block_mut(*block).stmts.insert(0, stmt_id);
            cfg.stmt_to_block.insert(crate::base::ids::StmtId::new(stmt_id), crate::base::ids::BlockId::new(*block));
        }
    }
    let mut renamed_locals = 0;
    let mut versions: HashMap<String, u32> = HashMap::new();
    for &block in tree.get_preorder() {
        let stmts: Vec<u32> = cfg.blocks[block as usize].stmts.clone();
        for stmt in stmts {
            if let Some(def) = arena.stmt_def(stmt) {
                if let ValueData::Local(local) = arena.value(def).clone() {
                    let counter = versions.entry(local.name.clone()).or_insert(0);
                    *counter += 1;
                    let renamed = format!("{}#{}", local.name, counter);
                    if let Some(ValueData::Local(target)) = arena_value_mut(arena, def) {
                        target.name = renamed;
                    }
                    renamed_locals += 1;
                }
            }
        }
    }
    SsaResult { phi_blocks, renamed_locals }
}

fn arena_value_mut(arena: &mut IrArena, value_id: u32) -> Option<&mut ValueData> {
    arena.values.get_mut(value_id as usize)
}
