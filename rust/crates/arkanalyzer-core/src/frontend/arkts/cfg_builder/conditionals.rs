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

use super::CfgArena;
use super::CfgBuilder;
use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;

/// Mainline `ConditionBuilder` temp-reassign retargeting: keep the right-hand operand words
/// but move the left operand position to the final target local's position.
fn retarget_assign_left_position(arena: &mut IrArena, stmt: StmtId, target_position: Option<[crate::base::position::LineCol; 2]>) {
    let Some(target_position) = target_position else {
        return;
    };
    let Some(current) = arena.copy_operand_positions_packed(stmt) else {
        return;
    };
    if current.len() < 2 {
        return;
    }
    let mut packed = Vec::with_capacity(current.len());
    packed.push(target_position[0]);
    packed.push(target_position[1]);
    packed.extend_from_slice(&current[2..]);
    arena.set_stmt_operand_original_positions_packed(stmt, packed);
}

impl CfgBuilder {
    fn find_first_conditional_in_stmts(&self, arena: &IrArena, stmts: &[StmtId]) -> Option<(usize, usize, usize)> {
        let true_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT;
        let false_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT;
        let end_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_END_STMT;
        let mut if_true_pos: i32 = -1;
        let mut if_false_pos: i32 = -1;
        let mut end_pos: i32 = -1;
        let mut index_no = String::new();
        for (i, &s) in stmts.iter().enumerate() {
            let Some(marker) = arena.stmt_dummy_marker(s) else {
                continue;
            };
            if marker.starts_with(true_prefix) && if_true_pos == -1 {
                if_true_pos = i as i32;
                index_no = marker[true_prefix.len()..].to_string();
            } else if marker == format!("{}{}", false_prefix, index_no) && if_true_pos != -1 {
                if_false_pos = i as i32;
            } else if marker == format!("{}{}", end_prefix, index_no) && if_true_pos != -1 {
                end_pos = i as i32;
            }
        }
        if if_true_pos == -1 || if_false_pos == -1 || end_pos == -1 {
            return None;
        }
        Some((if_true_pos as usize, if_false_pos as usize, end_pos as usize))
    }

    fn remove_unnecessary_conditional_block(&self, cfg: &mut Cfg, arena: &mut IrArena, bottom_idx: u32) -> Vec<crate::base::ids::BlockId> {
        let first_stmt = match cfg.block(bottom_idx).stmts.first() {
            Some(&s) => s,
            None => return vec![bottom_idx.into()],
        };
        let (target_value, temp_result_value) = match &arena.stmt(first_stmt).kind {
            StmtKind::Assign { left, right } => (*left, *right),
            _ => return vec![bottom_idx.into()],
        };
        if !matches!(arena.value(target_value), ValueData::Local(_)) {
            return vec![bottom_idx.into()];
        }
        if !matches!(arena.value(temp_result_value), ValueData::Local(l) if crate::base::ir::local_str(&arena.strings, l).starts_with('%')) {
            return vec![bottom_idx.into()];
        }
        let target_value_position = arena.get_operand_original_position_packed(first_stmt, 0);
        let preds = cfg.block(bottom_idx).predecessor_blocks.clone();
        let mut new_preds: Vec<crate::base::ids::BlockId> = Vec::new();
        for pred in preds {
            let mut replace_success = false;
            let mut env = CfgArena { cfg: &mut *cfg, arena: &mut *arena };
            new_preds.extend(self.replace_temp_recursively(&mut env, pred.into(), target_value, temp_result_value, target_value_position, &mut replace_success));
        }
        cfg.unlink_predecessors_of_basic_block(bottom_idx);
        cfg.block_mut(bottom_idx).remove_head();
        if cfg.block(bottom_idx).stmts.is_empty() {
            let succs = cfg.block(bottom_idx).successor_blocks.clone();
            cfg.unlink_successors_of_basic_block(bottom_idx);
            cfg.removed_blocks.insert(bottom_idx.into());
            Self::link_every_block(cfg, &new_preds, &succs);
            new_preds
        } else {
            cfg.link_predecessors_of_basic_block(bottom_idx, &new_preds);
            vec![bottom_idx.into()]
        }
    }

    fn link_every_block(cfg: &mut Cfg, preds: &[crate::base::ids::BlockId], succs: &[crate::base::ids::BlockId]) {
        for &np in preds {
            for &s in succs {
                cfg.link_basic_block(np, s);
            }
        }
    }

    fn split_logical_block(&self, cfg: &mut Cfg, arena: &mut IrArena, block_idx: u32, signal_pos: usize, end_pos: usize, is_or: bool) -> Option<u32> {
        let successors = cfg.block(block_idx).successor_blocks.clone();
        if successors.len() != 1 && successors.len() != 2 {
            return None;
        }
        let stmts = cfg.block(block_idx).stmts.clone();
        let second_stmts = stmts[signal_pos + 1..end_pos].to_vec();
        let kept_stmts = stmts[..signal_pos].to_vec();
        let signal_stmt = stmts[signal_pos];
        let end_stmt = stmts[end_pos];
        let true_block = successors[0];
        let false_block = if successors.len() == 2 { successors[1] } else { successors[0] };

        let second_idx = cfg.blocks.len() as u32;
        let mut second = BasicBlock::new();
        second.id = second_idx as i32;
        second.stmts = second_stmts.into();
        cfg.add_block(arena, second);

        cfg.block_mut(block_idx).stmts = kept_stmts.into();
        cfg.block_mut(block_idx).successor_blocks.clear();
        cfg.remove(arena, signal_stmt);
        cfg.remove(arena, end_stmt);
        cfg.block_mut(false_block).remove_predecessor_block(block_idx.into());
        if true_block != false_block {
            cfg.block_mut(true_block).remove_predecessor_block(block_idx.into());
        }
        if is_or {
            Self::link_blocks(cfg, block_idx, true_block.into());
            Self::link_blocks(cfg, block_idx, second_idx);
            Self::link_blocks(cfg, second_idx, true_block.into());
            Self::link_blocks(cfg, second_idx, false_block.into());
        } else {
            Self::link_blocks(cfg, block_idx, second_idx);
            Self::link_blocks(cfg, block_idx, false_block.into());
            Self::link_blocks(cfg, second_idx, true_block.into());
            Self::link_blocks(cfg, second_idx, false_block.into());
        }
        Some(second_idx)
    }

    fn rebuild_single_conditional_block(&self, cfg: &mut Cfg, arena: &mut IrArena, block_idx: u32) {
        let (if_true_pos, if_false_pos, end_pos) = match self.find_first_conditional_operator(cfg, arena, block_idx) {
            Some(p) => p,
            None => return,
        };
        let stmts = cfg.block(block_idx).stmts.clone();
        let top_stmts = stmts[..if_true_pos].to_vec();
        let true_stmts = stmts[if_true_pos + 1..if_false_pos].to_vec();
        let false_stmts = stmts[if_false_pos + 1..end_pos].to_vec();
        let rest_stmts = if end_pos + 1 < stmts.len() { stmts[end_pos + 1..].to_vec() } else { Vec::new() };
        let orig_succs = cfg.block(block_idx).successor_blocks.clone();
        let orig_preds = cfg.block(block_idx).predecessor_blocks.clone();
        let top_idx = cfg.blocks.len() as u32;
        let mut top_block = BasicBlock::new();
        top_block.id = top_idx as i32;
        top_block.stmts = top_stmts.clone().into();
        cfg.add_block(arena, top_block);
        if cfg.entry_block.get() == block_idx {
            cfg.entry_block = crate::base::ids::BlockId::new(top_idx).expect("cfg block id is valid");
        }
        for &p in &orig_preds {
            let mut succs = cfg.block(p).successor_blocks.clone();
            Self::redirect_successor(&mut succs, block_idx.into(), top_idx.into());
            cfg.block_mut(p).successor_blocks = succs;
            cfg.block_mut(top_idx).add_predecessor_block(p);
        }
        for &s in &stmts {
            if arena
                .stmt_dummy_marker(s)
                .is_some_and(|marker| marker.starts_with(crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR))
            {
                cfg.remove(arena, s);
            }
        }
        cfg.block_mut(block_idx).stmts.clear();
        cfg.removed_blocks.insert(block_idx.into());
        cfg.block_remap.insert(
            crate::base::ids::BlockId::new(block_idx).expect("cfg block id is valid"),
            crate::base::ids::BlockId::new(top_idx).expect("cfg block id is valid"),
        );
        for &s in &orig_succs {
            cfg.block_mut(block_idx).remove_successor_block(s);
            cfg.block_mut(s).remove_predecessor_block(block_idx.into());
        }
        let (true_top, true_bottoms) = self.generate_conditional_branch(cfg, arena, &true_stmts);
        let (false_top, false_bottoms) = self.generate_conditional_branch(cfg, arena, &false_stmts);
        cfg.block_mut(top_idx).add_successor_block(true_top);
        cfg.block_mut(top_idx).add_successor_block(false_top);
        cfg.block_mut(true_top).add_predecessor_block(top_idx.into());
        cfg.block_mut(false_top).add_predecessor_block(top_idx.into());
        let mut bottoms = true_bottoms;
        bottoms.extend(false_bottoms);
        if rest_stmts.is_empty() {
            Self::attach_successors(cfg, &bottoms, &orig_succs);
        } else {
            let bottom_idx = cfg.blocks.len() as u32;
            let mut bottom_block = BasicBlock::new();
            bottom_block.id = bottom_idx as i32;
            bottom_block.stmts = rest_stmts.clone().into();
            bottom_block.successor_blocks = orig_succs.clone();
            cfg.add_block(arena, bottom_block);
            cfg.update_stmt_to_block(arena, bottom_idx, &rest_stmts);
            cfg.link_predecessors_of_basic_block(bottom_idx, &bottoms);
            for &s in &orig_succs {
                cfg.block_mut(s).add_predecessor_block(bottom_idx.into());
            }
            self.remove_unnecessary_conditional_block(cfg, arena, bottom_idx);
            if !cfg.removed_blocks.contains(&bottom_idx.into()) && self.find_first_conditional_operator(cfg, arena, bottom_idx).is_some() {
                self.rebuild_single_conditional_block(cfg, arena, bottom_idx);
            }
        }
    }

    fn redirect_successor(succs: &mut [crate::base::ids::BlockId], from: crate::base::ids::BlockId, to: crate::base::ids::BlockId) {
        for s in succs {
            if *s == from {
                *s = to;
            }
        }
    }

    fn attach_successors(cfg: &mut Cfg, bottoms: &[crate::base::ids::BlockId], succs: &crate::graph::cfg::EdgeList) {
        for &b in bottoms {
            cfg.block_mut(b).successor_blocks = succs.clone();
            for &s in succs {
                cfg.block_mut(s).add_predecessor_block(b);
            }
        }
    }

    pub(super) fn link_blocks(cfg: &mut Cfg, from: u32, to: u32) {
        cfg.block_mut(from).add_successor_block(to.into());
        cfg.block_mut(to).add_predecessor_block(from.into());
    }

    fn split_logical_recursive(&self, cfg: &mut Cfg, arena: &mut IrArena, block_idx: u32) {
        if let Some((signal_pos, end_pos, is_or)) = self.find_logical_operator(cfg, arena, block_idx) {
            if let Some(second_idx) = self.split_logical_block(cfg, arena, block_idx, signal_pos, end_pos, is_or) {
                self.split_logical_recursive(cfg, arena, block_idx);
                self.split_logical_recursive(cfg, arena, second_idx);
            }
        }
    }

    fn find_logical_operator(&self, cfg: &Cfg, arena: &IrArena, block_idx: u32) -> Option<(usize, usize, bool)> {
        let stmts = &cfg.block(block_idx).stmts;
        let end_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_END;
        let or_signal = crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_OR_SIGNAL;
        let and_signal = crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_AND_SIGNAL;
        for signal in [or_signal, and_signal] {
            if let Some((signal_pos, end_pos)) = self.find_logical_signal(arena, stmts, signal, end_prefix) {
                return Some((signal_pos, end_pos, signal == or_signal));
            }
        }
        None
    }

    fn find_logical_signal(&self, arena: &IrArena, stmts: &[StmtId], signal: &str, end_prefix: &str) -> Option<(usize, usize)> {
        let mut signal_pos: i32 = -1;
        let mut end_pos: i32 = -1;
        let mut depth_no = String::new();
        for i in (0..stmts.len()).rev() {
            let Some(marker) = arena.stmt_dummy_marker(stmts[i]) else {
                continue;
            };
            if marker.starts_with(end_prefix) && end_pos == -1 {
                end_pos = i as i32;
                depth_no = marker[end_prefix.len()..].to_string();
            } else if marker == format!("{}{}", signal, depth_no) {
                signal_pos = i as i32;
            }
        }
        if signal_pos != -1 { Some((signal_pos as usize, end_pos as usize)) } else { None }
    }

    fn generate_conditional_branch(&self, cfg: &mut Cfg, arena: &mut IrArena, stmts: &[StmtId]) -> (crate::base::ids::BlockId, Vec<crate::base::ids::BlockId>) {
        let (it_pos, if_pos, end_pos) = match self.find_first_conditional_in_stmts(arena, stmts) {
            Some(p) => p,
            None => {
                let idx = cfg.blocks.len() as u32;
                let idx = crate::base::ids::BlockId::new(idx).expect("cfg block id is valid");
                let mut block = BasicBlock::new();
                block.id = idx.get() as i32;
                block.stmts = stmts.to_vec().into();
                cfg.add_block(arena, block);
                cfg.update_stmt_to_block(arena, idx, stmts);
                return (idx, vec![idx]);
            }
        };
        let top_idx = cfg.blocks.len() as u32;
        let top_idx = crate::base::ids::BlockId::new(top_idx).expect("cfg block id is valid");
        let mut top = BasicBlock::new();
        top.id = top_idx.get() as i32;
        top.stmts = stmts[..it_pos].to_vec().into();
        let top_stmts = top.stmts.clone();
        cfg.add_block(arena, top);
        cfg.update_stmt_to_block(arena, top_idx, &top_stmts);
        let (true_top, true_bottoms) = self.generate_conditional_branch(cfg, arena, &stmts[it_pos + 1..if_pos]);
        let (false_top, false_bottoms) = self.generate_conditional_branch(cfg, arena, &stmts[if_pos + 1..end_pos]);
        cfg.block_mut(top_idx).add_successor_block(true_top);
        cfg.block_mut(top_idx).add_successor_block(false_top);
        cfg.block_mut(true_top).add_predecessor_block(top_idx);
        cfg.block_mut(false_top).add_predecessor_block(top_idx);
        let mut bottoms = true_bottoms;
        bottoms.extend(false_bottoms);
        if end_pos + 1 < stmts.len() {
            let rest = stmts[end_pos + 1..].to_vec();
            let extra_idx = cfg.blocks.len() as u32;
            let extra_idx = crate::base::ids::BlockId::new(extra_idx).expect("cfg block id is valid");
            let mut extra = BasicBlock::new();
            extra.id = extra_idx.get() as i32;
            extra.stmts = rest.clone().into();
            cfg.add_block(arena, extra);
            cfg.update_stmt_to_block(arena, extra_idx, &rest);
            cfg.link_predecessors_of_basic_block(extra_idx, &bottoms);
            bottoms = vec![extra_idx];
        }
        (top_idx, bottoms)
    }

    fn find_first_conditional_operator(&self, cfg: &Cfg, arena: &IrArena, block_idx: u32) -> Option<(usize, usize, usize)> {
        self.find_first_conditional_in_stmts(arena, &cfg.block(block_idx).stmts)
    }

    fn resolve_bottom_blocks_for_temp_reassign(
        &self,
        env: &mut CfgArena<'_>,
        reassign: Option<StmtId>,
        block_idx: u32,
        target_value: crate::base::ir::ValueId,
        target_value_position: Option<[crate::base::position::LineCol; 2]>,
        replace_success: &mut bool,
    ) -> Vec<crate::base::ids::BlockId> {
        let CfgArena { cfg, arena } = env;
        let reassign = match reassign {
            Some(s) => s,
            None => return vec![block_idx.into()],
        };
        let prev_temp = match &arena.stmt(reassign).kind {
            StmtKind::Assign { right, .. } => *right,
            _ => return vec![block_idx.into()],
        };
        let preds = cfg.block(block_idx).predecessor_blocks.clone();
        let mut new_preds: Vec<crate::base::ids::BlockId> = Vec::new();
        for pred in preds {
            let mut env = CfgArena { cfg, arena };
            new_preds.extend(self.replace_temp_recursively(&mut env, pred.into(), target_value, prev_temp, target_value_position, replace_success));
        }
        if *replace_success {
            cfg.unlink_predecessors_of_basic_block(block_idx);
            cfg.block_mut(block_idx).stmts.retain(|&s| s != reassign);
        } else {
            let right = match &arena.stmt(reassign).kind {
                StmtKind::Assign { right, .. } => *right,
                _ => prev_temp,
            };
            arena.stmt_mut(reassign).kind = StmtKind::Assign { left: target_value, right };
            retarget_assign_left_position(arena, reassign, target_value_position);
        }
        if cfg.block(block_idx).stmts.is_empty() {
            cfg.unlink_successors_of_basic_block(block_idx);
            cfg.removed_blocks.insert(block_idx.into());
            new_preds
        } else if *replace_success {
            cfg.link_predecessors_of_basic_block(block_idx, &new_preds);
            vec![block_idx.into()]
        } else {
            vec![]
        }
    }

    fn replace_temp_recursively(
        &self,
        env: &mut CfgArena<'_>,
        block_idx: u32,
        target_value: crate::base::ir::ValueId,
        temp_result_value: crate::base::ir::ValueId,
        target_value_position: Option<[crate::base::position::LineCol; 2]>,
        replace_success: &mut bool,
    ) -> Vec<crate::base::ids::BlockId> {
        let CfgArena { cfg, arena } = env;
        let stmts = cfg.block(block_idx).stmts.clone();
        let mut temp_reassign_stmt: Option<StmtId> = None;
        for &s in stmts.iter().rev() {
            let (left, right) = match &arena.stmt(s).kind {
                StmtKind::Assign { left, right } => (*left, *right),
                _ => continue,
            };
            if left != temp_result_value {
                continue;
            }
            if matches!(arena.value(right), ValueData::Local(l) if crate::base::ir::local_str(&arena.strings, l).starts_with('%')) {
                temp_reassign_stmt = Some(s);
                continue;
            }
            *replace_success = true;
            arena.stmt_mut(s).kind = StmtKind::Assign { left: target_value, right };
            retarget_assign_left_position(arena, s, target_value_position);
        }
        let mut env = CfgArena { cfg, arena };
        self.resolve_bottom_blocks_for_temp_reassign(&mut env, temp_reassign_stmt, block_idx, target_value, target_value_position, replace_success)
    }

    pub fn rebuild_conditional_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena) {
        if self.in_builder_method {
            let dummy_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR;
            let mut to_remove: Vec<StmtId> = Vec::new();
            for i in 0..cfg.blocks.len() as u32 {
                to_remove.extend(
                    cfg.block(i)
                        .stmts
                        .iter()
                        .copied()
                        .filter(|&s| arena.stmt_dummy_marker(s).is_some_and(|marker| marker.starts_with(dummy_prefix))),
                );
            }
            for s in to_remove {
                cfg.remove(arena, s);
            }
            return;
        }
        let end_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_END_STMT;
        let mut worklist: Vec<u32> = Vec::new();
        for i in 0..cfg.blocks.len() as u32 {
            if cfg.block(i).stmts.iter().any(|&s| arena.stmt_dummy_marker(s).is_some_and(|marker| marker.starts_with(end_prefix))) {
                worklist.push(i);
            }
        }
        for block_idx in worklist {
            if self.find_first_conditional_operator(cfg, arena, block_idx).is_some() {
                self.rebuild_single_conditional_block(cfg, arena, block_idx);
            }
        }
    }

    pub fn rebuild_if_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena) {
        let end_prefix = crate::frontend::arkts::lowering::ir_transformer::DUMMY_IF_OPERATOR_END;
        let mut initial: Vec<u32> = Vec::new();
        for i in 0..cfg.blocks.len() as u32 {
            let Some(&last) = cfg.block(i).stmts.last() else {
                continue;
            };
            if arena.stmt_dummy_marker(last).is_some_and(|marker| marker.starts_with(end_prefix)) {
                initial.push(i);
            }
        }
        for block_idx in initial {
            self.split_logical_recursive(cfg, arena, block_idx);
        }
    }
}
