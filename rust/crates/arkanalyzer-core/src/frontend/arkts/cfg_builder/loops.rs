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

use super::CfgBuilder;
use super::SBId;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;
use crate::registry::Registry;

fn invoke_method_name(reg: &Registry, invoke: &InvokeExprData) -> String {
    if invoke.method_sig_id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            return sig.method_sub_signature.method_name.to_string();
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return sig.method_sub_signature.method_name.to_string();
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                return sig.method_sub_signature.method_name.to_string();
            }
        }
    }
    String::new()
}

impl CfgBuilder {
    pub(super) fn merge_loop_initial_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena) {
        for bb in 0..cfg.blocks.len() as u32 {
            if cfg.removed_blocks.contains(&bb.into()) {
                continue;
            }
            let preds = cfg.block(bb).predecessor_blocks.clone();
            let succs = cfg.block(bb).successor_blocks.clone();
            let stmts = cfg.block(bb).stmts.clone();
            if preds.len() != 1 || succs.len() != 1 || stmts.len() != 1 {
                continue;
            }
            let pred = preds[0];
            if cfg.block(pred).successor_blocks.len() != 1 {
                continue;
            }
            let exc_pred = cfg.block(bb).exceptional_predecessor_blocks().as_ref().map(|v| v.len()).unwrap_or(0);
            let exc_succ = cfg.block(bb).exceptional_successor_blocks().as_ref().map(|v| v.len()).unwrap_or(0);
            let pred_exc_succ = cfg.block(pred).exceptional_successor_blocks().as_ref().map(|v| v.len()).unwrap_or(0);
            if exc_pred != 0 || exc_succ != 0 || pred_exc_succ != 0 {
                continue;
            }
            if !matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }) {
                continue;
            }
            let succ = succs[0];
            let succ_stmts = cfg.block(succ).stmts.clone();
            if succ_stmts.len() == 1 && !matches!(arena.stmt(succ_stmts[0]).kind, StmtKind::If { .. }) {
                continue;
            }
            cfg.block_mut(pred).remove_successor_block(bb.into());
            cfg.block_mut(pred).add_stmt(stmts[0]);
            cfg.update_stmt_to_block(arena, pred, &[stmts[0]]);
            add_missing_loop_successors(cfg, pred, &succs);
            add_missing_loop_predecessors(cfg, pred, bb.into(), &succs);
            cfg.block_mut(bb).stmts.clear();
            cfg.block_mut(bb).predecessor_blocks.clear();
            cfg.block_mut(bb).successor_blocks.clear();
            cfg.removed_blocks.insert(bb.into());
        }
    }

    fn rebuild_range_for_loop_block(&self, cfg: &mut Cfg, arena: &mut IrArena, cond_idx: u32, next_idx: usize) {
        let stmts = cfg.block(cond_idx).stmts.clone();
        let if_idx = stmts.iter().rposition(|&s| matches!(arena.stmt(s).kind, StmtKind::If { .. })).unwrap_or(next_idx);
        let stmts_before = stmts[..next_idx].to_vec();
        let condition_stmts = stmts[next_idx..=if_idx].to_vec();
        let stmts_after = if if_idx + 1 < stmts.len() { stmts[if_idx + 1..].to_vec() } else { Vec::new() };
        let orig_preds = cfg.block(cond_idx).predecessor_blocks.clone();
        let before_preds: Vec<_> = orig_preds.iter().copied().filter(|&p| p < cond_idx.into()).collect();

        cfg.block_mut(cond_idx).stmts = condition_stmts.clone().into();
        cfg.update_stmt_to_block(arena, cond_idx, &condition_stmts);

        if !stmts_before.is_empty() {
            let pre_idx = cfg.blocks.len() as u32;
            let mut pre_block = BasicBlock::new();
            pre_block.id = pre_idx as i32;
            pre_block.stmts = stmts_before.clone().into();
            pre_block.predecessor_blocks = before_preds.clone().into();
            pre_block.successor_blocks = vec![cond_idx.into()].into();
            retarget_successor_blocks(cfg, &before_preds, cond_idx, pre_idx);
            cfg.add_block(arena, pre_block);
            let cond_preds = &mut cfg.block_mut(cond_idx).predecessor_blocks;
            cond_preds.retain(|p| !before_preds.contains(p));
            cond_preds.insert(0, pre_idx.into());
        }

        if !stmts_after.is_empty() {
            let succs = cfg.block(cond_idx).successor_blocks.clone();
            if let Some(&after_block) = succs.first() {
                let mut new_stmts = stmts_after.clone();
                new_stmts.extend(cfg.block(after_block).stmts.iter().copied());
                cfg.block_mut(after_block).stmts = new_stmts.into();
                cfg.update_stmt_to_block(arena, after_block, &stmts_after);
                *cfg.for_of_spliced
                    .entry(crate::base::ids::BlockId::new(after_block.into()).expect("cfg block id is valid"))
                    .or_insert(0) += stmts_after.len();
            }
        }
    }

    pub(super) fn rebuild_loop_block(&self, cfg: &mut Cfg, arena: &mut IrArena, reg: &Registry, cond_idx: u32, loop_sb: SBId, loop_condition_blocks: &std::collections::HashSet<u32>) {
        let empty_loop_body = self.stmts[loop_sb as usize].block.map(|block| self.blocks[block as usize].nexts.len() == 1).unwrap_or(false);
        let stmts = cfg.block(cond_idx).stmts.clone();
        let dummy_idx = stmts
            .iter()
            .position(|&s| arena.stmt_dummy_marker(s) == Some(crate::frontend::arkts::lowering::ir_transformer::DUMMY_LOOP_INITIALIZER_STMT));
        let next_idx = self.find_iterator_next_idx(cfg, arena, reg, cond_idx);
        if dummy_idx.is_none() {
            if let Some(ni) = next_idx {
                self.rebuild_range_for_loop_block(cfg, arena, cond_idx, ni);
            }
            return;
        }
        let dummy_idx = dummy_idx.unwrap();
        let if_idx = stmts
            .iter()
            .rposition(|&s| {
                matches!(arena.stmt(s).kind, StmtKind::If { .. })
                    || arena
                        .stmt_dummy_marker(s)
                        .is_some_and(|marker| marker.starts_with(crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_END))
            })
            .unwrap_or(dummy_idx);
        let (before_end, condition_start) = match next_idx {
            Some(ni) if ni < dummy_idx => (ni, ni),
            _ => (dummy_idx, dummy_idx + 1),
        };
        let stmts_before = stmts[..before_end].to_vec();
        let stmts_after = if if_idx + 1 < stmts.len() { stmts[if_idx + 1..].to_vec() } else { Vec::new() };
        let condition_stmts = stmts[condition_start..=if_idx].to_vec();
        let orig_preds = cfg.block(cond_idx).predecessor_blocks.clone();
        let before_preds: Vec<_> = orig_preds.iter().copied().filter(|&p| p < cond_idx.into()).collect();
        let reenter_preds: Vec<_> = orig_preds.iter().copied().filter(|&p| p > cond_idx.into()).collect();

        cfg.block_mut(cond_idx).stmts = condition_stmts.clone().into();
        cfg.update_stmt_to_block(arena, cond_idx, &condition_stmts);

        if !stmts_before.is_empty() {
            Self::insert_loop_prefix_block(cfg, arena, cond_idx, &stmts_before, &before_preds);
        }
        if empty_loop_body {
            cfg.block_mut(cond_idx).successor_blocks.insert(0, cond_idx.into());
            cfg.block_mut(cond_idx).predecessor_blocks.push(cond_idx.into());
        }
        if !stmts_after.is_empty() {
            Self::rewrite_loop_suffix_blocks(cfg, arena, cond_idx, &stmts_after, empty_loop_body, &reenter_preds, loop_condition_blocks);
        }
    }

    fn insert_loop_prefix_block(cfg: &mut Cfg, arena: &mut IrArena, cond_idx: u32, stmts_before: &[crate::base::ir::StmtId], before_preds: &[crate::base::ids::BlockId]) {
        let pre_idx = cfg.blocks.len() as u32;
        let mut pre_block = BasicBlock::new();
        pre_block.id = pre_idx as i32;
        pre_block.stmts = stmts_before.to_vec().into();
        pre_block.predecessor_blocks = before_preds.to_vec().into();
        pre_block.successor_blocks = vec![cond_idx.into()].into();
        retarget_successor_blocks(cfg, before_preds, cond_idx, pre_idx);
        cfg.add_block(arena, pre_block);
        let cond_preds = &mut cfg.block_mut(cond_idx).predecessor_blocks;
        cond_preds.retain(|p| !before_preds.contains(p));
        cond_preds.insert(0, pre_idx.into());
    }

    fn rewrite_loop_suffix_blocks(
        cfg: &mut Cfg,
        arena: &mut IrArena,
        cond_idx: u32,
        stmts_after: &[crate::base::ir::StmtId],
        empty_loop_body: bool,
        reenter_preds: &[crate::base::ids::BlockId],
        loop_condition_blocks: &std::collections::HashSet<u32>,
    ) {
        if empty_loop_body {
            let inc_idx = cfg.blocks.len() as u32;
            let mut inc_block = BasicBlock::new();
            inc_block.id = inc_idx as i32;
            inc_block.stmts = stmts_after.to_vec().into();
            inc_block.predecessor_blocks = vec![cond_idx.into()].into();
            inc_block.successor_blocks = vec![cond_idx.into()].into();
            cfg.add_block(arena, inc_block);
            cfg.block_mut(cond_idx).successor_blocks[0] = inc_idx.into();
            if let Some(pos) = cfg.block(cond_idx).predecessor_blocks.iter().rposition(|&p| p == cond_idx.into()) {
                cfg.block_mut(cond_idx).predecessor_blocks[pos] = inc_idx.into();
            }
            return;
        }
        if reenter_preds.is_empty() {
            return;
        }
        if reenter_preds.len() == 1 && cfg.block(reenter_preds[0]).successor_blocks.len() == 1 && !loop_condition_blocks.contains(&reenter_preds[0].get()) {
            let reenter = reenter_preds[0];
            cfg.block_mut(reenter).stmts.extend(stmts_after.iter().copied());
            cfg.update_stmt_to_block(arena, reenter, stmts_after);
            return;
        }
        let inc_idx = cfg.blocks.len() as u32;
        let mut inc_block = BasicBlock::new();
        inc_block.id = inc_idx as i32;
        inc_block.stmts = stmts_after.to_vec().into();
        inc_block.predecessor_blocks = reenter_preds.to_vec().into();
        inc_block.successor_blocks = vec![cond_idx.into()].into();
        retarget_successor_blocks(cfg, reenter_preds, cond_idx, inc_idx);
        cfg.add_block(arena, inc_block);
        let cond_preds = &mut cfg.block_mut(cond_idx).predecessor_blocks;
        cond_preds.retain(|p| !reenter_preds.contains(p));
        cond_preds.push(inc_idx.into());
    }

    fn find_iterator_next_idx(&self, cfg: &Cfg, arena: &IrArena, reg: &Registry, cond_idx: u32) -> Option<usize> {
        let stmts = &cfg.block(cond_idx).stmts;
        for (i, &s) in stmts.iter().enumerate() {
            if let StmtKind::Assign { right, .. } = &arena.stmt(s).kind
                && let ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(*right)
                && invoke_method_name(reg, invoke) == "next"
            {
                return Some(i);
            }
        }
        None
    }
}

fn retarget_successor_blocks(cfg: &mut Cfg, preds: &[crate::base::ids::BlockId], from: u32, to: u32) {
    for &p in preds {
        for s in cfg.block_mut(p).successor_blocks.iter_mut() {
            if *s == from.into() {
                *s = to.into();
            }
        }
    }
}

fn add_missing_loop_successors(cfg: &mut Cfg, pred: crate::base::ids::BlockId, succs: &[crate::base::ids::BlockId]) {
    for &s in succs {
        if !cfg.block(pred).successor_blocks.contains(&s) {
            cfg.block_mut(pred).add_successor_block(s);
        }
    }
}

fn add_missing_loop_predecessors(cfg: &mut Cfg, pred: crate::base::ids::BlockId, removed: crate::base::ids::BlockId, succs: &[crate::base::ids::BlockId]) {
    for &s in succs {
        cfg.block_mut(s).remove_predecessor_block(removed);
        if !cfg.block(s).predecessor_blocks.contains(&pred) {
            cfg.block_mut(s).add_predecessor_block(pred);
        }
    }
}
