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

use super::super::control_flow::LoopContext;
use super::super::control_flow::LoopInfo;
use super::super::control_flow::LoopKind;
use super::super::control_flow::cfg_successors;
use super::super::values::field_name_source;
use super::super::values::invoke_method_name;
use super::super::values::render_value_source_at;
use super::BodyEmitter;

impl<'a> BodyEmitter<'a> {
    fn loop_condition(&mut self, block: u32, condition_expr: u32, depth: usize) -> String {
        use crate::base::ir::ValueData;
        let stmts = self.cfg.blocks[block as usize].stmts.clone();
        let mut local_temps = self.temps.clone();
        for &stmt_id in &stmts {
            self.record_condition_temp(stmt_id, &mut local_temps, depth);
        }
        let ValueData::ConditionExpr { binop } = self.scene.ir_arena.value(condition_expr.into()) else {
            return render_value_source_at(self.scene, condition_expr, &local_temps, self.base_depth + depth);
        };
        let op1 = self.loop_condition_operand(binop.op1, &stmts, &local_temps, depth);
        let op2 = self.loop_condition_operand(binop.op2, &stmts, &local_temps, depth);
        let result = format!("{op1} {} {op2}", binop.operator);
        self.temps = local_temps;
        result
    }

    fn record_condition_temp(&self, stmt_id: crate::base::ir::StmtId, local_temps: &mut std::collections::HashMap<u32, String>, depth: usize) {
        use crate::base::ir::{StmtKind, ValueData};
        let StmtKind::Assign { left, right } = &self.scene.ir_arena.stmt(stmt_id).kind else {
            return;
        };
        let ValueData::Local(local) = self.scene.ir_arena.value(*left) else {
            return;
        };
        let name = crate::base::ir::local_str(&self.scene.ir_arena.strings, local);
        if !name.starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
            return;
        }
        let text = render_value_source_at(self.scene, (*right).into(), local_temps, self.base_depth + depth);
        local_temps.insert((*left).into(), text);
    }

    fn loop_condition_operand(&self, value: crate::base::ir::ValueId, stmts: &[crate::base::ir::StmtId], local_temps: &std::collections::HashMap<u32, String>, depth: usize) -> String {
        use crate::base::ir::{StmtKind, ValueData};
        let ValueData::Local(local) = self.scene.ir_arena.value(value) else {
            return render_value_source_at(self.scene, value.into(), local_temps, self.base_depth + depth);
        };
        let name = crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string();
        let value_id: u32 = value.into();
        let last_if_op1: Option<String> = stmts.last().and_then(|&stmt_id| {
            let StmtKind::If { condition_expr } = &self.scene.ir_arena.stmt(stmt_id).kind else {
                return None;
            };
            match self.scene.ir_arena.value(*condition_expr) {
                ValueData::ConditionExpr { binop } => match self.scene.ir_arena.value(binop.op1) {
                    ValueData::Local(local) => Some(crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string()),
                    _ => None,
                },
                _ => None,
            }
        });
        for (index, &stmt_id) in stmts.iter().enumerate() {
            if !matches!(self.scene.ir_arena.stmt(stmt_id).kind, StmtKind::Assign { .. }) {
                continue;
            }
            if let Some(result) = self.increment_result(stmt_id, value_id, &name) {
                return result;
            }
            if let Some(result) = self.postfix_result(stmts, index, stmt_id, &name, last_if_op1.as_deref()) {
                return result;
            }
        }
        render_value_source_at(self.scene, value.into(), local_temps, self.base_depth + depth)
    }

    fn increment_operator(&self, stmt_id: crate::base::ir::StmtId) -> Option<(bool, String)> {
        use crate::base::ir::{StmtKind, ValueData};
        let StmtKind::Assign { left, right } = &self.scene.ir_arena.stmt(stmt_id).kind else {
            return None;
        };
        let ValueData::Local(left_local) = self.scene.ir_arena.value(*left) else {
            return None;
        };
        let left_name = crate::base::ir::local_str(&self.scene.ir_arena.strings, left_local).to_string();
        let ValueData::NormalBinopExpr { binop } = self.scene.ir_arena.value(*right) else {
            return None;
        };
        let ValueData::Local(op1_local) = self.scene.ir_arena.value(binop.op1) else {
            return None;
        };
        if crate::base::ir::local_str(&self.scene.ir_arena.strings, op1_local) != left_name {
            return None;
        }
        let ValueData::Constant(constant) = self.scene.ir_arena.value(binop.op2) else {
            return None;
        };
        if constant.get_value(&self.scene.ir_arena.strings) != "1" {
            return None;
        }
        match binop.operator.as_str() {
            "+" => Some((true, left_name)),
            "-" => Some((false, left_name)),
            _ => None,
        }
    }

    fn increment_result(&self, stmt_id: crate::base::ir::StmtId, value_id: u32, name: &str) -> Option<String> {
        use crate::base::ir::{StmtKind, ValueData};
        let (is_add, _) = self.increment_operator(stmt_id)?;
        let StmtKind::Assign { left, .. } = &self.scene.ir_arena.stmt(stmt_id).kind else {
            return None;
        };
        let matches_local = matches!(self.scene.ir_arena.value(*left), ValueData::Local(l) if crate::base::ir::local_str(&self.scene.ir_arena.strings, l) == name);
        if left.get() == value_id || matches_local {
            return Some(format!("{}{name}", if is_add { "++" } else { "--" }));
        }
        None
    }

    fn local_name(&self, id: crate::base::ir::ValueId) -> Option<String> {
        use crate::base::ir::ValueData;
        match self.scene.ir_arena.value(id) {
            ValueData::Local(local) => Some(crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string()),
            _ => None,
        }
    }

    fn postfix_result(&self, stmts: &[crate::base::ir::StmtId], index: usize, stmt_id: crate::base::ir::StmtId, name: &str, last_if_op1: Option<&str>) -> Option<String> {
        use crate::base::ir::StmtKind;
        if index == 0 || index + 1 >= stmts.len() {
            return None;
        }
        let cond_op1 = last_if_op1?;
        let StmtKind::Assign { left: pre_left, right: pre_right } = &self.scene.ir_arena.stmt(stmts[index - 1]).kind else {
            return None;
        };
        let StmtKind::Assign { left: stmt_left, .. } = &self.scene.ir_arena.stmt(stmt_id).kind else {
            return None;
        };
        let pre_left_name = self.local_name(*pre_left)?;
        let matches_postfix = Some(pre_left_name.as_str()) == Some(cond_op1) && self.local_name(*pre_right) == self.local_name(*stmt_left) && Some(pre_left_name.as_str()) == Some(name);
        if !matches_postfix {
            return None;
        }
        let (is_add, left_name) = self.increment_operator(stmt_id)?;
        Some(format!("{left_name}{}", if is_add { "++" } else { "--" }))
    }

    fn render_increment_block(&mut self, block: u32, depth: usize) -> String {
        let stmts = self.cfg.blocks[block as usize].stmts.clone();
        let mut parts: Vec<String> = Vec::new();
        for stmt_id in stmts.iter().copied() {
            if let Some(part) = self.render_assign_text(stmt_id, depth) {
                parts.push(part);
            }
        }
        parts.join(", ")
    }

    fn render_assign_text(&self, stmt_id: crate::base::ir::StmtId, depth: usize) -> Option<String> {
        use crate::base::ir::StmtKind;
        let StmtKind::Assign { left, right } = &self.scene.ir_arena.stmt(stmt_id).kind else {
            return None;
        };
        let left_text = render_value_source_at(self.scene, (*left).into(), &self.temps, self.base_depth + depth);
        let right_text = render_value_source_at(self.scene, (*right).into(), &self.temps, self.base_depth + depth);
        if left_text.is_empty() || right_text.is_empty() {
            return None;
        }
        Some(format!("{left_text} = {right_text}"))
    }

    fn for_of_header(&self, header: u32, condition_expr: u32, depth: usize) -> Option<(String, Vec<crate::base::ir::StmtId>, u32)> {
        use crate::base::ir::{StmtKind, ValueData};
        if self.scene.types_inferred {
            return None;
        }
        let iterable = Self::for_of_iterable(self.scene, condition_expr)?;
        let body = cfg_successors(self.cfg, header).first().copied()?;
        let body_stmts = self.cfg.blocks[body as usize].stmts.clone();
        if body_stmts.len() < 2 || !matches!(self.scene.ir_arena.stmt(body_stmts[0]).kind, StmtKind::Assign { .. }) {
            return None;
        }
        let StmtKind::Assign { left: item, right: cast } = &self.scene.ir_arena.stmt(body_stmts[1]).kind else {
            return None;
        };
        if !matches!(self.scene.ir_arena.value(*cast), ValueData::CastExpr { .. }) {
            return None;
        }
        let ValueData::Local(item_local) = self.scene.ir_arena.value(*item) else {
            return None;
        };
        let item_name = crate::base::ir::local_str(&self.scene.ir_arena.strings, item_local).to_string();
        let base_text = render_value_source_at(self.scene, iterable.into(), &self.temps, self.base_depth + depth);
        let (binder, skip) = Self::for_of_binder(self.scene, &item_name, &body_stmts);
        Some((format!("for (let {binder} of {base_text}) {{"), skip, body))
    }

    fn for_of_iterable(scene: &crate::scene::Scene, condition_expr: u32) -> Option<crate::base::ir::ValueId> {
        use crate::base::ir::{StmtKind, ValueData};
        let ValueData::ConditionExpr { binop } = scene.ir_arena.value(condition_expr.into()) else {
            return None;
        };
        let ValueData::Local(done_local) = scene.ir_arena.value(binop.op1) else {
            return None;
        };
        if !crate::base::ir::local_str(&scene.ir_arena.strings, done_local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
            return None;
        }
        let constant_true = matches!(scene.ir_arena.value(binop.op2), ValueData::Constant(c) if c.get_value(&scene.ir_arena.strings) == "true");
        if !constant_true {
            return None;
        }
        let done_stmt = done_local.get_declaring_stmt()?;
        let StmtKind::Assign { right: done_right, .. } = &scene.ir_arena.stmt(done_stmt).kind else {
            return None;
        };
        let ValueData::InstanceFieldRef {
            base: next_result, field: done_field, ..
        } = scene.ir_arena.value(*done_right)
        else {
            return None;
        };
        if field_name_source(scene, done_field) != "done" {
            return None;
        }
        let ValueData::Local(next_local) = scene.ir_arena.value(*next_result) else {
            return None;
        };
        let next_stmt = next_local.get_declaring_stmt()?;
        let StmtKind::Assign { right: next_right, .. } = &scene.ir_arena.stmt(next_stmt).kind else {
            return None;
        };
        let ValueData::InstanceInvokeExpr {
            base: iterator_local,
            invoke: next_invoke,
        } = scene.ir_arena.value(*next_right)
        else {
            return None;
        };
        if invoke_method_name(&scene.registry, next_invoke) != "next" {
            return None;
        }
        let ValueData::Local(iterator_value) = scene.ir_arena.value(*iterator_local) else {
            return None;
        };
        let iterator_stmt = iterator_value.get_declaring_stmt()?;
        let StmtKind::Assign { right: iterator_right, .. } = &scene.ir_arena.stmt(iterator_stmt).kind else {
            return None;
        };
        let ValueData::InstanceInvokeExpr {
            base: iterable,
            invoke: iterator_invoke,
        } = scene.ir_arena.value(*iterator_right)
        else {
            return None;
        };
        if invoke_method_name(&scene.registry, iterator_invoke) != "Symbol.iterator" {
            return None;
        }
        Some(*iterable)
    }

    fn for_of_binder(scene: &crate::scene::Scene, item_name: &str, body_stmts: &[crate::base::ir::StmtId]) -> (String, Vec<crate::base::ir::StmtId>) {
        let mut skip: Vec<crate::base::ir::StmtId> = vec![body_stmts[0], body_stmts[1]];
        let binder = if item_name.starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
            let names = Self::collect_binder_names(scene, item_name, body_stmts, &mut skip);
            format!("[{}]", names.join(", "))
        } else {
            item_name.to_string()
        };
        (binder, skip)
    }

    fn collect_binder_names(scene: &crate::scene::Scene, item_name: &str, body_stmts: &[crate::base::ir::StmtId], skip: &mut Vec<crate::base::ir::StmtId>) -> Vec<String> {
        let mut names = Vec::new();
        for &stmt_id in body_stmts.iter().skip(2) {
            let Some(name) = Self::binder_name_for_stmt(scene, item_name, stmt_id) else {
                break;
            };
            names.push(name);
            skip.push(stmt_id);
        }
        names
    }

    fn binder_name_for_stmt(scene: &crate::scene::Scene, item_name: &str, stmt_id: crate::base::ir::StmtId) -> Option<String> {
        use crate::base::ir::{StmtKind, ValueData};
        let StmtKind::Assign { left, right } = &scene.ir_arena.stmt(stmt_id).kind else {
            return None;
        };
        let ValueData::ArrayRef { base, .. } = scene.ir_arena.value(*right) else {
            return None;
        };
        let ValueData::Local(base_local) = scene.ir_arena.value(*base) else {
            return None;
        };
        if crate::base::ir::local_str(&scene.ir_arena.strings, base_local) != item_name {
            return None;
        }
        let ValueData::Local(left_local) = scene.ir_arena.value(*left) else {
            return None;
        };
        Some(crate::base::ir::local_str(&scene.ir_arena.strings, left_local).to_string())
    }

    pub(super) fn emit_loop(&mut self, current: u32, info: &LoopInfo, stop: &std::collections::HashSet<u32>, depth: usize) -> Option<u32> {
        use crate::base::ir::StmtKind;
        if info.kind == LoopKind::DoWhile {
            self.push(depth, "do {".to_string());
            self.loop_contexts.push(LoopContext {
                blocks: info.blocks.clone(),
                continue_targets: std::collections::HashSet::from([info.continue_target]),
            });
            if info.condition_block == Some(current) {
                self.visited.insert(current);
                self.last_block = Some(current);
                let condition = self.emit_stmts(current, depth + 1).unwrap_or_default();
                self.loop_contexts.pop();
                self.push(depth, format!("}} while ({condition})"));
                return Some(info.exit);
            }
            self.active_loop_headers.insert(current);
            let mut body_stop = stop.clone();
            body_stop.insert(info.continue_target);
            body_stop.insert(info.exit);
            self.emit_region(current, &body_stop, depth + 1);
            self.loop_contexts.pop();
            self.active_loop_headers.remove(&current);
            let condition_block = info.condition_block.unwrap_or(info.continue_target);
            let condition_stmt = self.cfg.blocks[condition_block as usize].stmts.last().copied();
            let mut condition = String::new();
            if let Some(stmt_id) = condition_stmt
                && let StmtKind::If { condition_expr } = &self.scene.ir_arena.stmt(stmt_id).kind
            {
                condition = self.loop_condition(condition_block, (*condition_expr).into(), depth);
                self.begin_statement(stmt_id);
            }
            self.push(depth, format!("}} while ({condition})"));
            return Some(info.exit);
        }
        let condition_stmt = self.cfg.blocks[current as usize].stmts.last().copied()?;
        let StmtKind::If { condition_expr } = &self.scene.ir_arena.stmt(condition_stmt).kind else {
            return None;
        };
        if info.kind == LoopKind::While {
            if let Some((for_header, skip, body)) = self.for_of_header(current, (*condition_expr).into(), depth) {
                self.visited.insert(current);
                self.last_block = Some(current);
                self.begin_statement(condition_stmt);
                self.push(depth, for_header);
                self.skip_stmts.extend(skip.iter().copied());
                self.loop_contexts.push(LoopContext {
                    blocks: info.blocks.clone(),
                    continue_targets: std::collections::HashSet::from([info.continue_target]),
                });
                let mut loop_stop = stop.clone();
                loop_stop.insert(current);
                loop_stop.insert(info.exit);
                self.emit_region(body, &loop_stop, depth + 1);
                self.loop_contexts.pop();
                self.skip_stmts.retain(|stmt| !skip.contains(stmt));
                self.push(depth, "}".to_string());
                return Some(info.exit);
            }
        }
        let mut condition = self.loop_condition(current, (*condition_expr).into(), depth);
        if info.negate {
            condition = format!("!({condition})");
        }
        self.visited.insert(current);
        self.last_block = Some(current);
        self.begin_statement(condition_stmt);
        let successors = cfg_successors(self.cfg, current);
        let body = if info.negate { successors.get(1).copied()? } else { successors.first().copied()? };
        let mut loop_stop = stop.clone();
        loop_stop.insert(current);
        loop_stop.insert(info.exit);
        if let Some(inc) = info.inc_block {
            loop_stop.insert(inc);
        }
        if info.kind == LoopKind::For {
            let inc = info.inc_block?;
            let increment = self.render_increment_block(inc, depth);
            self.push(depth, format!("for (; {condition}; {increment}) {{"));
        } else {
            self.push(depth, format!("while ({condition}) {{"));
        }
        self.loop_contexts.push(LoopContext {
            blocks: info.blocks.clone(),
            continue_targets: std::collections::HashSet::from([info.continue_target]),
        });
        self.emit_region(body, &loop_stop, depth + 1);
        self.loop_contexts.pop();
        self.push(depth, "}".to_string());
        Some(info.exit)
    }

    pub(super) fn short_circuit_early_exit(&self, current: u32) -> Option<(u32, u32, u32)> {
        use crate::base::ir::StmtKind;
        let current_last = self.cfg.blocks[current as usize].stmts.last().copied()?;
        if !matches!(self.scene.ir_arena.stmt(current_last).kind, StmtKind::If { .. }) {
            return None;
        }
        let successors = cfg_successors(self.cfg, current);
        if successors.len() != 2 {
            return None;
        }
        let (middle, false_target) = (successors[0], successors[1]);
        let middle_last = self.cfg.blocks[middle as usize].stmts.last().copied()?;
        if !matches!(self.scene.ir_arena.stmt(middle_last).kind, StmtKind::If { .. }) {
            return None;
        }
        let middle_successors = cfg_successors(self.cfg, middle);
        if middle_successors.len() != 2 || middle_successors[1] != false_target {
            return None;
        }
        let body = middle_successors[0];
        let empty = std::collections::HashSet::new();
        if self.reaches(body, false_target, &empty) {
            return None;
        }
        Some((middle, false_target, body))
    }
}
