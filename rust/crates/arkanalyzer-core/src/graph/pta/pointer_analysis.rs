//! Constraint solver for the pointer assignment graph.
//!
//! Ported from `src/callgraph/pointerAnalysis/PointerAnalysis.ts` (`initWorklist`,
//! `solveWorklist`, `processNode`, `handleCopy`, `handleThis`, `handlePt`, `propagate`,
//! `addToReanalyze`). The load/write field-cloning step, dynamic-call reanalysis, plugins,
//! statistics and Scene-driven entry setup are not ported yet; this module owns the worklist
//! and the points-to propagation core.

use std::collections::{HashMap, VecDeque};

use super::context::{CONTAINER_ELEMENT_CID, ContextId};
use super::pag::{DynCallSiteKey, Pag, PagEdgeKind, PagNodeData, PagNodeId, PagNodeKind, PagValue};
use super::pts_ds::{DiffPtsData, PtsData};
use super::stat::{PagStat, PtaStat};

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

    pub fn set_alias_groups(&mut self, alias_groups: Vec<Vec<u32>>) {
        self.alias_groups = alias_groups;
    }

    pub fn apply_alias_groups(&mut self) -> bool {
        let mut changed = false;
        for group in &self.alias_groups {
            let mut nodes: Vec<PagNodeId> = Vec::new();
            let mut pts = PtsData::default();
            for value_id in group {
                for node in self.pag.nodes_by_value_id(*value_id) {
                    nodes.push(node);
                    if let Some(node_pts) = self.ptd.get_propa_pts(&node) {
                        pts.union_with(node_pts);
                    }
                }
            }
            if pts.is_empty() {
                continue;
            }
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
        }
        changed
    }

    pub fn set_export_variable_map(&mut self, export_variable_map: HashMap<PagValue, Vec<PagValue>>) {
        self.export_variable_map = export_variable_map;
    }

    pub fn updated_nodes(&self) -> &HashMap<PagNodeId, PtsData> {
        &self.updated_nodes_this_round
    }

    pub fn reset_updated_nodes(&mut self) {
        self.updated_nodes_this_round.clear();
    }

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
                for pt in pts.iter_items() {
                    let srcs = processor.process_dynamic_call(&site, pt as PagNodeId, cid);
                    changed = self.add_to_reanalyze(&srcs) || changed;
                }
                processed.insert(site);
            }
            for site in unknown_sites {
                let dyn_site = DynCallSiteKey { caller: site.caller, stmt: site.stmt };
                for pt in pts.iter_items() {
                    let srcs = processor.process_dynamic_call(&dyn_site, pt as PagNodeId, cid);
                    changed = self.add_to_reanalyze(&srcs) || changed;
                }
            }
        }
        self.updated_nodes_this_round.clear();
        let src_nodes = processor.handle_unprocessed_call_sites(&processed);
        changed = self.add_to_reanalyze(&src_nodes) || changed;
        changed = processor.handle_reachable() || changed;
        changed = self.init_worklist() || changed;
        changed
    }

    pub fn take_pag(&mut self) -> Pag {
        std::mem::take(&mut self.pag)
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

    fn init_worklist(&mut self) -> bool {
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

    fn handle_load_write(&mut self, node: PagNodeId) {
        let Some(node_ref) = self.pag.get_node(node) else {
            return;
        };
        let Some(diff_pts) = self.ptd.get_diff_pts(&node).cloned() else {
            return;
        };
        if diff_pts.is_empty() {
            return;
        }
        let value = node_ref.value.clone();
        let base_cid = node_ref.cid.unwrap_or(0);
        if node_ref.kind == PagNodeKind::RefVar || matches!(value, PagValue::ArrayRef { .. }) {
            self.handle_field_in_edges(node, &diff_pts);
            self.handle_field_out_edges(node, &diff_pts);
            if let Some(field_key) = value.field_key() {
                for peer in self.pag.field_peers(field_key) {
                    if peer == node {
                        continue;
                    }
                    let mut changed = false;
                    for pt in diff_pts.iter_items() {
                        changed = self.ptd.add_pts(peer, pt) || changed;
                    }
                    if changed {
                        self.worklist.push_back(peer);
                    }
                }
            }
        }
        let mut instance_field_map: HashMap<ContextId, Vec<PagNodeId>> = self
            .pag
            .get_nodes_by_base_value_of(&value)
            .map(|by_cid| by_cid.iter().map(|(cid, nodes)| (*cid, nodes.clone())).collect())
            .unwrap_or_default();
        if matches!(value, PagValue::Local { .. }) {
            for dst in self.export_variable_map.get(&value).cloned().unwrap_or_default() {
                if let Some(temp) = self.pag.get_nodes_by_base_value_of(&dst) {
                    for (cid, nodes) in temp {
                        instance_field_map.entry(*cid).or_default().extend(nodes.iter().copied());
                    }
                }
            }
        }
        for (cid, nodes) in instance_field_map {
            if base_cid != -1 && cid != CONTAINER_ELEMENT_CID && cid != base_cid {
                continue;
            }
            for field in nodes {
                self.handle_field_in_edges(field, &diff_pts);
                self.handle_field_out_edges(field, &diff_pts);
            }
        }
    }

    fn clone_field_for_pt(&mut self, field: PagNodeId, pt: PagNodeId) -> Option<PagNodeId> {
        let node = self.pag.get_node(field)?;
        if node.kind == PagNodeKind::LocalVar {
            return self.pag.get_or_clone_pag_container_field_node(pt, "Array");
        }
        self.pag.get_or_clone_pag_field_node(field, pt)
    }

    fn handle_field_in_edges(&mut self, field: PagNodeId, diff_pts: &PtsData) {
        let Some(edges) = self.pag.get_node(field).map(|node| node.edges.write_in.iter().copied().collect::<Vec<_>>()) else {
            return;
        };
        for edge_index in edges {
            let src = self.pag.edges()[edge_index].src;
            self.stat.processed_write += 1;
            for pt in diff_pts.iter_items() {
                let Some(dst_node) = self.clone_field_for_pt(field, pt as PagNodeId) else {
                    continue;
                };
                if !self.pag.add_edge(src, dst_node, PagEdgeKind::Copy, None) {
                    continue;
                }
                self.stat.real_write += 1;
                if self.ptd.reset_elem(src) {
                    self.worklist.push_back(src);
                }
            }
        }
    }

    fn handle_field_out_edges(&mut self, field: PagNodeId, diff_pts: &PtsData) {
        let Some(edges) = self.pag.get_node(field).map(|node| node.edges.load_out.iter().copied().collect::<Vec<_>>()) else {
            return;
        };
        for edge_index in edges {
            let dst = self.pag.edges()[edge_index].dst;
            self.stat.processed_load += 1;
            for pt in diff_pts.iter_items() {
                let Some(src_node) = self.clone_field_for_pt(field, pt as PagNodeId) else {
                    continue;
                };
                if !self.pag.add_edge(src_node, dst, PagEdgeKind::Copy, None) {
                    continue;
                }
                self.stat.real_load += 1;
                if self.ptd.reset_elem(src_node) {
                    self.worklist.push_back(src_node);
                }
            }
        }
    }

    fn handle_copy(&mut self, node: PagNodeId) {
        let Some(edges) = self.pag.get_node(node).map(|node| node.edges.copy_out.iter().copied().collect::<Vec<_>>()) else {
            return;
        };
        for edge in edges {
            self.propagate(edge);
            self.stat.processed_copy += 1;
        }
    }

    fn handle_this(&mut self, node: PagNodeId) {
        let Some(edges) = self.pag.get_node(node).map(|node| node.edges.this_out.iter().copied().collect::<Vec<_>>()) else {
            return;
        };
        for edge in edges {
            self.propagate(edge);
            self.stat.processed_this += 1;
        }
    }

    fn handle_pt(&mut self, node: PagNodeId) {
        if let Some(diff) = self.ptd.get_diff_pts(&node).cloned() {
            let mut real_diff = diff;
            if let Some(propa) = self.ptd.get_propa_pts(&node) {
                real_diff.subtract(propa);
            }
            if !real_diff.is_empty() {
                self.updated_nodes_this_round.entry(node).or_default().union_with(&real_diff);
            }
        }
        self.ptd.flush(&node);
        let propa = self.ptd.get_propa_pts(&node).cloned().unwrap_or_default();
        self.pag.set_pt_for_node(node, propa);
    }

    fn propagate(&mut self, edge_index: usize) -> bool {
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

#[cfg(test)]
mod tests {
    use super::PointerAnalysis;
    use crate::graph::pta::context::CONTAINER_ELEMENT_CID;
    use crate::graph::pta::pag::{ContainerNodeData, Pag, PagEdgeKind, PagNodeData, PagNodeId, PagNodeKind, PagValue};
    use crate::graph::pta::pts_ds::PtsCollectionType;

    fn local(value_id: u32, name: &str) -> PagValue {
        PagValue::Local { value_id, name: name.to_string() }
    }

    fn solved_pag() -> (PointerAnalysis, usize, usize, usize) {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
        let second = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "b"), None);
        pag.add_edge(heap, first, PagEdgeKind::Address, None);
        pag.add_edge(first, second, PagEdgeKind::Copy, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        (analysis, heap, first, second)
    }

    #[test]
    fn address_edges_seed_the_worklist_and_copy_edges_propagate() {
        let (analysis, heap, first, second) = solved_pag();
        let expected = vec![heap as i32];
        assert_eq!(analysis.pag().get_node(first).expect("first").get_point_to().iter_items(), expected);
        assert_eq!(analysis.pag().get_node(second).expect("second").get_point_to().iter_items(), expected);
        assert_eq!(analysis.processed_addr(), 1);
        assert_eq!(analysis.processed_copy(), 1);
        assert!(analysis.worklist().is_empty());
    }

    #[test]
    fn this_edges_propagate_like_copy_edges() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let this_ref = pag.add_node(PagNodeKind::ThisRef, Some(3), PagValue::ThisRef { value_id: 2 }, None);
        let base = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "obj"), None);
        pag.add_edge(heap, base, PagEdgeKind::Address, None);
        pag.add_edge(base, this_ref, PagEdgeKind::This, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        assert_eq!(analysis.pag().get_node(this_ref).expect("this").get_point_to().iter_items(), vec![heap as i32]);
        assert_eq!(analysis.processed_this(), 1);
    }

    #[test]
    fn global_this_nodes_are_seeded_with_themselves() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let global_this = pag.add_node(
            PagNodeKind::GlobalThis,
            Some(-1),
            PagValue::Local {
                value_id: 1,
                name: "globalThis".to_string(),
            },
            None,
        );
        let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
        pag.add_edge(global_this, local_node, PagEdgeKind::Address, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        assert_eq!(analysis.pag().get_node(global_this).expect("global this").get_point_to().iter_items(), vec![global_this as i32]);
        assert_eq!(analysis.pag().get_node(local_node).expect("local").get_point_to().iter_items(), vec![global_this as i32]);
    }

    #[test]
    fn address_edges_are_consumed_after_initialization() {
        let (analysis, _, _, _) = solved_pag();
        assert!(analysis.pag().get_addr_edges().is_empty());
        assert_eq!(analysis.iterations(), 0, "solve() runs a single round");
    }

    #[test]
    fn solve_rounds_repeats_until_no_address_edges_remain() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
        pag.add_edge(heap, local_node, PagEdgeKind::Address, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve_rounds();
        assert_eq!(analysis.iterations(), 1);
        assert_eq!(analysis.pag().get_node(local_node).expect("local").get_point_to().iter_items(), vec![heap as i32]);
    }

    #[test]
    fn reanalyze_requires_propagated_points_to() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 2 }, None);
        let node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
        pag.add_edge(heap, node, PagEdgeKind::Address, None);
        let mut analysis = PointerAnalysis::new(pag);
        assert!(!analysis.add_to_reanalyze(&[node]), "a node without propagated points-to is not reanalyzed");
        analysis.solve();
        assert!(analysis.add_to_reanalyze(&[node]));
        assert!(analysis.worklist().contains(&node));
    }

    #[test]
    fn retriggered_nodes_are_seeded_before_the_worklist_runs() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
        let second = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "b"), None);
        pag.add_edge(heap, first, PagEdgeKind::Address, None);
        pag.add_edge(first, second, PagEdgeKind::Copy, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve_with_retrigger(&[second]);
        assert_eq!(analysis.pag().get_node(second).expect("second").get_point_to().iter_items(), vec![heap as i32]);
        assert!(analysis.worklist().is_empty());
    }

    #[test]
    fn field_nodes_are_cloned_and_cached_per_base_pointer() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let base = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let field = pag.add_node(
            PagNodeKind::RefVar,
            Some(0),
            PagValue::InstanceField {
                value_id: 2,
                base_value_id: 1,
                field_key: "obj.f".to_string(),
            },
            None,
        );
        let first = pag.get_or_clone_pag_field_node(field, base).expect("clone");
        let cached = pag.get_or_clone_pag_field_node(field, base).expect("cached clone");
        assert_eq!(first, cached);
        assert_eq!(pag.get_node(first).expect("clone node").base_pt, Some(base));
        assert_eq!(pag.get_node(base).expect("base").get_field_node("obj.f"), Some(first));
        let other_base = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 3 }, None);
        let other = pag.get_or_clone_pag_field_node(field, other_base).expect("other clone");
        assert_ne!(first, other);
    }

    #[test]
    fn container_element_access_is_redirected_to_the_element_node() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let container = pag.add_node_with(
            PagNodeKind::HeapObj,
            Some(0),
            PagValue::NewArrayExpr { value_id: 1 },
            None,
            PagNodeData::Container(ContainerNodeData {
                class_name: "lib.es5.d.ts: Array".to_string(),
                element_node: None,
            }),
        );
        let element_field = pag.add_node(
            PagNodeKind::RefVar,
            Some(0),
            PagValue::InstanceField {
                value_id: 2,
                base_value_id: 1,
                field_key: "arr.0".to_string(),
            },
            None,
        );
        let element = pag.get_or_clone_pag_field_node(element_field, container).expect("element node");
        let element_node = pag.get_node(element).expect("element");
        assert_eq!(element_node.cid, Some(CONTAINER_ELEMENT_CID));
        assert_eq!(element_node.value.field_key(), Some("field"));
        assert_eq!(pag.get_or_clone_pag_field_node(element_field, container), Some(element), "the element node is reused");

        let property_field = pag.add_node(
            PagNodeKind::RefVar,
            Some(0),
            PagValue::InstanceField {
                value_id: 3,
                base_value_id: 1,
                field_key: "arr.length".to_string(),
            },
            None,
        );
        let property = pag.get_or_clone_pag_field_node(property_field, container).expect("property clone");
        assert_eq!(pag.get_node(property).expect("property").cid, Some(0));
        assert_eq!(pag.get_node(container).expect("container").get_field_node("arr.length"), None);
    }

    #[test]
    fn load_and_write_edges_propagate_through_cloned_field_nodes() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let object_heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let object = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "obj"), None);
        let field = pag.add_node(
            PagNodeKind::RefVar,
            Some(0),
            PagValue::InstanceField {
                value_id: 2,
                base_value_id: 1,
                field_key: "obj.f".to_string(),
            },
            None,
        );
        let value_heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 3 }, None);
        let value = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "val"), None);
        let out = pag.add_node(PagNodeKind::LocalVar, Some(0), local(4, "out"), None);
        pag.add_edge(object_heap, object, PagEdgeKind::Address, None);
        pag.add_edge(value_heap, value, PagEdgeKind::Address, None);
        pag.add_edge(value, field, PagEdgeKind::Write, None);
        pag.add_edge(field, out, PagEdgeKind::Load, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        assert_eq!(analysis.pag().get_node(out).expect("out").get_point_to().iter_items(), vec![value_heap as i32]);
        let copied = analysis.pag().edges().iter().filter(|edge| edge.kind == PagEdgeKind::Copy).count();
        assert!(copied >= 2, "the field clone gets a write edge and a read edge");
    }

    struct RecordingProcessor {
        dyn_calls: Vec<(super::DynCallSiteKey, PagNodeId, i32)>,
        unprocessed: Vec<std::collections::HashSet<super::DynCallSiteKey>>,
        reachable: bool,
        retrigger: Vec<PagNodeId>,
    }

    impl super::DynamicCallProcessor for RecordingProcessor {
        fn process_dynamic_call(&mut self, call_site: &super::DynCallSiteKey, pt: PagNodeId, cid: i32) -> Vec<PagNodeId> {
            self.dyn_calls.push((*call_site, pt, cid));
            self.retrigger.clone()
        }

        fn handle_unprocessed_call_sites(&mut self, processed: &std::collections::HashSet<super::DynCallSiteKey>) -> Vec<PagNodeId> {
            self.unprocessed.push(processed.clone());
            Vec::new()
        }

        fn handle_reachable(&mut self) -> bool {
            self.reachable
        }
    }

    fn node_with_call_sites() -> (PointerAnalysis, PagNodeId, PagNodeId, super::DynCallSiteKey, crate::graph::pta::pag::CallSiteKey) {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "obj"), None);
        pag.add_edge(heap, local_node, PagEdgeKind::Address, None);
        let dyn_site = super::DynCallSiteKey { caller: 1, stmt: 10 };
        let unknown_site = crate::graph::pta::pag::CallSiteKey { caller: 1, callee: -1, stmt: 11 };
        if let Some(node) = pag.get_node_mut(local_node) {
            if let PagNodeData::Local(data) = &mut node.data {
                data.related_dyn_call_sites.insert(dyn_site);
                data.related_unknown_call_sites.insert(unknown_site);
            }
        }
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        (analysis, heap, local_node, dyn_site, unknown_site)
    }

    #[test]
    fn on_the_fly_processing_feeds_dynamic_and_unknown_call_sites() {
        let (mut analysis, heap, local_node, dyn_site, unknown_site) = node_with_call_sites();
        assert!(analysis.updated_nodes().contains_key(&local_node));
        let mut processor = RecordingProcessor {
            dyn_calls: Vec::new(),
            unprocessed: Vec::new(),
            reachable: false,
            retrigger: vec![local_node],
        };
        let changed = analysis.on_the_fly_dynamic_call_solve(&mut processor);
        assert!(changed);
        let expected_unknown = super::DynCallSiteKey {
            caller: unknown_site.caller,
            stmt: unknown_site.stmt,
        };
        assert_eq!(processor.dyn_calls, vec![(dyn_site, heap, 0), (expected_unknown, heap, 0)]);
        assert_eq!(processor.unprocessed.len(), 1);
        assert!(processor.unprocessed[0].contains(&dyn_site));
        assert!(analysis.worklist().contains(&local_node), "retriggered nodes are queued");
        assert!(analysis.updated_nodes().is_empty(), "the updated-node set is reset each round");
    }

    #[test]
    fn on_the_fly_processing_reports_reachability_changes() {
        let (mut analysis, _, _, _, _) = node_with_call_sites();
        let mut processor = RecordingProcessor {
            dyn_calls: Vec::new(),
            unprocessed: Vec::new(),
            reachable: true,
            retrigger: Vec::new(),
        };
        assert!(analysis.on_the_fly_dynamic_call_solve(&mut processor));
    }

    #[test]
    fn builder_entry_flow_feeds_the_solver() {
        use crate::graph::pta::pag_builder::{AssignStmtInfo, AssignStmtShape, EmptyCallGraphQueries, FuncStmt, PagBuilder, StmtOperand};
        let mut builder = PagBuilder::new(Pag::new(PtsCollectionType::Set), crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut ctx = crate::graph::pta::context::KFuncContextSelector::new(2);
        let heap = PagValue::NewExpr { value_id: 1 };
        let object = local(2, "obj");
        let copy_target = local(3, "b");
        let statements = |_func_id: u32| {
            vec![
                FuncStmt::Assign(AssignStmtInfo::new(
                    1,
                    object.clone(),
                    heap.clone(),
                    PagNodeKind::LocalVar,
                    PagNodeKind::HeapObj,
                    AssignStmtShape::new(StmtOperand::local("obj"), StmtOperand::NewExpr),
                )),
                FuncStmt::Assign(AssignStmtInfo::new(
                    2,
                    copy_target.clone(),
                    object.clone(),
                    PagNodeKind::LocalVar,
                    PagNodeKind::LocalVar,
                    AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")),
                )),
            ]
        };
        assert!(builder.build_for_entries(&[7], &statements, &EmptyCallGraphQueries, &mut ctx, &|_| false, &|_| Vec::new()));
        let pag = builder.take_pag();
        let mut analysis = PointerAnalysis::new(pag);
        analysis.set_export_variable_map(builder.export_variable_map_snapshot());
        analysis.solve_with_retrigger(&builder.take_retrigger_nodes());
        let object_pts = analysis
            .pag()
            .get_nodes_by_value(&object)
            .expect("object node")
            .values()
            .next()
            .copied()
            .map(|id| analysis.pag().get_node(id).expect("node").get_point_to().iter_items())
            .unwrap_or_default();
        let target_pts = analysis
            .pag()
            .get_nodes_by_value(&copy_target)
            .expect("target node")
            .values()
            .next()
            .copied()
            .map(|id| analysis.pag().get_node(id).expect("node").get_point_to().iter_items())
            .unwrap_or_default();
        assert_eq!(object_pts.len(), 1);
        assert_eq!(object_pts, target_pts, "the copy edge propagates the heap object");
        assert_eq!(analysis.processed_addr(), 1);
        assert_eq!(analysis.processed_copy(), 1);
    }

    #[test]
    fn field_nodes_propagate_their_own_points_to_through_load_and_write_edges() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let stored = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 5 }, None);
        let value = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "val"), None);
        let field = pag.add_node(
            PagNodeKind::RefVar,
            Some(0),
            PagValue::InstanceField {
                value_id: 3,
                base_value_id: 9,
                field_key: "obj.f".to_string(),
            },
            None,
        );
        let out = pag.add_node(PagNodeKind::LocalVar, Some(0), local(4, "out"), None);
        pag.add_edge(heap, field, PagEdgeKind::Address, None);
        pag.add_edge(stored, value, PagEdgeKind::Address, None);
        pag.add_edge(value, field, PagEdgeKind::Write, None);
        pag.add_edge(field, out, PagEdgeKind::Load, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        assert_eq!(analysis.pag().get_node(out).expect("out").get_point_to().iter_items(), vec![heap as i32, stored as i32]);
        assert!(analysis.stat().real_write >= 1);
    }

    #[test]
    fn container_element_write_and_read_flow_through_cloned_element_nodes() {
        use crate::graph::pta::pag::{ContainerNodeData, PagNodeData};
        let mut pag = Pag::new(PtsCollectionType::Set);
        let container = pag.add_node_with(
            PagNodeKind::HeapObj,
            Some(0),
            PagValue::NewArrayExpr { value_id: 1 },
            None,
            PagNodeData::Container(ContainerNodeData {
                class_name: "lib.es5.d.ts: Array".to_string(),
                element_node: None,
            }),
        );
        let array_local = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "arr"), None);
        let element_ref = pag.add_node(PagNodeKind::LocalVar, Some(0), PagValue::ArrayRef { value_id: 3, base_value_id: 2 }, None);
        let stored = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 4 }, None);
        let value = pag.add_node(PagNodeKind::LocalVar, Some(0), local(5, "val"), None);
        let out = pag.add_node(PagNodeKind::LocalVar, Some(0), local(6, "out"), None);
        pag.add_edge(container, array_local, PagEdgeKind::Address, None);
        pag.add_edge(stored, value, PagEdgeKind::Address, None);
        pag.add_edge(value, element_ref, PagEdgeKind::Write, None);
        pag.add_edge(element_ref, out, PagEdgeKind::Load, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        assert_eq!(analysis.pag().get_node(out).expect("out").get_point_to().iter_items(), vec![stored as i32]);
    }

    #[test]
    fn alias_groups_share_points_to_across_contexts() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
        let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "p"), None);
        let second = pag.add_node(PagNodeKind::LocalVar, Some(1), local(2, "p"), None);
        pag.add_edge(heap, first, PagEdgeKind::Address, None);
        let mut analysis = PointerAnalysis::new(pag);
        analysis.solve();
        assert!(analysis.pag().get_node(second).expect("second").get_point_to().is_empty());
        analysis.set_alias_groups(vec![vec![2]]);
        assert!(analysis.apply_alias_groups());
        assert_eq!(analysis.ptd().get_diff_pts(&second).map(|diff| diff.iter_items()).unwrap_or_default(), vec![heap as i32]);
    }
}
