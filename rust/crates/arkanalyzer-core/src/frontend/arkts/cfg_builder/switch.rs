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
use super::SBId;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;

impl CfgBuilder {
    fn link_if_block_and_case_block(&self, cfg: &mut Cfg, block_contain_switch: u32, case_if_blocks: &[u32], switch_sb: SBId, stable_to_cfg: &std::collections::HashMap<BBId, u32>) {
        let mut successors = cfg.block(block_contain_switch).successor_blocks.clone();
        let mut expected: Vec<u32> = Vec::new();
        let default_block = self.stmts[switch_sb as usize]
            .switch_default
            .and_then(|d| self.stmts[d as usize].block)
            .and_then(|b| stable_to_cfg.get(&b).copied());
        let after_switch_block = self.stmts[switch_sb as usize]
            .after_switch
            .and_then(|a| self.stmts[a as usize].block)
            .and_then(|b| stable_to_cfg.get(&b).copied());
        let Some(expected_block) = default_block.or(after_switch_block) else {
            return;
        };
        if let Some(pos) = successors.iter().position(|&s| s == expected_block.into()) {
            successors.remove(pos);
        }
        expected.push(expected_block);
        let cases = self.stmts[switch_sb as usize].switch_cases.clone();
        let case_cnt = cases.len();
        for i in (0..case_cnt).rev() {
            let case_entry = cases[i];
            if self.stmts[case_entry as usize].block.is_some() {
                expected.extend(successors.pop().map(u32::from));
                continue;
            }
            if let Some(&last) = expected.last() {
                expected.push(last);
            }
        }
        expected.reverse();
        let succs = cfg.block(block_contain_switch).successor_blocks.clone();
        for s in succs {
            cfg.block_mut(block_contain_switch).remove_successor_block(s);
            cfg.block_mut(s).remove_predecessor_block(block_contain_switch.into());
        }
        for j in 0..case_cnt {
            if j >= expected.len() {
                continue;
            }
            let true_branch = expected[j];
            let false_branch = if j == case_cnt - 1 {
                match expected.get(j + 1) {
                    Some(&next) => next,
                    None => continue,
                }
            } else {
                case_if_blocks[j + 1]
            };
            let case_if_block = case_if_blocks[j];
            Self::link_blocks(cfg, case_if_block, true_branch);
            Self::link_blocks(cfg, case_if_block, false_branch);
        }
    }

    pub(super) fn rebuild_switch_blocks(
        &self,
        env: &mut CfgBuildEnv<'_>,
        switch_cfg_blocks: &[(u32, SBId)],
        stable_to_cfg: &std::collections::HashMap<BBId, u32>,
        switch_values: &std::collections::HashMap<SBId, Vec<crate::frontend::arkts::lowering::value_transformer::ValueAndStmts>>,
    ) {
        for &(cfg_idx, switch_sb) in switch_cfg_blocks {
            let value_and_stmts = match switch_values.get(&switch_sb) {
                Some(v) => v,
                None => continue,
            };
            if value_and_stmts.is_empty() {
                continue;
            }
            let switch_stmts = value_and_stmts[0].stmts.clone();
            for &stmt in &switch_stmts {
                env.cfg.block_mut(cfg_idx).add_stmt(stmt);
            }
            env.cfg.update_stmt_to_block(env.arena, cfg_idx, &switch_stmts);
            let switch_value = value_and_stmts[0].value;
            let cases = self.stmts[switch_sb as usize].switch_cases.clone();
            let non_empty = cases.iter().filter(|&&c| self.stmts[c as usize].block.is_some()).count();
            if non_empty == 0 {
                continue;
            }
            let case_if_blocks = self.build_case_if_blocks(env, cfg_idx, switch_sb, &cases, value_and_stmts);
            let CfgBuildEnv { cfg, .. } = env;
            self.link_if_block_and_case_block(cfg, cfg_idx, &case_if_blocks, switch_sb, stable_to_cfg);
            let labels = self.stmts[switch_sb as usize].switch_case_labels.clone();
            let case_blocks: Vec<(String, u32)> = cases
                .iter()
                .enumerate()
                .filter_map(|(index, &case_sb)| {
                    let block = self.stmts[case_sb as usize].block.and_then(|b| stable_to_cfg.get(&b).copied())?;
                    let label = labels.get(index).cloned().unwrap_or_default();
                    Some((label.trim_end_matches(':').to_string(), block))
                })
                .collect();
            if !case_blocks.is_empty() {
                let default_block = self.stmts[switch_sb as usize]
                    .switch_default
                    .and_then(|d| self.stmts[d as usize].block)
                    .and_then(|b| stable_to_cfg.get(&b).copied());
                let exit = self.stmts[switch_sb as usize]
                    .after_switch
                    .and_then(|a| self.stmts[a as usize].block)
                    .and_then(|b| stable_to_cfg.get(&b).copied());
                cfg.switches.push(crate::graph::cfg::SwitchRegion {
                    head: crate::base::ids::BlockId::new(cfg_idx).expect("cfg block id is valid"),
                    expression: crate::base::ids::ValueId::new(switch_value.into()).expect("switch value id is valid"),
                    cases: case_blocks
                        .into_iter()
                        .map(|(label, block)| (label, crate::base::ids::BlockId::new(block).expect("cfg block id is valid")))
                        .collect(),
                    default: default_block.map(|block| crate::base::ids::BlockId::new(block).expect("cfg block id is valid")),
                    exit: exit.map(|block| crate::base::ids::BlockId::new(block).expect("cfg block id is valid")),
                });
            }
        }
    }

    fn build_case_if_blocks(
        &self,
        env: &mut CfgBuildEnv<'_>,
        cfg_idx: u32,
        switch_sb: SBId,
        cases: &[SBId],
        value_and_stmts: &[crate::frontend::arkts::lowering::value_transformer::ValueAndStmts],
    ) -> Vec<u32> {
        let mut case_if_blocks: Vec<u32> = Vec::new();
        for j in 0..cases.len() {
            let case_if_block = if j == 0 {
                cfg_idx
            } else {
                let idx = env.cfg.blocks.len() as u32;
                let mut b = BasicBlock::new();
                b.id = idx as i32;
                env.cfg.add_block(env.arena, b);
                idx
            };
            case_if_blocks.push(case_if_block);
            self.fill_case_if_block(env, case_if_block, j, switch_sb, value_and_stmts);
        }
        case_if_blocks
    }

    fn fill_case_if_block(&self, env: &mut CfgBuildEnv<'_>, case_if_block: u32, j: usize, switch_sb: SBId, value_and_stmts: &[crate::frontend::arkts::lowering::value_transformer::ValueAndStmts]) {
        let CfgBuildEnv { cfg, arena, reg, it } = env;
        if j + 1 >= value_and_stmts.len() {
            return;
        }
        let case_stmts = value_and_stmts[j + 1].stmts.clone();
        for &stmt in &case_stmts {
            cfg.block_mut(case_if_block).add_stmt(stmt);
        }
        cfg.update_stmt_to_block(arena, case_if_block, &case_stmts);
        let switch_value = value_and_stmts[0].value;
        let case_value = value_and_stmts[j + 1].value;
        let if_stmts = it.generate_if_stmt_for_values(arena, reg, switch_value, case_value, &value_and_stmts[0].positions, &value_and_stmts[j + 1].positions);
        let case_position = self.stmts[switch_sb as usize]
            .switch_case_positions
            .get(j)
            .copied()
            .or_else(|| value_and_stmts[0].stmts.last().and_then(|stmt| arena.stmt(*stmt).common.get_origin_full_position()));
        for &stmt in &if_stmts {
            if arena.stmt(stmt).common.get_origin_full_position().is_none()
                && let Some(position) = case_position
            {
                arena.stmt_mut(stmt).common.set_origin_full_position(position);
            }
            cfg.block_mut(case_if_block).add_stmt(stmt);
        }
        cfg.update_stmt_to_block(arena, case_if_block, &if_stmts);
    }
}
