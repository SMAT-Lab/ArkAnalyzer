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

use super::super::INDENT;
use super::super::values::block_ids;
use super::super::values::render_value_source_at;
use super::BodyEmitter;

impl<'a> BodyEmitter<'a> {
    fn region_head(&self, blocks: &[u32]) -> Option<u32> {
        let inside: std::collections::HashSet<u32> = blocks.iter().copied().collect();
        blocks
            .iter()
            .copied()
            .find(|block| self.cfg.blocks[*block as usize].predecessor_blocks.iter().all(|predecessor| !inside.contains(&predecessor.get())))
            .or_else(|| blocks.iter().copied().min())
    }

    fn region_exit(&self, blocks: &[u32]) -> Option<u32> {
        let inside: std::collections::HashSet<u32> = blocks.iter().copied().collect();
        let exits: std::collections::HashSet<u32> = blocks
            .iter()
            .flat_map(|&block| self.cfg.blocks[block as usize].successor_blocks.iter())
            .map(|successor| successor.get())
            .filter(|successor| !inside.contains(successor))
            .collect();
        if exits.len() == 1 {
            return exits.into_iter().next();
        }
        let empty = std::collections::HashSet::new();
        exits.iter().copied().find(|candidate| exits.iter().all(|other| self.reaches(*other, *candidate, &empty)))
    }

    fn catch_variable(&self, blocks: &[u32]) -> Option<String> {
        let mut stmts = blocks.iter().flat_map(|&block| self.cfg.blocks[block as usize].stmts.iter());
        stmts.find_map(|&stmt| self.catch_variable_of_stmt(stmt))
    }

    fn catch_variable_of_stmt(&self, stmt: crate::base::ir::StmtId) -> Option<String> {
        let crate::base::ir::StmtKind::Assign { left, right } = self.scene.ir_arena.stmt(stmt).kind else {
            return None;
        };
        if !matches!(self.scene.ir_arena.value(right), crate::base::ir::ValueData::CaughtExceptionRef { .. }) {
            return None;
        }
        let crate::base::ir::ValueData::Local(local) = self.scene.ir_arena.value(left) else {
            return None;
        };
        Some(crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string())
    }

    pub(super) fn emit_finally_at(&mut self, block: u32, depth: usize) -> Option<Option<u32>> {
        let index = self
            .cfg
            .try_regions
            .iter()
            .enumerate()
            .filter(|(index, region)| !self.handled_try_regions.contains(index) && !region.finally_blocks.is_empty())
            .find(|(_, region)| self.region_head(&block_ids(&region.try_blocks)) == Some(block))
            .map(|(index, _)| index)?;
        let region = self.cfg.try_regions[index].clone();
        let try_blocks = block_ids(&region.try_blocks);
        let catch_blocks = block_ids(&region.catch_blocks);
        let finally_blocks = block_ids(&region.finally_blocks);
        let exit = region.exit.map(|exit| exit.get());
        let catch_head = if catch_blocks.is_empty() { None } else { self.region_head(&catch_blocks) };
        let finally_head = self.region_head(&finally_blocks);
        if let Some(trap_index) = self.cfg.traps.iter().position(|trap| trap.get_try_blocks() == try_blocks.as_slice()) {
            self.handled_traps.insert(trap_index);
        }
        self.handled_try_regions.insert(index);
        let mut exit_stop = std::collections::HashSet::new();
        if let Some(exit) = exit {
            exit_stop.insert(exit);
        }
        let mut try_stop = exit_stop.clone();
        if let Some(catch) = catch_head {
            try_stop.insert(catch);
        }
        if let Some(finally) = finally_head {
            try_stop.insert(finally);
        }
        self.push(depth, "try {".to_string());
        self.emit_region(block, &try_stop, depth + 1);
        if let Some(catch) = catch_head {
            match self.catch_variable(&catch_blocks) {
                Some(variable) => self.push(depth, format!("}} catch ({variable}) {{")),
                None => self.push(depth, "} catch {".to_string()),
            }
            let mut catch_stop = exit_stop.clone();
            if let Some(finally) = finally_head {
                catch_stop.insert(finally);
            }
            self.emit_region(catch, &catch_stop, depth + 1);
        }
        self.push(depth, "} finally {".to_string());
        if let Some(finally) = finally_head {
            self.emit_region(finally, &exit_stop, depth + 1);
        }
        self.push(depth, "}".to_string());
        Some(exit)
    }

    pub(super) fn emit_switch_at(&mut self, block: u32, depth: usize) -> Option<Option<u32>> {
        let index = self.cfg.switches.iter().position(|region| region.head.get() == block)?;
        let region = self.cfg.switches[index].clone();
        let expression = render_value_source_at(self.scene, region.expression.get(), &self.temps, self.base_depth + depth);
        let exit = region.exit.map(|exit| exit.get());
        let default = region.default.map(|default| default.get());
        let cases: Vec<(String, u32)> = region.cases.iter().map(|(label, case)| (label.clone(), case.get())).collect();
        self.push(depth, format!("switch ({expression}) {{"));
        let mut stop: std::collections::HashSet<u32> = cases.iter().map(|(_, case)| *case).collect();
        if let Some(default) = default {
            stop.insert(default);
        }
        if let Some(exit) = exit {
            stop.insert(exit);
        }
        for (label, case_block) in &cases {
            if self.visited.contains(case_block) {
                continue;
            }
            self.push(depth + 1, format!("{label}:"));
            let mut case_stop = stop.clone();
            case_stop.remove(case_block);
            self.emit_region(*case_block, &case_stop, depth + 2);
            self.emit_break_for(depth + 2, exit);
        }
        if let Some(default) = default {
            if !self.visited.contains(&default) {
                self.push(depth + 1, "default:".to_string());
                let mut default_stop = stop.clone();
                default_stop.remove(&default);
                self.emit_region(default, &default_stop, depth + 2);
            }
        }
        self.push(depth, "}".to_string());
        Some(exit)
    }

    fn emit_break_for(&mut self, depth: usize, exit: Option<u32>) {
        let (Some(exit), Some(block)) = (exit, self.last_block) else {
            return;
        };
        let successors = &self.cfg.blocks[block as usize].successor_blocks;
        if successors.len() != 1 || successors[0].get() != exit {
            return;
        }
        let last_stmt = self.cfg.blocks[block as usize].stmts.last().copied();
        if let Some(stmt) = last_stmt {
            if matches!(
                self.scene.ir_arena.stmt(stmt).kind,
                crate::base::ir::StmtKind::Return { .. } | crate::base::ir::StmtKind::ReturnVoid | crate::base::ir::StmtKind::Throw { .. }
            ) {
                return;
            }
        }
        self.push(depth, "break;".to_string());
    }

    pub(super) fn emit_trap_at(&mut self, block: u32, depth: usize) -> Option<Option<u32>> {
        let index = self
            .cfg
            .traps
            .iter()
            .enumerate()
            .filter(|(index, trap)| !self.handled_traps.contains(index) && trap.get_try_blocks().contains(&block))
            .max_by_key(|(_, trap)| trap.get_try_blocks().len())
            .map(|(index, _)| index)?;
        if self.handled_traps.contains(&index) {
            return None;
        }
        let try_blocks = self.cfg.traps[index].get_try_blocks().to_vec();
        if self.region_head(&try_blocks) != Some(block) {
            return None;
        }
        let catch_blocks = self.cfg.traps[index].get_catch_blocks().to_vec();
        let catch_head = self.region_head(&catch_blocks)?;
        let mut region: Vec<u32> = try_blocks.clone();
        region.extend(catch_blocks.iter().copied());
        let exit = self.region_exit(&region);
        let mut try_stop = std::collections::HashSet::new();
        if let Some(exit) = exit {
            try_stop.insert(exit);
        }
        try_stop.insert(catch_head);
        let mut catch_stop = std::collections::HashSet::new();
        if let Some(exit) = exit {
            catch_stop.insert(exit);
        }
        self.handled_traps.insert(index);
        self.push(depth, "try {".to_string());
        self.emit_region(block, &try_stop, depth + 1);
        match self.catch_variable(&catch_blocks) {
            Some(variable) => self.push(depth, format!("}} catch ({variable}) {{")),
            None => self.push(depth, "} catch {".to_string()),
        }
        self.emit_region(catch_head, &catch_stop, depth + 1);
        self.push(depth, "}".to_string());
        Some(exit)
    }

    pub(super) fn push_else(&mut self, depth: usize) {
        let indent = INDENT.repeat(self.base_depth + depth);
        if let Some(last) = self.lines.last_mut() {
            if last.1 == format!("{indent}}}") {
                last.1 = format!("{indent}}} else {{");
                return;
            }
        }
        self.push(depth, "else {".to_string());
    }

    pub(super) fn block_has_return_or_throw(&self, block: u32) -> bool {
        self.cfg.blocks[block as usize]
            .stmts
            .iter()
            .any(|&stmt| matches!(self.scene.ir_arena.stmt(stmt).kind, crate::base::ir::StmtKind::Return { .. }))
    }
}
