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

use super::BBId;
use super::CfgBuildEnv;
use super::CfgBuilder;
use super::FinallyBlocks;
use super::FinallyInputs;
use super::SBId;
use super::TryBlocks;
use crate::base::ir::IrArena;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::frontend::arkts::lowering::ir_transformer::IrTransformer;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;

struct TrapRegionBfs<'a> {
    cfg: &'a Cfg,
    end: Option<u32>,
    region: Option<&'a std::collections::HashSet<u32>>,
    source_blocks: &'a std::collections::HashSet<u32>,
    bfs: Vec<u32>,
    tails: Vec<u32>,
    visited: std::collections::HashSet<u32>,
    queue: std::collections::VecDeque<u32>,
}

impl TrapRegionBfs<'_> {
    fn run(mut self, start: u32) -> (Vec<u32>, Vec<u32>) {
        self.queue.push_back(start);
        while let Some(curr) = self.queue.pop_front() {
            if self.visited.contains(&curr) {
                continue;
            }
            self.visited.insert(curr);
            self.bfs.push(curr);
            let successors = self.cfg.block(curr).successor_blocks.clone();
            let exceptional = self.cfg.block(curr).exceptional_successor_blocks().cloned().unwrap_or_default();
            if successors.is_empty() && exceptional.is_empty() {
                self.tails.push(curr);
            }
            for succ in successors {
                self.visit_successor(curr, succ);
            }
            for succ in exceptional {
                self.visit_exceptional(curr, succ);
            }
        }
        (self.bfs, self.tails)
    }

    fn visit_successor(&mut self, curr: u32, succ: crate::base::ids::BlockId) {
        let leaves = match self.end {
            Some(e) if succ == e.into() => true,
            _ => match self.region {
                Some(region) => !region.contains(&succ.get()) && self.source_blocks.contains(&succ.get()),
                None => false,
            },
        };
        if leaves {
            self.add_tail(curr);
        } else {
            self.queue.push_back(succ.into());
        }
    }

    fn visit_exceptional(&mut self, curr: u32, succ: crate::base::ids::BlockId) {
        if Some(succ.get()) != self.end {
            self.queue.push_back(succ.into());
        } else {
            self.add_tail(curr);
        }
    }

    fn add_tail(&mut self, curr: u32) {
        if !self.tails.contains(&curr) {
            self.tails.push(curr);
        }
    }
}

impl CfgBuilder {
    fn copy_blocks(&self, cfg: &mut Cfg, arena: &mut IrArena, source_blocks: &[u32], fall_through_target: Option<u32>) -> Vec<u32> {
        let mut source_to_target: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut target_blocks = Vec::new();
        for &source in source_blocks {
            let target_idx = cfg.blocks.len() as u32;
            let mut target = BasicBlock::new();
            target.id = target_idx as i32;
            let source_stmts = cfg.block(source).stmts.clone();
            for &s in &source_stmts {
                let new_stmt = arena.clone_stmt(s);
                // Mainline `TrapBuilder.copyStmt` copies only the origin position; operand
                // positions are re-established where mainline does (`placeReturnAfterFinally`).
                arena.clear_operand_original_positions(new_stmt);
                target.add_stmt(new_stmt);
            }
            let new_stmts = target.stmts.clone();
            cfg.add_block(arena, target);
            cfg.update_stmt_to_block(arena, target_idx, &new_stmts);
            source_to_target.insert(source, target_idx);
            target_blocks.push(target_idx);
        }
        for &source in source_blocks {
            let target = source_to_target[&source];
            self.link_copied_block(cfg, source, target, &source_to_target, fall_through_target);
        }
        target_blocks
    }

    fn link_copied_block(&self, cfg: &mut Cfg, source: u32, target: u32, source_to_target: &std::collections::HashMap<u32, u32>, fall_through_target: Option<u32>) {
        let preds = cfg.block(source).predecessor_blocks.clone();
        for pred in preds {
            if let Some(&target_pred) = source_to_target.get(&pred.get()) {
                cfg.block_mut(target).add_predecessor_block(target_pred.into());
            }
        }
        let succs = cfg.block(source).successor_blocks.clone();
        for succ in succs {
            if let Some(&target_succ) = source_to_target.get(&succ.get()) {
                cfg.block_mut(target).add_successor_block(target_succ.into());
            } else if Some(succ.get()) != fall_through_target {
                cfg.link_basic_block(target, succ);
            }
        }
        let excs = cfg.block(source).exceptional_successor_blocks().cloned().unwrap_or_default();
        for exc in excs {
            if let Some(&target_exc) = source_to_target.get(&exc.get()) {
                cfg.link_exceptional_basic_block(target, target_exc);
            }
        }
    }

    fn fall_through_copies(&self, cfg: &Cfg, arena: &IrArena, tails: &[u32], copied_blocks: &[u32]) -> Vec<crate::base::ids::BlockId> {
        let mut fall_through = Vec::new();
        for &tail in tails {
            if self.is_return_terminator(cfg, arena, tail) || self.ends_with_throw(cfg, arena, tail) {
                continue;
            }
            let successors = &cfg.block(tail).successor_blocks;
            let stays_in_copy = successors.iter().all(|s| copied_blocks.contains(&s.get()));
            if stays_in_copy {
                fall_through.push(tail.into());
            }
        }
        fall_through
    }

    fn get_copied_tails(&self, source_blocks: &[u32], source_tails: &[u32], copied_blocks: &[u32]) -> Vec<u32> {
        let mut copied_tails = Vec::new();
        for &tail in source_tails {
            if let Some(pos) = source_blocks.iter().position(|&b| b == tail) {
                copied_tails.push(copied_blocks[pos]);
            }
        }
        copied_tails
    }

    fn ends_with_throw(&self, cfg: &Cfg, arena: &IrArena, block: u32) -> bool {
        match cfg.block(block).stmts.last() {
            Some(&s) => matches!(arena.stmt(s).kind, StmtKind::Throw { .. }),
            None => false,
        }
    }

    fn build_traps_if_no_finally(&self, env: &mut CfgBuildEnv<'_>, try_blocks: &TryBlocks<'_>, dummy_cfg: u32, pruned: &mut std::collections::HashSet<u32>) {
        let CfgBuildEnv { cfg, arena, .. } = env;
        let TryBlocks {
            try_tails, catch_bfs, catch_tails, ..
        } = *try_blocks;
        let fall_through_sources = cfg.block(dummy_cfg).predecessor_blocks.clone();
        let mapped_after = cfg.block(dummy_cfg).successor_blocks.first().copied();
        cfg.prune_basic_block(dummy_cfg);
        pruned.insert(dummy_cfg);
        let block_after_finally = mapped_after.or_else(|| self.find_unique_catch_tail_target(cfg, arena, catch_tails).map(Into::into));
        let Some(after) = block_after_finally else {
            self.link_unprotected_tails(cfg, try_tails, catch_bfs[0]);
            return;
        };
        for source in fall_through_sources {
            if pruned.contains(&source.get())
                || !cfg.block(source).successor_blocks.is_empty()
                || self.is_return_terminator(cfg, arena, source.into())
                || self.ends_with_throw(cfg, arena, source.into())
            {
                continue;
            }
            cfg.link_basic_block(source, after);
        }
        for &catch_tail in catch_tails {
            if !self.ends_with_throw(cfg, arena, catch_tail) && cfg.block(catch_tail).successor_blocks.is_empty() {
                cfg.link_basic_block(catch_tail, after);
            }
        }
        for &catch_block in catch_bfs {
            if pruned.contains(&catch_block)
                || !cfg.block(catch_block).successor_blocks.is_empty()
                || self.is_return_terminator(cfg, arena, catch_block)
                || self.ends_with_throw(cfg, arena, catch_block)
            {
                continue;
            }
            cfg.link_basic_block(catch_block, after);
        }
        self.link_unprotected_tails(cfg, try_tails, catch_bfs[0]);
    }

    fn duplicate_finally(&self, cfg: &mut Cfg, arena: &mut IrArena, finally_bfs: &[u32], finally_tails: &[u32], finally_end: Option<u32>) -> (Vec<u32>, Vec<u32>) {
        let copied_blocks = self.copy_blocks(cfg, arena, finally_bfs, finally_end);
        let copied_tails = self.get_copied_tails(finally_bfs, finally_tails, &copied_blocks);
        (copied_blocks, copied_tails)
    }

    fn is_abort_tail(&self, cfg: &Cfg, arena: &IrArena, block: u32, finally_head: u32, try_catch_region: &std::collections::HashSet<u32>) -> bool {
        let successors = &cfg.block(block).successor_blocks;
        if successors.contains(&finally_head.into()) {
            return false;
        }
        if successors.is_empty() {
            return self.is_return_terminator(cfg, arena, block);
        }
        for &succ in successors {
            if try_catch_region.contains(&succ.get()) {
                return false;
            }
        }
        true
    }

    fn link_fall_through(&self, cfg: &mut Cfg, tails: &[crate::base::ids::BlockId], targets: &[crate::base::ids::BlockId]) {
        for &target in targets {
            cfg.link_predecessors_of_basic_block(target, tails);
        }
    }

    fn bfs_trap_region(&self, cfg: &Cfg, start: u32, end: Option<u32>, region: Option<&std::collections::HashSet<u32>>, source_blocks: &std::collections::HashSet<u32>) -> (Vec<u32>, Vec<u32>) {
        TrapRegionBfs {
            cfg,
            end,
            region,
            source_blocks,
            bfs: Vec::new(),
            tails: Vec::new(),
            visited: std::collections::HashSet::new(),
            queue: std::collections::VecDeque::new(),
        }
        .run(start)
    }

    fn return_positions(&self, arena: &IrArena, stmt: StmtId) -> Vec<crate::base::position::FullPosition> {
        if let Some(positions) = arena.get_operand_original_positions(stmt) {
            if !positions.is_empty() {
                return positions;
            }
        }
        match arena.stmt(stmt).common.get_origin_full_position() {
            Some(origin) => vec![origin],
            None => vec![crate::base::position::FullPosition::DEFAULT],
        }
    }

    fn attach_finally_copy(&self, cfg: &mut Cfg, abort_tail: u32, copy_head: u32, pruned: &mut std::collections::HashSet<u32>, retarget: &mut std::collections::HashMap<u32, u32>) {
        if !cfg.block(abort_tail).stmts.is_empty() {
            cfg.link_basic_block(abort_tail, copy_head);
            return;
        }
        cfg.replace_basic_block_in_predecessors(abort_tail, copy_head);
        pruned.insert(abort_tail);
        retarget.insert(abort_tail, copy_head);
    }

    fn collect_region_blocks(&self, start: Option<BBId>, end: Option<BBId>) -> Option<std::collections::HashSet<BBId>> {
        let end = end?;
        let start = match start {
            Some(start) => start,
            None => return Some(std::collections::HashSet::new()),
        };
        let mut tentative: std::collections::HashSet<BBId> = std::collections::HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(start);
        while let Some(curr) = queue.pop_front() {
            if tentative.contains(&curr) || curr == end {
                continue;
            }
            tentative.insert(curr);
            queue.extend(self.blocks[curr as usize].nexts.iter().copied().filter(|&child| child != end));
        }
        let mut region = std::collections::HashSet::new();
        for &block in &tentative {
            let outside = block != start && self.blocks[block as usize].lasts.iter().any(|pred| !tentative.contains(pred));
            if !outside {
                region.insert(block);
            }
        }
        Some(region)
    }

    fn prune_original_finally_if_unreachable(&self, cfg: &mut Cfg, finally_bfs: &[u32], pruned: &mut std::collections::HashSet<u32>) {
        if finally_bfs.is_empty() {
            return;
        }
        let head = finally_bfs[0];
        if !cfg.block(head).predecessor_blocks.is_empty() {
            return;
        }
        let finally_set: std::collections::HashSet<u32> = finally_bfs.iter().copied().collect();
        let mut outgoing: Vec<u32> = Vec::new();
        for &block in finally_bfs {
            outgoing.extend(cfg.block(block).successor_blocks.iter().filter(|succ| !finally_set.contains(&succ.get())).map(|succ| succ.get()));
            cfg.unlink_predecessors_and_successors_of_basic_block(block);
            cfg.removed_blocks.insert(block.into());
            pruned.insert(block);
        }
        for succ in outgoing {
            let exc_pred_empty = cfg.block(succ).exceptional_predecessor_blocks().as_ref().map(|v| v.is_empty()).unwrap_or(true);
            if cfg.block(succ).predecessor_blocks.is_empty() && exc_pred_empty {
                cfg.unlink_predecessors_and_successors_of_basic_block(succ);
                cfg.removed_blocks.insert(succ.into());
                pruned.insert(succ);
            }
        }
    }

    fn try_nesting_depth(&self, ast: &Arena, try_sb: SBId) -> usize {
        let mut depth = 0;
        let mut parent = self.stmts[try_sb as usize].ast_node.and_then(|node| ast.get(node).parent);
        while let Some(node) = parent {
            if ast.get(node).kind == 259 {
                depth += 1;
            }
            parent = ast.get(node).parent;
        }
        depth
    }

    fn link_unprotected_tails(&self, cfg: &mut Cfg, tails: &[u32], handler: u32) {
        for &tail in tails {
            let has_exceptional = cfg.block(tail).exceptional_successor_blocks().as_ref().map(|v| !v.is_empty()).unwrap_or(false);
            if has_exceptional {
                continue;
            }
            cfg.link_exceptional_basic_block(tail, handler);
        }
    }

    fn assign_return_slot(&self, cfg: &mut Cfg, arena: &mut IrArena, it: &mut IrTransformer, block: u32, value: u32, source_return: StmtId) -> u32 {
        let positions = self.return_positions(arena, source_return);
        let mut stmts = Vec::new();
        let (slot, _) = it.vt.generate_assign_stmt_for_value_into(arena, value.into(), &positions, &mut stmts);
        for &s in &stmts {
            cfg.block_mut(block).add_stmt(s);
        }
        cfg.update_stmt_to_block(arena, block, &stmts);
        slot.into()
    }

    fn build_traps_if_finally_exist(
        &self,
        env: &mut CfgBuildEnv<'_>,
        try_blocks: &TryBlocks<'_>,
        finally_inputs: &FinallyInputs<'_>,
        pruned: &mut std::collections::HashSet<u32>,
        pending_finally_prunes: &mut Vec<Vec<u32>>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) -> Vec<u32> {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        let TryBlocks { try_tails, catch_bfs, .. } = *try_blocks;
        let FinallyInputs {
            finally_cfg,
            after_finally_block,
            finally_region,
            source_blocks,
        } = *finally_inputs;
        let (finally_bfs, finally_tails) = self.bfs_trap_region(cfg, finally_cfg, after_finally_block, finally_region, source_blocks);
        if finally_bfs.is_empty() {
            if !catch_bfs.is_empty() {
                self.link_unprotected_tails(cfg, try_tails, catch_bfs[0]);
            }
            return Vec::new();
        }
        let finally_blocks = FinallyBlocks {
            finally_bfs: &finally_bfs,
            finally_tails: &finally_tails,
            finally_end: after_finally_block,
        };
        let mut env = CfgBuildEnv { cfg, arena, reg, it };
        let exceptional_finally = self.copy_finally_blocks(&mut env, &finally_blocks);
        self.connect_exits(&mut env, try_blocks, &finally_blocks, &exceptional_finally, pruned, retarget);
        pending_finally_prunes.push(finally_bfs.clone());
        finally_bfs
    }

    fn splice_finally_after_abort(
        &self,
        env: &mut CfgBuildEnv<'_>,
        try_blocks: &TryBlocks<'_>,
        finally_blocks: &FinallyBlocks<'_>,
        try_catch_region: &std::collections::HashSet<u32>,
        pruned: &mut std::collections::HashSet<u32>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) -> std::collections::HashSet<u32> {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        let TryBlocks { try_tails, catch_tails, .. } = *try_blocks;
        let FinallyBlocks {
            finally_bfs,
            finally_tails,
            finally_end,
        } = *finally_blocks;
        let mut abort_tails = std::collections::HashSet::new();
        let finally_head = finally_bfs[0];
        let finally_blocks = FinallyBlocks {
            finally_bfs,
            finally_tails,
            finally_end,
        };
        for &tail in try_tails.iter().chain(catch_tails.iter()) {
            if !self.is_abort_tail(cfg, arena, tail, finally_head, try_catch_region) {
                continue;
            }
            abort_tails.insert(tail);
            let mut env = CfgBuildEnv { cfg, arena, reg, it };
            self.link_finally_copy_after(&mut env, &finally_blocks, tail, pruned, retarget);
        }
        abort_tails
    }

    fn take_return_stmt(&self, cfg: &mut Cfg, arena: &IrArena, block: u32) -> Option<StmtId> {
        if !self.is_return_terminator(cfg, arena, block) {
            return None;
        }
        let last = *cfg.block(block).stmts.last().unwrap();
        cfg.block_mut(block).remove_tail();
        Some(last)
    }

    fn return_value_slot(&self, cfg: &mut Cfg, arena: &mut IrArena, reg: &mut Registry, it: &mut IrTransformer, block: u32, source_return: StmtId) -> u32 {
        match arena.stmt(source_return).kind.clone() {
            StmtKind::Return { op } => {
                if let ValueData::Local(l) = arena.value(op)
                    && crate::base::ir::local_str(&arena.strings, l).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX)
                {
                    return op.into();
                }
                self.assign_return_slot(cfg, arena, it, block, op.into(), source_return)
            }
            _ => {
                let undef = it.vt.undefined_const(arena, reg);
                self.assign_return_slot(cfg, arena, it, block, undef.into(), source_return)
            }
        }
    }

    fn find_unique_catch_tail_target(&self, cfg: &Cfg, arena: &IrArena, catch_tails: &[u32]) -> Option<u32> {
        let mut targets: Vec<u32> = Vec::new();
        for &tail in catch_tails {
            if self.is_return_terminator(cfg, arena, tail) || self.ends_with_throw(cfg, arena, tail) {
                continue;
            }
            targets.extend(cfg.block(tail).successor_blocks.iter().map(|succ| succ.get()));
        }
        targets.sort_unstable();
        targets.dedup();
        if targets.len() == 1 { Some(targets[0]) } else { None }
    }

    fn resolve_retarget(retarget: &std::collections::HashMap<u32, u32>, mut block: u32) -> u32 {
        let mut steps = 0;
        while let Some(&next) = retarget.get(&block) {
            if next == block || steps > retarget.len() {
                break;
            }
            block = next;
            steps += 1;
        }
        block
    }

    fn source_blocks(&self, cfg: &Cfg, original_blocks: &std::collections::HashSet<u32>, retarget: &std::collections::HashMap<u32, u32>) -> std::collections::HashSet<u32> {
        original_blocks
            .iter()
            .map(|&block| Self::resolve_retarget(retarget, block))
            .filter(|block| !cfg.removed_blocks.contains(&(*block).into()))
            .collect()
    }

    fn is_return_terminator(&self, cfg: &Cfg, arena: &IrArena, block: u32) -> bool {
        match cfg.block(block).stmts.last() {
            Some(&s) => matches!(arena.stmt(s).kind, StmtKind::Return { .. } | StmtKind::ReturnVoid),
            None => false,
        }
    }

    fn place_return_after_finally(&self, cfg: &mut Cfg, arena: &mut IrArena, copied_tails: &[u32], copied_blocks: &[u32], slot: u32, source_return: StmtId) {
        let alive_tails = self.fall_through_copies(cfg, arena, copied_tails, copied_blocks);
        if alive_tails.is_empty() {
            return;
        }
        let return_idx = cfg.blocks.len() as u32;
        let return_block_id = crate::base::ids::BlockId::new(return_idx).expect("cfg block id is valid");
        let mut return_block = BasicBlock::new();
        return_block.id = return_idx as i32;
        let return_stmt = arena.add_stmt(StmtKind::Return { op: slot.into() });
        let origin = arena.stmt(source_return).common.get_origin_full_position();
        match origin {
            Some(origin) => arena.stmt_mut(return_stmt).common.set_origin_full_position(origin),
            None => arena.stmt_mut(return_stmt).common.clear_origin_full_position(),
        }
        if arena.get_operand_positions_packed_word_count(source_return) >= 0 {
            arena.copy_operand_original_positions_from(return_stmt, source_return);
        }
        return_block.add_stmt(return_stmt);
        cfg.add_block(arena, return_block);
        cfg.update_stmt_to_block(arena, return_block_id, &[return_stmt]);
        self.link_fall_through(cfg, &alive_tails, &[return_block_id]);
    }

    fn link_finally_copy_after(
        &self,
        env: &mut CfgBuildEnv<'_>,
        finally_blocks: &FinallyBlocks<'_>,
        abort_tail: u32,
        pruned: &mut std::collections::HashSet<u32>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        let FinallyBlocks {
            finally_bfs,
            finally_tails,
            finally_end,
        } = *finally_blocks;
        let original_successors = cfg.block(abort_tail).successor_blocks.clone();
        cfg.unlink_successors_of_basic_block(abort_tail);
        let (copied_blocks, copied_tails) = self.duplicate_finally(cfg, arena, finally_bfs, finally_tails, finally_end);
        let source_return = self.take_return_stmt(cfg, arena, abort_tail);
        let slot = source_return.map(|ret| self.return_value_slot(cfg, arena, reg, it, abort_tail, ret));
        self.attach_finally_copy(cfg, abort_tail, copied_blocks[0], pruned, retarget);
        if let (Some(ret), Some(slot)) = (source_return, slot) {
            self.place_return_after_finally(cfg, arena, &copied_tails, &copied_blocks, slot, ret);
            return;
        }
        let fall_through = self.fall_through_copies(cfg, arena, &copied_tails, &copied_blocks);
        self.link_fall_through(cfg, &fall_through, &original_successors);
    }

    pub(super) fn rebuild_try_blocks(&self, env: &mut CfgBuildEnv<'_>, try_cfg_blocks: &[(u32, SBId)], stable_to_cfg: &std::collections::HashMap<BBId, u32>, ast: &Arena) {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        let mut pruned: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut retarget: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut pending_finally_prunes: Vec<Vec<u32>> = Vec::new();
        let original_blocks: std::collections::HashSet<u32> = (0..cfg.blocks.len() as u32).collect();
        let mut try_order: Vec<(usize, usize, SBId)> = try_cfg_blocks
            .iter()
            .enumerate()
            .map(|(index, &(_, try_sb))| (self.try_nesting_depth(ast, try_sb), index, try_sb))
            .collect();
        try_order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for &(_, _, try_sb) in &try_order {
            let try_head = match self.stmts[try_sb as usize]
                .try_first
                .and_then(|tf| self.stmts[tf as usize].block)
                .and_then(|b| stable_to_cfg.get(&b).copied())
            {
                Some(t) => Self::resolve_retarget(&retarget, t),
                None => continue,
            };
            self.prune_spliced_try_block(cfg, try_sb, try_head, stable_to_cfg, &mut retarget);
            let catch_stable = self.stmts[try_sb as usize].catch_statement.and_then(|cs| self.stmts[cs as usize].block);
            let catch_head = catch_stable.and_then(|b| stable_to_cfg.get(&b).copied()).map(|b| Self::resolve_retarget(&retarget, b));
            let finally_sb = self.stmts[try_sb as usize].finally_statement;
            let finally_stable = finally_sb.and_then(|fs| self.stmts[fs as usize].block);
            let finally_block = finally_stable.and_then(|b| stable_to_cfg.get(&b).copied()).map(|b| Self::resolve_retarget(&retarget, b));
            let after_stable = self.stmts[try_sb as usize].after_final.and_then(|a| self.stmts[a as usize].block);
            let after_finally_block = after_stable.and_then(|b| stable_to_cfg.get(&b).copied()).map(|b| Self::resolve_retarget(&retarget, b));
            let source_blocks = self.source_blocks(cfg, &original_blocks, &retarget);
            let try_region = self.map_region(
                cfg,
                self.collect_region_blocks(self.stmts[try_sb as usize].try_first.and_then(|tf| self.stmts[tf as usize].block), finally_stable)
                    .as_ref(),
                stable_to_cfg,
                &retarget,
            );
            let catch_region = self.map_region(cfg, self.collect_region_blocks(catch_stable, finally_stable).as_ref(), stable_to_cfg, &retarget);
            let finally_region = self.map_region(cfg, self.collect_region_blocks(finally_stable, after_stable).as_ref(), stable_to_cfg, &retarget);
            let (try_bfs, try_tails) = self.bfs_trap_region(cfg, try_head, finally_block, try_region.as_ref(), &source_blocks);
            let (catch_bfs, catch_tails) = match catch_head {
                Some(ch) => self.bfs_trap_region(cfg, ch, finally_block, catch_region.as_ref(), &source_blocks),
                None => (Vec::new(), Vec::new()),
            };
            if !try_bfs.is_empty() && !catch_bfs.is_empty() {
                cfg.add_trap(crate::base::trap::Trap::new(try_bfs.clone(), catch_bfs.clone()));
            }
            let try_blocks = TryBlocks {
                try_bfs: &try_bfs,
                try_tails: &try_tails,
                catch_bfs: &catch_bfs,
                catch_tails: &catch_tails,
            };
            let is_dummy_finally = finally_sb.map(|fs| self.stmts[fs as usize].code == "dummyFinally").unwrap_or(false);
            if is_dummy_finally && catch_bfs.is_empty() {
                continue;
            }
            if is_dummy_finally {
                let mut env = CfgBuildEnv { cfg, arena, reg, it };
                self.link_dummy_finally_traps(&mut env, &try_blocks, finally_block, &mut pruned);
                continue;
            }
            let Some(finally_cfg) = finally_block else {
                continue;
            };
            let finally_inputs = FinallyInputs {
                finally_cfg,
                after_finally_block,
                finally_region: finally_region.as_ref(),
                source_blocks: &source_blocks,
            };
            let mut env = CfgBuildEnv { cfg, arena, reg, it };
            let finally_bfs = self.build_traps_if_finally_exist(&mut env, &try_blocks, &finally_inputs, &mut pruned, &mut pending_finally_prunes, &mut retarget);
            if finally_bfs.is_empty() {
                continue;
            }
            cfg.try_regions.push(crate::graph::cfg::TryRegion {
                try_blocks: try_bfs.iter().copied().map(|block| crate::base::ids::BlockId::new(block).expect("cfg block id is valid")).collect(),
                catch_blocks: catch_bfs.iter().copied().map(|block| crate::base::ids::BlockId::new(block).expect("cfg block id is valid")).collect(),
                finally_blocks: finally_bfs.into_iter().map(|block| crate::base::ids::BlockId::new(block).expect("cfg block id is valid")).collect(),
                exit: after_finally_block.map(|block| crate::base::ids::BlockId::new(block).expect("cfg block id is valid")),
            });
        }
        for finally_bfs in pending_finally_prunes {
            self.prune_original_finally_if_unreachable(cfg, &finally_bfs, &mut pruned);
        }
    }

    fn connect_exits(
        &self,
        env: &mut CfgBuildEnv<'_>,
        try_blocks: &TryBlocks<'_>,
        finally_blocks: &FinallyBlocks<'_>,
        exceptional_finally: &[u32],
        pruned: &mut std::collections::HashSet<u32>,
        retarget: &mut std::collections::HashMap<u32, u32>,
    ) {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        let TryBlocks {
            try_bfs,
            try_tails,
            catch_bfs,
            catch_tails,
        } = *try_blocks;
        let FinallyBlocks {
            finally_bfs,
            finally_tails,
            finally_end,
        } = *finally_blocks;
        for &block in try_bfs {
            if pruned.contains(&block) || !self.ends_with_throw(cfg, arena, block) || cfg.block(block).successor_blocks.is_empty() {
                continue;
            }
            cfg.unlink_successors_of_basic_block(block);
        }
        let try_catch_region: std::collections::HashSet<u32> = try_bfs.iter().chain(catch_bfs.iter()).copied().collect();
        let finally_blocks = FinallyBlocks {
            finally_bfs,
            finally_tails,
            finally_end,
        };
        let abort_tails = {
            let mut env = CfgBuildEnv { cfg, arena, reg, it };
            self.splice_finally_after_abort(&mut env, try_blocks, &finally_blocks, &try_catch_region, pruned, retarget)
        };
        let shared_finally = finally_bfs[0];
        let exceptional_handler = exceptional_finally[0];
        if !catch_bfs.is_empty() {
            let fall_through_catch_tails: Vec<_> = catch_tails
                .iter()
                .copied()
                .filter(|&t| !pruned.contains(&t) && !abort_tails.contains(&t) && !self.ends_with_throw(cfg, arena, t) && cfg.block(t).successor_blocks.is_empty())
                .map(Into::into)
                .collect();
            cfg.link_predecessors_of_basic_block(shared_finally, &fall_through_catch_tails);
        }
        let try_handler = if !catch_bfs.is_empty() { catch_bfs[0] } else { exceptional_handler };
        let live_try_tails: Vec<u32> = try_tails.iter().copied().filter(|t| !pruned.contains(t)).collect();
        self.link_unprotected_tails(cfg, &live_try_tails, try_handler);
        if !catch_bfs.is_empty() {
            let live_catch_tails: Vec<u32> = catch_tails.iter().copied().filter(|t| !pruned.contains(t)).collect();
            self.link_unprotected_tails(cfg, &live_catch_tails, exceptional_handler);
        }
    }

    fn copy_finally_blocks(&self, env: &mut CfgBuildEnv<'_>, finally_blocks: &FinallyBlocks<'_>) -> Vec<u32> {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        let FinallyBlocks {
            finally_bfs,
            finally_tails,
            finally_end,
        } = *finally_blocks;
        let copied_blocks = self.copy_blocks(cfg, arena, finally_bfs, finally_end);
        let copied_tails = self.get_copied_tails(finally_bfs, finally_tails, &copied_blocks);
        let caught_ref = arena.add_value(ValueData::CaughtExceptionRef { type_id: reg.unknown_type_id() });
        let mut exception_stmts = Vec::new();
        let (exception_value, _) = it
            .vt
            .generate_assign_stmt_for_value_into(arena, caught_ref, &[crate::base::position::FullPosition::DEFAULT], &mut exception_stmts);
        cfg.block_mut(copied_blocks[0]).add_head(&exception_stmts);
        cfg.update_stmt_to_block(arena, copied_blocks[0], &exception_stmts);
        cfg.unlink_predecessors_of_basic_block(copied_blocks[0]);
        let fall_through_tails = self.fall_through_copies(cfg, arena, &copied_tails, &copied_blocks);
        let mut result = copied_blocks.clone();
        if fall_through_tails.len() == 1 && cfg.block(fall_through_tails[0]).successor_blocks.is_empty() {
            let throw_stmt = arena.add_stmt(StmtKind::Throw { op: exception_value });
            cfg.block_mut(fall_through_tails[0]).add_stmt(throw_stmt);
            cfg.update_stmt_to_block(arena, fall_through_tails[0], &[throw_stmt]);
        } else if !fall_through_tails.is_empty() {
            let join_idx = cfg.blocks.len() as u32;
            let mut join = BasicBlock::new();
            join.id = join_idx as i32;
            let throw_stmt = arena.add_stmt(StmtKind::Throw { op: exception_value });
            join.add_stmt(throw_stmt);
            cfg.add_block(arena, join);
            cfg.update_stmt_to_block(arena, join_idx, &[throw_stmt]);
            cfg.link_predecessors_of_basic_block(join_idx, &fall_through_tails);
            result.push(join_idx);
        }
        result
    }

    fn map_region(
        &self,
        cfg: &Cfg,
        region: Option<&std::collections::HashSet<BBId>>,
        stable_to_cfg: &std::collections::HashMap<BBId, u32>,
        retarget: &std::collections::HashMap<u32, u32>,
    ) -> Option<std::collections::HashSet<u32>> {
        let region = region?;
        let mut mapped = std::collections::HashSet::new();
        for &block in region {
            let Some(&cfg_block) = stable_to_cfg.get(&block) else {
                continue;
            };
            let cfg_block = Self::resolve_retarget(retarget, cfg_block);
            if !cfg.removed_blocks.contains(&cfg_block.into()) {
                mapped.insert(cfg_block);
            }
        }
        Some(mapped)
    }

    fn prune_spliced_try_block(&self, cfg: &mut Cfg, try_sb: SBId, try_head: u32, stable_to_cfg: &std::collections::HashMap<BBId, u32>, retarget: &mut std::collections::HashMap<u32, u32>) {
        let Some(try_block_cfg) = self.stmts[try_sb as usize].block.and_then(|b| stable_to_cfg.get(&b).copied()) else {
            return;
        };
        let spliced_count = cfg
            .for_of_spliced
            .get(&crate::base::ids::BlockId::new(try_block_cfg).expect("cfg block id is valid"))
            .copied()
            .unwrap_or(0);
        let is_spliced_head = try_block_cfg != cfg.entry_block.get()
            && !cfg.removed_blocks.contains(&try_block_cfg.into())
            && cfg.block(try_block_cfg).stmts.len() == spliced_count
            && cfg.block(try_block_cfg).successor_blocks.len() == 1
            && cfg.block(try_block_cfg).successor_blocks[0] == try_head.into();
        if is_spliced_head {
            cfg.prune_basic_block(try_block_cfg);
            retarget.insert(try_block_cfg, try_head);
        }
    }

    fn link_dummy_finally_traps(&self, env: &mut CfgBuildEnv<'_>, try_blocks: &TryBlocks<'_>, finally_block: Option<u32>, pruned: &mut std::collections::HashSet<u32>) {
        let Some(dummy_cfg) = finally_block else {
            return;
        };
        self.build_traps_if_no_finally(env, try_blocks, dummy_cfg, pruned);
    }
}
