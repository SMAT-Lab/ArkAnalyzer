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
use crate::graph::pta::context::CONTAINER_ELEMENT_CID;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pts_ds::PtsData;
use std::collections::HashMap;

impl PointerAnalysis {
    pub(super) fn handle_load_write(&mut self, node: PagNodeId) {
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
        }
        let mut instance_field_map: HashMap<ContextId, Vec<PagNodeId>> = self
            .pag
            .get_nodes_by_base_value_of(&value)
            .map(|by_cid| by_cid.iter().map(|(cid, nodes)| (*cid, nodes.clone())).collect())
            .unwrap_or_default();
        if matches!(value, PagValue::Local { .. }) {
            self.merge_export_variable_fields(&value, &mut instance_field_map);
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

    fn merge_export_variable_fields(&self, value: &PagValue, instance_field_map: &mut HashMap<ContextId, Vec<PagNodeId>>) {
        for dst in self.export_variable_map.get(value).cloned().unwrap_or_default() {
            let Some(temp) = self.pag.get_nodes_by_base_value_of(&dst) else {
                continue;
            };
            for (cid, nodes) in temp {
                instance_field_map.entry(*cid).or_default().extend(nodes.iter().copied());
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
                self.handle_field_in_edge_pt(field, src, pt as PagNodeId);
            }
        }
    }

    fn handle_field_in_edge_pt(&mut self, field: PagNodeId, src: PagNodeId, pt: PagNodeId) {
        let Some(dst_node) = self.clone_field_for_pt(field, pt) else {
            return;
        };
        if !self.pag.add_edge(src, dst_node, PagEdgeKind::Copy, None) {
            return;
        }
        self.stat.real_write += 1;
        if self.ptd.reset_elem(src) {
            self.worklist.push_back(src);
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
                self.handle_field_out_edge_pt(field, dst, pt as PagNodeId);
            }
        }
    }

    fn handle_field_out_edge_pt(&mut self, field: PagNodeId, dst: PagNodeId, pt: PagNodeId) {
        let Some(src_node) = self.clone_field_for_pt(field, pt) else {
            return;
        };
        if !self.pag.add_edge(src_node, dst, PagEdgeKind::Copy, None) {
            return;
        }
        self.stat.real_load += 1;
        if self.ptd.reset_elem(src_node) {
            self.worklist.push_back(src_node);
        }
    }

    pub(super) fn handle_copy(&mut self, node: PagNodeId) {
        let Some(edges) = self.pag.get_node(node).map(|node| node.edges.copy_out.iter().copied().collect::<Vec<_>>()) else {
            return;
        };
        for edge in edges {
            self.propagate(edge);
            self.stat.processed_copy += 1;
        }
    }

    pub(super) fn handle_this(&mut self, node: PagNodeId) {
        let Some(edges) = self.pag.get_node(node).map(|node| node.edges.this_out.iter().copied().collect::<Vec<_>>()) else {
            return;
        };
        for edge in edges {
            self.propagate(edge);
            self.stat.processed_this += 1;
        }
    }

    pub(super) fn handle_pt(&mut self, node: PagNodeId) {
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
}
