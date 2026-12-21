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

//! Constraint solver for the pointer assignment graph.
//!
//! Ported from `src/callgraph/pointerAnalysis/PointerAnalysis.ts` (`initWorklist`,
//! `solveWorklist`, `processNode`, `handleCopy`, `handleThis`, `handlePt`, `propagate`,
//! `addToReanalyze`), including the field-cloning and dynamic-call reanalysis loop; this module
//! owns the worklist and the points-to propagation core.

mod dynamic;
mod fields;
mod solver;

use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::Pag;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pts_ds::DiffPtsData;
use crate::graph::pta::pts_ds::PtsData;
use crate::graph::pta::stat::PagStat;
use crate::graph::pta::stat::PtaStat;
use std::collections::HashMap;
use std::collections::VecDeque;

#[cfg(test)]
mod tests;

pub trait DynamicCallProcessor {
    fn process_dynamic_call(&mut self, call_site: &DynCallSiteKey, pt: PagNodeId, cid: ContextId) -> Vec<PagNodeId>;
    fn handle_unprocessed_call_sites(&mut self, processed: &std::collections::HashSet<DynCallSiteKey>) -> Vec<PagNodeId>;
    fn handle_reachable(&mut self) -> bool;
}

#[derive(Debug, Default)]
pub struct PointerAnalysis {
    pag: Pag,
    ptd: DiffPtsData<PagNodeId, PtsData>,
    worklist: VecDeque<PagNodeId>,
    stat: PtaStat,
    pag_stat: PagStat,
    export_variable_map: HashMap<PagValue, Vec<PagValue>>,
    updated_nodes_this_round: HashMap<PagNodeId, PtsData>,
    alias_groups: Vec<Vec<u32>>,
}

impl PointerAnalysis {
    pub fn new(pag: Pag) -> Self {
        Self { pag, ..Self::default() }
    }

    pub fn seed_from_existing_pts(&mut self) -> bool {
        let mut changed = false;
        for node in self.pag.nodes() {
            let mut seeded = false;
            for item in node.get_point_to().iter_items() {
                seeded = self.ptd.add_pts(node.id, item) || seeded;
            }
            if seeded {
                self.worklist.push_back(node.id);
            }
            changed = changed || seeded;
        }
        changed
    }

    #[doc(alias = "setAliasGroups")]
    pub fn set_alias_groups(&mut self, alias_groups: Vec<Vec<u32>>) {
        self.alias_groups = alias_groups;
    }

    pub fn apply_alias_groups(&mut self) -> bool {
        let mut changed = false;
        let groups = self.alias_groups.clone();
        for group in &groups {
            let mut nodes: Vec<PagNodeId> = Vec::new();
            let mut pts = PtsData::default();
            self.collect_alias_nodes(group, &mut nodes, &mut pts);
            if pts.is_empty() {
                continue;
            }
            changed = self.apply_alias_pts(nodes, &pts) || changed;
        }
        changed
    }

    fn collect_alias_nodes(&self, group: &[u32], nodes: &mut Vec<PagNodeId>, pts: &mut PtsData) {
        for value_id in group {
            let value_nodes = self.pag.nodes_by_value_id(*value_id);
            nodes.extend(value_nodes.iter().copied());
            for node_pts in value_nodes.iter().filter_map(|node| self.ptd.get_propa_pts(node)) {
                pts.union_with(node_pts);
            }
        }
    }

    fn apply_alias_pts(&mut self, nodes: Vec<PagNodeId>, pts: &PtsData) -> bool {
        let mut changed = false;
        for node in nodes {
            let mut added = false;
            for item in pts.iter_items() {
                added = self.ptd.add_pts(node, item) || added;
            }
            if added {
                self.worklist.push_back(node);
                changed = true;
            }
        }
        changed
    }

    #[doc(alias = "setExportVariableMap")]
    pub fn set_export_variable_map(&mut self, export_variable_map: HashMap<PagValue, Vec<PagValue>>) {
        self.export_variable_map = export_variable_map;
    }

    pub fn updated_nodes(&self) -> &HashMap<PagNodeId, PtsData> {
        &self.updated_nodes_this_round
    }

    pub fn reset_updated_nodes(&mut self) {
        self.updated_nodes_this_round.clear();
    }

    pub fn take_pag(&mut self) -> Pag {
        std::mem::take(&mut self.pag)
    }

    #[doc(alias = "setPag")]
    pub fn set_pag(&mut self, pag: Pag) {
        self.pag = pag;
    }

    pub fn pag(&self) -> &Pag {
        &self.pag
    }

    pub fn ptd(&self) -> &DiffPtsData<PagNodeId, PtsData> {
        &self.ptd
    }

    pub fn iterations(&self) -> usize {
        self.stat.iter_times
    }

    pub fn processed_addr(&self) -> usize {
        self.stat.processed_addr
    }

    pub fn processed_copy(&self) -> usize {
        self.stat.processed_copy
    }

    pub fn processed_this(&self) -> usize {
        self.stat.processed_this
    }

    pub fn stat(&self) -> &PtaStat {
        &self.stat
    }

    pub fn pag_stat(&self) -> &PagStat {
        &self.pag_stat
    }

    pub fn stat_mut(&mut self) -> &mut PtaStat {
        &mut self.stat
    }

    pub fn pag_stat_mut(&mut self) -> &mut PagStat {
        &mut self.pag_stat
    }

    pub fn worklist(&self) -> &VecDeque<PagNodeId> {
        &self.worklist
    }

    pub fn add_to_reanalyze(&mut self, nodes: &[PagNodeId]) -> bool {
        let mut changed = false;
        for node in nodes {
            if !self.worklist.contains(node) && self.ptd.reset_elem(*node) {
                self.worklist.push_back(*node);
                changed = true;
            }
        }
        changed
    }

    pub fn add_points_to(&mut self, node: PagNodeId, elem: PagNodeId) -> bool {
        self.ptd.add_pts(node, elem as i32)
    }
}
