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

use super::PointerAnalysis;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;

impl PointerAnalysis {
    pub fn solve(&mut self) {
        self.stat.start();
        self.solve_with_retrigger(&[]);
        self.stat.end();
    }

    /// Seeds the worklist with retriggered nodes (from `PagBuilder::take_retrigger_nodes`) before
    /// draining address edges, mirroring `initWorklist`'s `addToReanalyze(getRetriggerNodes())`.
    pub fn solve_with_retrigger(&mut self, retrigger_nodes: &[PagNodeId]) {
        self.add_to_reanalyze(retrigger_nodes);
        self.init_worklist();
        self.solve_worklist();
        while self.apply_alias_groups() {
            self.solve_worklist();
        }
    }

    /// Runs the initialization and worklist until no address edge or queued node remains.
    pub fn solve_rounds(&mut self) {
        loop {
            let changed = self.init_worklist();
            if !changed && self.worklist.is_empty() {
                break;
            }
            self.solve_worklist();
            self.stat.iter_times += 1;
        }
    }

    pub(super) fn init_worklist(&mut self) -> bool {
        let mut changed = false;
        for edge_index in self.pag.get_addr_edges() {
            self.stat.processed_addr += 1;
            let edge = self.pag.edges()[edge_index].clone();
            self.ptd.add_pts(edge.dst, edge.src as i32);
            if self.pag.get_node(edge.src).map(|node| node.kind) == Some(PagNodeKind::GlobalThis) {
                self.ptd.add_pts(edge.src, edge.src as i32);
                self.worklist.push_back(edge.src);
            }
            self.worklist.push_back(edge.dst);
            changed = true;
        }
        self.pag.reset_addr_edges();
        changed
    }

    fn solve_worklist(&mut self) {
        while let Some(node) = self.worklist.pop_front() {
            self.process_node(node);
        }
    }

    fn process_node(&mut self, node: PagNodeId) {
        self.handle_this(node);
        self.handle_load_write(node);
        self.handle_copy(node);
        self.handle_pt(node);
    }

    pub(super) fn propagate(&mut self, edge_index: usize) -> bool {
        let edge = self.pag.edges()[edge_index].clone();
        if self.ptd.get_diff_pts(&edge.src).is_none() {
            return false;
        }
        let real_diff = self.ptd.calculate_diff(&edge.src, &edge.dst);
        let mut changed = false;
        for pt in real_diff.iter_items() {
            changed = self.ptd.add_pts(edge.dst, pt) || changed;
        }
        if changed {
            self.worklist.push_back(edge.dst);
        }
        changed
    }
}
