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

mod control_flow;
mod loops;
mod statements;

use super::INDENT;
use super::control_flow::LoopContext;
use super::control_flow::LoopInfo;
use super::values::display_invoke_method_name;
use super::values::field_declaring_class_is_enum;
use super::values::field_name_source;
use super::values::render_alias_define;
use super::values::render_value_source_at;
use super::values::strip_constructor_suffix;
use crate::model::ark_file::ArkFile;
use crate::model::ark_metadata::CommentItem;
use crate::scene::Scene;

pub(super) struct LiteralObject {
    fields: Vec<String>,
    props: std::collections::HashMap<String, String>,
}

pub(super) struct BodyEmitter<'a> {
    pub(super) scene: &'a Scene,
    pub(super) cfg: &'a crate::graph::cfg::Cfg,
    pub(super) source_file: Option<ArkFile>,
    pub(super) base_depth: usize,
    pub(super) used_temps: std::collections::HashSet<String>,
    pub(super) loops: std::collections::HashMap<u32, LoopInfo>,
    pub(super) active_loop_headers: std::collections::HashSet<u32>,
    pub(super) loop_contexts: Vec<LoopContext>,
    pub(super) skip_stmts: std::collections::HashSet<crate::base::ir::StmtId>,
    pub(super) force_print_temps: bool,
    pub(super) temps: std::collections::HashMap<u32, String>,
    pub(super) visited: std::collections::HashSet<u32>,
    pub(super) handled_traps: std::collections::HashSet<usize>,
    pub(super) handled_try_regions: std::collections::HashSet<usize>,
    pub(super) last_block: Option<u32>,
    pub(super) lines: Vec<(i32, String)>,
    pub(super) current_line: i32,
    pub(super) pending_comments: Vec<CommentItem>,
    pub(super) last_real_comments: Vec<CommentItem>,
    pub(super) field_temps: std::collections::HashMap<String, String>,
    pub(super) object_literals: std::collections::HashMap<u32, LiteralObject>,
    pub(super) local_names: std::collections::HashSet<String>,
    pub(super) defined_locals: std::collections::HashSet<String>,
    pub(super) is_default_method: bool,
    pub(super) exported_locals: std::collections::HashSet<String>,
}

enum RegionDispatch {
    Continue(u32),
    Return,
    Unhandled,
}

fn region_dispatch_from_exit(exit: Option<Option<u32>>) -> Option<RegionDispatch> {
    exit.map(|exit| match exit {
        Some(exit) => RegionDispatch::Continue(exit),
        None => RegionDispatch::Return,
    })
}

impl<'a> BodyEmitter<'a> {
    pub(super) fn push(&mut self, depth: usize, line: String) {
        let comments = if !self.pending_comments.is_empty() {
            std::mem::take(&mut self.pending_comments)
        } else {
            self.last_real_comments.clone()
        };
        if !comments.is_empty() {
            let indent = INDENT.repeat(self.base_depth + depth);
            for comment in &comments {
                self.lines.push((self.current_line, format!("{indent}{}", comment.content)));
            }
        }
        self.lines.push((self.current_line, format!("{}{}", INDENT.repeat(self.base_depth + depth), line)));
    }

    pub(super) fn begin_statement(&mut self, stmt_id: crate::base::ir::StmtId) {
        let comments = self.scene.stmt_leading_comments.get(&stmt_id.get()).cloned().unwrap_or_default();
        self.last_real_comments = comments.clone();
        if !comments.is_empty() {
            self.pending_comments = comments;
        }
        if let Some(position) = self.scene.ir_arena.stmt(stmt_id).get_origin_full_position() {
            if position.get_first_line() > 0 {
                self.current_line = position.get_first_line();
            }
        }
    }

    pub(super) fn emit_stmts(&mut self, block: u32, depth: usize) -> Option<String> {
        use crate::base::ir::StmtKind;
        let mut condition_expr: Option<u32> = None;
        let mut condition_stmt: Option<crate::base::ir::StmtId> = None;
        let mut stmts: Vec<_> = self.cfg.blocks[block as usize].stmts.iter().copied().filter(|stmt| !self.skip_stmts.contains(stmt)).collect();
        let last_is_if = stmts.last().map(|&id| matches!(self.scene.ir_arena.stmt(id).kind, StmtKind::If { .. })).unwrap_or(false);
        if last_is_if {
            let id = stmts.pop().expect("if statement");
            condition_stmt = Some(id);
            if let StmtKind::If { condition_expr: expr } = self.scene.ir_arena.stmt(id).kind {
                condition_expr = Some(expr.into());
            }
        }
        let mut index = 0usize;
        while index < stmts.len() {
            if let Some(next) = self.emit_new_array_with_elements(&stmts, index, depth) {
                index = next;
                continue;
            }
            if self.emit_new_with_constructor(&stmts, index, depth) {
                index += 2;
                continue;
            }
            self.emit_stmt(stmts[index], depth);
            index += 1;
        }
        let rendered = condition_expr.and_then(|expr| {
            let rendered = render_value_source_at(self.scene, expr, &self.temps, self.base_depth + depth);
            if rendered.is_empty() { None } else { Some(rendered) }
        });
        if rendered.is_some() {
            if let Some(stmt_id) = condition_stmt {
                self.begin_statement(stmt_id);
            }
        }
        rendered
    }

    fn emit_stmt(&mut self, stmt_id: crate::base::ir::StmtId, depth: usize) {
        use crate::base::ir::StmtKind;
        self.begin_statement(stmt_id);
        match &self.scene.ir_arena.stmt(stmt_id).kind {
            StmtKind::Assign { left, right } => self.emit_assign_stmt(stmt_id, *left, *right, depth),
            StmtKind::Invoke { invoke_expr } => {
                if matches!(self.scene.ir_arena.value(*invoke_expr), crate::base::ir::ValueData::PtrInvokeExpr { .. }) {
                    return;
                }
                let text = render_value_source_at(self.scene, (*invoke_expr).into(), &self.temps, self.base_depth + depth);
                if !text.is_empty() {
                    self.push(depth, format!("{text};"));
                }
            }
            StmtKind::Return { op } => {
                let text = render_value_source_at(self.scene, (*op).into(), &self.temps, self.base_depth + depth);
                self.push(depth, if text.is_empty() { "return;".to_string() } else { format!("return {text};") });
            }
            StmtKind::ReturnVoid => {
                let line = self.scene.ir_arena.stmt(stmt_id).get_origin_full_position().map(|position| position.get_first_line()).unwrap_or(0);
                if line > 0 {
                    self.push(depth, "return;".to_string());
                }
            }
            StmtKind::AliasTypeDefine(index) => {
                let data = &self.scene.ir_arena.alias_type_defines[*index as usize];
                let text = render_alias_define(self.scene, data);
                self.push(depth, text);
            }
            StmtKind::Throw { op } => {
                let text = render_value_source_at(self.scene, (*op).into(), &self.temps, self.base_depth + depth);
                self.push(depth, format!("throw {text};"));
            }
            _ => {}
        }
    }

    fn emit_assign_stmt(&mut self, stmt_id: crate::base::ir::StmtId, left: crate::base::ir::ValueId, right: crate::base::ir::ValueId, depth: usize) {
        use crate::base::ir::ValueData;
        if self.handle_assignment_guard(left, right, depth) {
            return;
        }
        let right_text = self.assignment_right_text(right, depth);
        if right_text.is_empty() {
            return;
        }
        self.remember_field_assignment(left, &right_text, depth);
        if self.emit_delete_temp_assignment(left, right, &right_text, depth) {
            return;
        }
        let redeclare = self.is_redeclaration_site(stmt_id, left, right);
        let hide_type = !self.scene.types_inferred
            && matches!(
                self.scene.ir_arena.value(right),
                ValueData::StaticFieldRef { field } if field_declaring_class_is_enum(self.scene, field)
            );
        self.emit_local_assignment(left, right_text, depth, redeclare, hide_type, Some(stmt_id));
    }

    fn handle_assignment_guard(&mut self, left: crate::base::ir::ValueId, right: crate::base::ir::ValueId, depth: usize) -> bool {
        use crate::base::ir::ValueData;
        if self.try_emit_object_literal(left, right, depth) {
            return true;
        }
        if let ValueData::Constant(constant) = self.scene.ir_arena.value(right) {
            if constant.get_value(&self.scene.ir_arena.strings) == "undefined" {
                return true;
            }
        }
        if matches!(self.scene.ir_arena.value(right), ValueData::ClosureFieldRef { .. }) {
            return true;
        }
        if matches!(self.scene.ir_arena.value(left), ValueData::Local(local) if crate::base::ir::local_str(&self.scene.ir_arena.strings, local) == "this") {
            return true;
        }
        if matches!(self.scene.ir_arena.value(right), ValueData::ParameterRef { .. }) {
            if let ValueData::Local(local) = self.scene.ir_arena.value(left) {
                self.defined_locals.insert(crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string());
            }
            return true;
        }
        let is_this_alias = matches!(self.scene.ir_arena.value(left), ValueData::Local(local) if crate::base::ir::local_str(&self.scene.ir_arena.strings, local) == "this")
            && matches!(self.scene.ir_arena.value(right), ValueData::ThisRef { .. });
        if is_this_alias {
            self.temps.insert(left.into(), "this".to_string());
            return true;
        }
        false
    }

    fn assignment_right_text(&mut self, right: crate::base::ir::ValueId, depth: usize) -> String {
        use crate::base::ir::ValueData;
        let mut right_text = render_value_source_at(self.scene, right.into(), &self.temps, self.base_depth + depth);
        let ValueData::InstanceInvokeExpr { base, invoke } = self.scene.ir_arena.value(right) else {
            return right_text;
        };
        if display_invoke_method_name(self.scene, invoke) != crate::base::names::source::CONSTRUCTOR_NAME {
            return right_text;
        }
        let base_text = render_value_source_at(self.scene, (*base).into(), &self.temps, self.base_depth + depth);
        if base_text.starts_with("new ")
            && let Some(stripped) = strip_constructor_suffix(&right_text)
        {
            right_text = stripped;
        }
        right_text
    }

    fn remember_field_assignment(&mut self, left: crate::base::ir::ValueId, right_text: &str, depth: usize) {
        use crate::base::ir::ValueData;
        match self.scene.ir_arena.value(left) {
            ValueData::StaticFieldRef { field } => {
                let field_name = field_name_source(self.scene, field);
                if !field_name.is_empty() {
                    self.field_temps.insert(field_name, right_text.to_string());
                }
            }
            ValueData::InstanceFieldRef { base, field, .. } if render_value_source_at(self.scene, (*base).into(), &self.temps, self.base_depth + depth) == "this" => {
                let field_name = field_name_source(self.scene, field);
                if !field_name.is_empty() {
                    self.field_temps.insert(field_name, right_text.to_string());
                }
            }
            _ => {}
        }
    }

    fn emit_delete_temp_assignment(&mut self, left: crate::base::ir::ValueId, right: crate::base::ir::ValueId, right_text: &str, depth: usize) -> bool {
        use crate::base::ir::ValueData;
        if !matches!(self.scene.ir_arena.value(right), ValueData::DeleteExpr { .. }) {
            return false;
        }
        let ValueData::Local(local) = self.scene.ir_arena.value(left) else {
            return false;
        };
        if !crate::base::ir::local_str(&self.scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
            return false;
        }
        self.push(depth, format!("{right_text};"));
        true
    }

    pub(super) fn emit_region(&mut self, entry: u32, stop: &std::collections::HashSet<u32>, depth: usize) {
        let mut current = entry;
        loop {
            if self.visited.contains(&current) || stop.contains(&current) {
                return;
            }
            match self.emit_region_special(current, stop, depth) {
                RegionDispatch::Continue(exit) => {
                    current = exit;
                    continue;
                }
                RegionDispatch::Return => return,
                RegionDispatch::Unhandled => {}
            }
            self.visited.insert(current);
            self.last_block = Some(current);
            let condition = self.emit_stmts(current, depth);
            let successors = self.cfg.blocks[current as usize].successor_blocks.clone();
            let Some(condition) = condition else {
                current = match next_without_condition(&successors) {
                    Some(next) => next,
                    None => return,
                };
                continue;
            };
            let (next_t, next_f) = match successors.len() {
                0 => return,
                1 => (successors[0], successors[0]),
                _ => (successors[0], successors[1]),
            };
            if let Some(exit) = self.try_emit_loop_continue(next_t, next_f, stop, depth, &condition) {
                current = exit;
                continue;
            }
            if let Some(exit) = self.try_emit_loop_while(current, next_t, next_f, stop, depth, &condition) {
                current = exit;
                continue;
            }
            let Some(exit) = self.emit_branch_merge(next_t, next_f, stop, depth, &condition) else {
                return;
            };
            current = exit;
        }
    }

    fn try_emit_loop_continue(&mut self, next_t: crate::graph::cfg::BlockId, next_f: crate::graph::cfg::BlockId, stop: &std::collections::HashSet<u32>, depth: usize, condition: &str) -> Option<u32> {
        if next_t == next_f {
            return None;
        }
        let context = self.loop_contexts.last().cloned()?;
        let target = next_t.get();
        let is_continue = context.continue_targets.contains(&target);
        let is_break = !is_continue && !context.blocks.contains(&target) && !self.block_has_return_or_throw(target);
        if !is_continue && !is_break {
            return None;
        }
        self.push(depth, format!("if ({condition}) {{"));
        if !stop.contains(&target) {
            self.emit_region(target, stop, depth + 1);
        }
        self.push(depth + 1, if is_break { "break;".to_string() } else { "continue;".to_string() });
        self.push(depth, "}".to_string());
        Some(next_f.into())
    }

    fn try_emit_loop_while(
        &mut self,
        current: u32,
        next_t: crate::graph::cfg::BlockId,
        next_f: crate::graph::cfg::BlockId,
        stop: &std::collections::HashSet<u32>,
        depth: usize,
        condition: &str,
    ) -> Option<u32> {
        if next_t == next_f {
            return None;
        }
        let loops_through_true = self.reaches(next_t.into(), current, stop);
        let loops_through_false = self.reaches(next_f.into(), current, stop);
        if loops_through_true == loops_through_false {
            return None;
        }
        let (body, exit, negate) = if loops_through_true { (next_t, next_f, false) } else { (next_f, next_t, true) };
        if self.visited.contains(&body.get()) {
            return None;
        }
        let mut loop_stop = stop.clone();
        loop_stop.insert(current);
        let condition = if negate { format!("!({condition})") } else { condition.to_string() };
        self.push(depth, format!("while ({condition}) {{"));
        self.emit_region(body.into(), &loop_stop, depth + 1);
        self.push(depth, "}".to_string());
        Some(exit.into())
    }

    fn emit_branch_merge(&mut self, next_t: crate::graph::cfg::BlockId, next_f: crate::graph::cfg::BlockId, stop: &std::collections::HashSet<u32>, depth: usize, condition: &str) -> Option<u32> {
        let merge = self.find_merge(next_t.into(), next_f.into(), stop);
        let mut branch_stop = stop.clone();
        if let Some(merge) = merge {
            branch_stop.insert(merge);
        }
        self.push(depth, format!("if ({condition}) {{"));
        self.emit_region(next_t.into(), &branch_stop, depth + 1);
        self.push(depth, "}".to_string());
        match merge {
            Some(merge) => {
                if next_f != next_t && merge != next_f.get() {
                    self.push_else(depth);
                    self.emit_region(next_f.into(), &branch_stop, depth + 1);
                    self.push(depth, "}".to_string());
                }
                Some(merge)
            }
            None => (next_t != next_f).then(|| next_f.into()),
        }
    }

    fn emit_region_special(&mut self, current: u32, stop: &std::collections::HashSet<u32>, depth: usize) -> RegionDispatch {
        if let Some(dispatch) = region_dispatch_from_exit(self.emit_finally_at(current, depth)) {
            return dispatch;
        }
        if let Some(dispatch) = region_dispatch_from_exit(self.emit_trap_at(current, depth)) {
            return dispatch;
        }
        if let Some(dispatch) = region_dispatch_from_exit(self.emit_switch_at(current, depth)) {
            return dispatch;
        }
        let loop_info = if self.active_loop_headers.contains(&current) { None } else { self.loops.get(&current).cloned() };
        if let Some(info) = loop_info {
            if let Some(exit) = self.emit_loop(current, &info, stop, depth) {
                return RegionDispatch::Continue(exit);
            }
        }
        if self.loop_contexts.is_empty() && self.active_loop_headers.is_empty() && self.skip_stmts.is_empty() {
            if let Some((middle, false_target, body)) = self.short_circuit_early_exit(current) {
                self.visited.insert(current);
                self.visited.insert(middle);
                let _ = self.emit_stmts(current, depth);
                self.force_print_temps = true;
                let _ = self.emit_stmts(middle, depth);
                self.force_print_temps = false;
                let mut body_stop = stop.clone();
                body_stop.insert(false_target);
                self.emit_region(body, &body_stop, depth);
                self.emit_region(false_target, stop, depth);
                return RegionDispatch::Return;
            }
        }
        RegionDispatch::Unhandled
    }

    fn find_merge(&self, next_t: u32, next_f: u32, stop: &std::collections::HashSet<u32>) -> Option<u32> {
        if next_t == next_f {
            return Some(next_t);
        }
        let reachable_t = self.reachable_boundary(next_t, stop);
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(next_f);
        let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(block) = queue.pop_front() {
            if !seen.insert(block) {
                continue;
            }
            if reachable_t.contains(&block) {
                return Some(block);
            }
            if stop.contains(&block) {
                continue;
            }
            for successor in self.cfg.blocks[block as usize].successor_blocks.iter().copied() {
                queue.push_back(successor.into());
            }
        }
        None
    }

    fn reachable_boundary(&self, entry: u32, stop: &std::collections::HashSet<u32>) -> std::collections::HashSet<u32> {
        let mut result: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut stack = vec![entry];
        while let Some(block) = stack.pop() {
            if !result.insert(block) {
                continue;
            }
            if stop.contains(&block) {
                continue;
            }
            for successor in self.cfg.blocks[block as usize].successor_blocks.iter().copied() {
                stack.push(successor.into());
            }
        }
        result
    }

    pub(super) fn reaches(&self, from: u32, target: u32, stop: &std::collections::HashSet<u32>) -> bool {
        let mut stack = vec![from];
        let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(block) = stack.pop() {
            if block == target {
                return true;
            }
            if !seen.insert(block) || stop.contains(&block) {
                continue;
            }
            for successor in self.cfg.blocks[block as usize].successor_blocks.iter().copied() {
                stack.push(successor.into());
            }
        }
        false
    }
}

fn next_without_condition(successors: &[crate::graph::cfg::BlockId]) -> Option<u32> {
    if successors.len() != 1 {
        return None;
    }
    Some(successors[0].into())
}
