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

use super::DynamicCallProcessor;
use super::PointerAnalysis;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pts_ds::PtsData;

impl PointerAnalysis {
    /// Mirrors `onTheFlyDynamicCallSolve`: every updated local node drives its dynamic/unknown call
    /// sites with each new points-to target; unprocessed call sites are re-analyzed and the
    /// processor's reachability work feeds the worklist again.
    pub fn on_the_fly_dynamic_call_solve(&mut self, processor: &mut dyn DynamicCallProcessor) -> bool {
        let mut changed = false;
        let mut processed: std::collections::HashSet<DynCallSiteKey> = std::collections::HashSet::new();
        let updated: Vec<(PagNodeId, PtsData)> = self.updated_nodes_this_round.iter().map(|(node, pts)| (*node, pts.clone())).collect();
        for (node_id, pts) in updated {
            let Some(node) = self.pag.get_node(node_id) else {
                continue;
            };
            if node.kind != PagNodeKind::LocalVar {
                continue;
            }
            let (dyn_sites, unknown_sites) = match &node.data {
                PagNodeData::Local(local) => (
                    local.related_dyn_call_sites.iter().copied().collect::<Vec<_>>(),
                    local.related_unknown_call_sites.iter().copied().collect::<Vec<_>>(),
                ),
                _ => (Vec::new(), Vec::new()),
            };
            let cid = node.cid.unwrap_or(0);
            for site in dyn_sites {
                changed = self.process_dynamic_site(processor, &site, &pts, cid) || changed;
                processed.insert(site);
            }
            for site in unknown_sites {
                let dyn_site = DynCallSiteKey { caller: site.caller, stmt: site.stmt };
                changed = self.process_dynamic_site(processor, &dyn_site, &pts, cid) || changed;
            }
        }
        self.updated_nodes_this_round.clear();
        let src_nodes = processor.handle_unprocessed_call_sites(&processed);
        changed = self.add_to_reanalyze(&src_nodes) || changed;
        changed = processor.handle_reachable() || changed;
        changed = self.init_worklist() || changed;
        changed
    }

    fn process_dynamic_site(&mut self, processor: &mut dyn DynamicCallProcessor, site: &DynCallSiteKey, pts: &PtsData, cid: i32) -> bool {
        let mut changed = false;
        for pt in pts.iter_items() {
            let srcs = processor.process_dynamic_call(site, pt as PagNodeId, cid);
            changed = self.add_to_reanalyze(&srcs) || changed;
        }
        changed
    }
}
