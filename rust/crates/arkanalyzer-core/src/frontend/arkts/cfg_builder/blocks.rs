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
use super::BlockBuilder;
use super::CfgBuilder;
use super::SBId;
use super::StmtBuilder;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use indexmap::IndexSet;

impl CfgBuilder {
    fn build_switch_next_blocks(&mut self, origin: SBId, block: BBId, is_last: bool) {
        let nexts = self.stmts[origin as usize].nexts.clone();
        if nexts.is_empty() {
            let after_switch = self.stmts[origin as usize].after_switch;
            if let Some(next_block) = after_switch.and_then(|asw| self.stmts[asw as usize].block)
                && (is_last || next_block != block)
            {
                self.push_next_block(block, next_block);
            }
        }
        for next in nexts {
            if let Some(next_block) = self.stmts[next as usize].block
                && (is_last || next_block != block)
            {
                self.push_next_block(block, next_block);
            }
        }
    }

    fn push_next_block(&mut self, block: BBId, next_block: BBId) {
        self.blocks[block as usize].nexts.push(next_block);
        self.blocks[next_block as usize].lasts.push(block);
    }

    pub(super) fn judge_last_type(&mut self, s: SBId, last: SBId) {
        let last_type = self.stmts[last as usize].type_tag.clone();
        if last_type == "ifStatement" {
            if self.stmts[last as usize].next_t.is_none() {
                self.stmts[last as usize].next_t = Some(s);
            } else {
                self.stmts[last as usize].next_f = Some(s);
            }
            self.stmts[s as usize].lasts.insert(last);
        } else if last_type == "loopStatement" || last_type == "catchOrNot" {
            self.stmts[last as usize].next_t = Some(s);
            self.stmts[s as usize].lasts.insert(last);
        } else {
            self.stmts[last as usize].next = Some(s);
            self.stmts[s as usize].lasts.insert(last);
        }
    }

    fn delete_exit_after_switch(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        if self.stmts[exit as usize].type_tag == "switchExit" {
            self.stmts[last as usize].after_switch = exit_next;
        }
        if let Some(en) = exit_next {
            self.stmts[en as usize].lasts.shift_remove(&exit);
        }
        self.stmts[last as usize].nexts.retain(|&item| item != exit);
        if self.stmts[last as usize].nexts.is_empty() {
            self.stmts[last as usize].next = exit_next;
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.insert(last);
            }
        }
        let exit_next_type = exit_next.map(|en| self.stmts[en as usize].type_tag.clone()).unwrap_or_default();
        if self.stmts[last as usize].switch_default.is_none() && !self.stmts[last as usize].nexts.is_empty() && exit_next_type == "exit" {
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.insert(last);
            }
            self.stmts[last as usize].next = exit_next;
        }
    }

    fn delete_exit_for_last(&mut self, last: SBId, exit: SBId) {
        if self.stmts[last as usize].is_condition() {
            self.delete_exit_after_condition(last, exit);
        } else if self.stmts[last as usize].is_switch() {
            self.delete_exit_after_switch(last, exit);
        } else if self.stmts[last as usize].is_try() && self.stmts[exit as usize].type_tag == "finallyExit" {
            self.delete_exit_after_try(last, exit);
        } else {
            self.delete_exit_default(last, exit);
        }
    }

    pub(super) fn build_blocks_next_last(&mut self) {
        let block_ids: Vec<BBId> = (0..self.blocks.len() as BBId).collect();
        for block in block_ids {
            self.build_block_next_last(block);
        }
    }

    fn build_block_next_last(&mut self, block: BBId) {
        let stmts = self.blocks[block as usize].stmts.clone();
        let len = stmts.len();
        for (i, &origin) in stmts.iter().enumerate() {
            let is_last = i == len - 1;
            if self.stmts[origin as usize].is_condition() {
                self.build_condition_next_blocks(origin, block, is_last);
            } else if self.stmts[origin as usize].is_switch() {
                self.build_switch_next_blocks(origin, block, is_last);
            } else {
                self.build_normal_next_blocks(origin, block, is_last);
            }
        }
    }

    fn delete_exit_after_condition(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        if self.stmts[last as usize].next_t == Some(exit) {
            self.stmts[last as usize].next_t = exit_next;
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.shift_remove(&exit);
                self.stmts[en as usize].lasts.insert(last);
            }
        } else if self.stmts[last as usize].next_f == Some(exit) {
            self.stmts[last as usize].next_f = exit_next;
            if let Some(en) = exit_next {
                self.stmts[en as usize].lasts.shift_remove(&exit);
                self.stmts[en as usize].lasts.insert(last);
            }
        }
    }

    pub(super) fn delete_exit(&mut self) {
        let exits = self.exits.clone();
        for exit in exits {
            let lasts: Vec<SBId> = self.stmts[exit as usize].lasts.iter().copied().collect();
            for last in lasts {
                self.delete_exit_for_last(last, exit);
            }
        }
        for exit in self.exits.clone() {
            if let Some(en) = self.stmts[exit as usize].next {
                self.stmts[en as usize].lasts.shift_remove(&exit);
            }
        }
    }

    fn add_stmt_to_block_queue_in_special_case(&mut self, stmt: SBId, queue: &mut Vec<SBId>) -> Option<SBId> {
        let next = self.stmts[stmt as usize].next?;
        let next_type = self.stmts[next as usize].type_tag.clone();
        let stmt_type = self.stmts[stmt as usize].type_tag.clone();
        let next_block = self.stmts[next as usize].block;
        if ((stmt_type == "continueStatement" || next_type == "loopStatement") && next_block.is_some()) || next_type.contains("exit") {
            return None;
        }
        self.stmts[next as usize].pass_times += 1;
        let pass_times = self.stmts[next as usize].pass_times;
        let lasts_size = self.stmts[next as usize].lasts.len() as u32;
        let is_do_while = self.stmts[next as usize].is_do_while;
        if pass_times == lasts_size || next_type == "loopStatement" || is_do_while {
            let next_scope = self.stmts[next as usize].scope_id;
            let stmt_scope = self.stmts[stmt as usize].scope_id;
            let next_is_condition_with_do = self.stmts[next as usize].is_condition() && self.stmts[next as usize].do_statement.is_some();
            let ast_is_case = self.stmts[stmt as usize].ast_is_case;
            if next_scope != stmt_scope && !next_is_condition_with_do && !ast_is_case {
                queue.push(next);
                return None;
            }
            return Some(next);
        }
        None
    }

    pub(super) fn add_sb(&mut self, type_tag: &str, code: String, ast_node: Option<NodeId>, scope_id: u32) -> SBId {
        let id = self.stmts.len() as SBId;
        self.stmts.push(StmtBuilder::new(type_tag, code, ast_node, scope_id));
        id
    }

    pub(super) fn build_blocks(&mut self) {
        let mut queue = vec![self.entry];
        let mut handled: IndexSet<SBId> = IndexSet::new();
        while let Some(mut stmt) = queue.pop() {
            if self.stmts[stmt as usize].type_tag.contains("exit") {
                continue;
            }
            if handled.contains(&stmt) {
                continue;
            }
            let block_id = self.blocks.len() as BBId;
            self.blocks.push(BlockBuilder {
                id: block_id,
                stmts: Vec::new(),
                nexts: Vec::new(),
                lasts: Vec::new(),
            });
            self.fill_block(&mut stmt, block_id, &mut queue, &mut handled);
        }
    }

    fn fill_block(&mut self, stmt: &mut SBId, block_id: BBId, queue: &mut Vec<SBId>, handled: &mut IndexSet<SBId>) {
        loop {
            let current = *stmt;
            if handled.contains(&current) {
                break;
            }
            let type_tag = self.stmts[current as usize].type_tag.clone();
            let is_do_while = self.stmts[current as usize].is_do_while;
            let has_do_while_body = self.stmts[current as usize].has_do_while_body;
            if type_tag == "loopStatement" && !self.blocks[block_id as usize].stmts.is_empty() && (!is_do_while || !has_do_while_body) {
                queue.push(current);
                break;
            }
            if type_tag.contains("Exit") {
                break;
            }
            self.blocks[block_id as usize].stmts.push(current);
            self.stmts[current as usize].block = Some(block_id);
            handled.insert(current);
            match self.add_stmt_to_block_queue(current, queue) {
                Some(next) => *stmt = next,
                None => break,
            }
        }
    }

    pub(super) fn cfg_builder_to_array(&mut self, stmt: SBId) {
        if self.stmts[stmt as usize].walked {
            return;
        }
        self.stmts[stmt as usize].walked = true;
        self.stmts[stmt as usize].index = self.statement_array.len() as u32;
        if !self.stmts[stmt as usize].type_tag.contains(" exit") {
            self.statement_array.push(stmt);
        }
        let type_tag = self.stmts[stmt as usize].type_tag.clone();
        if self.stmts[stmt as usize].is_condition() {
            let next_f = self.stmts[stmt as usize].next_f;
            let next_t = self.stmts[stmt as usize].next_t;
            if let Some(nf) = next_f {
                self.cfg_builder_to_array(nf);
            }
            if let Some(nt) = next_t {
                self.cfg_builder_to_array(nt);
            }
        } else if type_tag == "switchStatement" {
            let nexts = self.stmts[stmt as usize].nexts.clone();
            for ss in nexts {
                self.cfg_builder_to_array(ss);
            }
        } else if type_tag == "tryStatement" {
            let tf = self.stmts[stmt as usize].try_first;
            let cs = self.stmts[stmt as usize].catch_statement;
            let fs = self.stmts[stmt as usize].finally_statement;
            let nx = self.stmts[stmt as usize].next;
            if let Some(t) = tf {
                self.cfg_builder_to_array(t);
            }
            if let Some(c) = cs {
                self.cfg_builder_to_array(c);
            }
            if let Some(f) = fs {
                self.cfg_builder_to_array(f);
            }
            if let Some(n) = nx {
                self.cfg_builder_to_array(n);
            }
        } else if let Some(n) = self.stmts[stmt as usize].next {
            self.cfg_builder_to_array(n);
        }
    }

    fn build_condition_next_blocks(&mut self, origin: SBId, block: BBId, is_last: bool) {
        let next_t = self.stmts[origin as usize].next_t;
        if let Some(nt) = next_t
            && let Some(nt_block) = self.stmts[nt as usize].block
            && (is_last || nt_block != block)
            && !self.stmts[nt as usize].type_tag.contains(" exit")
        {
            self.push_next_block(block, nt_block);
        }
        let next_f = self.stmts[origin as usize].next_f;
        if let Some(nf) = next_f
            && let Some(nf_block) = self.stmts[nf as usize].block
            && (is_last || nf_block != block)
            && !self.stmts[nf as usize].type_tag.contains(" exit")
        {
            self.push_next_block(block, nf_block);
        }
    }

    pub(super) fn add_return_stmt(&mut self, ast: &Arena) {
        let exit_lasts: Vec<SBId> = self.stmts[self.exit as usize].lasts.iter().copied().collect();
        let not_return: Vec<SBId> = exit_lasts.into_iter().filter(|&s| self.stmts[s as usize].type_tag != "returnStatement").collect();
        if not_return.is_empty() {
            return;
        }
        let return_statement = self.add_sb("returnStatement", "return;".to_string(), None, self.stmts[self.exit as usize].scope_id);
        let mut try_or_switch_exit = false;
        if not_return.len() == 1 && self.stmts[not_return[0] as usize].block.is_some() {
            if let Some(node) = self.stmts[not_return[0] as usize].ast_node {
                try_or_switch_exit = self.is_try_or_switch_exit(ast, node);
            }
        }
        if not_return.len() == 1 && !self.stmts[not_return[0] as usize].is_condition() && !try_or_switch_exit {
            let nr = not_return[0];
            self.stmts[nr as usize].next = Some(return_statement);
            self.stmts[return_statement as usize].lasts.clear();
            self.stmts[return_statement as usize].lasts.insert(nr);
            self.stmts[return_statement as usize].next = Some(self.exit);
            let mut lasts: Vec<SBId> = self.stmts[self.exit as usize].lasts.iter().copied().collect();
            if let Some(pos) = lasts.iter().position(|&s| s == nr) {
                lasts[pos] = return_statement;
            }
            self.stmts[self.exit as usize].lasts = lasts.into_iter().collect();
            if let Some(block) = self.stmts[nr as usize].block {
                self.blocks[block as usize].stmts.push(return_statement);
                self.stmts[return_statement as usize].block = Some(block);
            }
        } else {
            self.add_return_block(return_statement, &not_return);
        }
    }

    fn is_try_or_switch_exit(&self, ast: &Arena, node: NodeId) -> bool {
        let mut p = Some(node);
        while let Some(pid) = p {
            if Some(pid) == self.ast_root {
                break;
            }
            let k = ast.get(pid).kind;
            if k == 259 || k == 256 {
                return true;
            }
            p = ast.get(pid).parent;
        }
        false
    }

    fn delete_exit_after_try(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        self.stmts[last as usize].after_final = exit_next;
        let try_first = self.stmts[last as usize].try_first;
        let try_first_is_exit = try_first.map(|tf| self.stmts[tf as usize].type_tag.contains("Exit")).unwrap_or(false);
        if try_first.is_some() && !try_first_is_exit {
            self.stmts[last as usize].next = try_first;
        } else {
            self.stmts[last as usize].next = self.stmts[last as usize].finally_statement;
        }
        self.stmts[exit as usize].lasts.shift_remove(&last);
    }

    fn add_return_block(&mut self, return_statement: SBId, not_return_stmts: &[SBId]) {
        let return_block = self.blocks.len() as BBId;
        self.blocks.push(BlockBuilder {
            id: return_block,
            stmts: vec![return_statement],
            nexts: Vec::new(),
            lasts: Vec::new(),
        });
        self.stmts[return_statement as usize].block = Some(return_block);
        for &nr in not_return_stmts {
            self.relink_return_target(nr, return_statement, return_block);
            self.stmts[return_statement as usize].lasts.insert(nr);
            self.stmts[return_statement as usize].next = Some(self.exit);
            let mut lasts: Vec<SBId> = self.stmts[self.exit as usize].lasts.iter().copied().collect();
            if let Some(pos) = lasts.iter().position(|&s| s == nr) {
                lasts[pos] = return_statement;
            }
            self.stmts[self.exit as usize].lasts = lasts.into_iter().collect();
            if let Some(b) = self.stmts[nr as usize].block {
                self.blocks[return_block as usize].lasts.push(b);
            }
        }
        self.stmts[self.exit as usize].block = Some(return_block);
    }

    fn relink_return_target(&mut self, nr: SBId, return_statement: SBId, return_block: BBId) {
        if self.stmts[nr as usize].is_condition() && self.stmts[nr as usize].next_t == Some(self.exit) {
            self.stmts[nr as usize].next_t = Some(return_statement);
            if let Some(b) = self.stmts[nr as usize].block {
                self.blocks[b as usize].nexts.insert(0, return_block);
            }
            return;
        }
        if self.stmts[nr as usize].is_condition() && self.stmts[nr as usize].next_f == Some(self.exit) {
            self.stmts[nr as usize].next_f = Some(return_statement);
            if let Some(b) = self.stmts[nr as usize].block {
                self.blocks[b as usize].nexts.push(return_block);
            }
            return;
        }
        if self.stmts[nr as usize].is_condition() {
            return;
        }
        self.stmts[nr as usize].next = Some(return_statement);
        if let Some(b) = self.stmts[nr as usize].block {
            self.blocks[b as usize].nexts.push(return_block);
        }
    }

    fn add_stmt_to_block_queue(&mut self, stmt: SBId, queue: &mut Vec<SBId>) -> Option<SBId> {
        let sb = &self.stmts[stmt as usize];
        if sb.is_condition() {
            if let Some(nf) = sb.next_f {
                queue.push(nf);
            }
            if let Some(nt) = sb.next_t {
                queue.push(nt);
            }
            None
        } else if sb.is_switch() {
            if sb.nexts.is_empty()
                && let Some(asw) = sb.after_switch
            {
                queue.push(asw);
            }
            for i in (0..sb.nexts.len()).rev() {
                queue.push(sb.nexts[i]);
            }
            if let Some(asw) = sb.after_switch
                && self.stmts[asw as usize].lasts.is_empty()
            {
                queue.push(asw);
            }
            None
        } else if sb.is_try() {
            if let Some(fs) = sb.finally_statement {
                queue.push(fs);
            }
            if let Some(cs) = sb.catch_statement {
                queue.push(cs);
            }
            if let Some(tf) = sb.try_first {
                queue.push(tf);
            }
            None
        } else if sb.next.is_some() {
            self.add_stmt_to_block_queue_in_special_case(stmt, queue)
        } else {
            None
        }
    }

    fn build_normal_next_blocks(&mut self, origin: SBId, block: BBId, is_last: bool) {
        let next = self.stmts[origin as usize].next;
        if let Some(n) = next
            && let Some(next_block) = self.stmts[n as usize].block
            && (is_last || next_block != block)
            && !self.stmts[n as usize].type_tag.contains(" exit")
        {
            self.push_next_block(block, next_block);
        }
    }

    fn delete_exit_default(&mut self, last: SBId, exit: SBId) {
        let exit_next = self.stmts[exit as usize].next;
        self.stmts[last as usize].next = exit_next;
        if let Some(en) = exit_next {
            self.stmts[en as usize].lasts.shift_remove(&exit);
            self.stmts[en as usize].lasts.insert(last);
        }
    }
}
