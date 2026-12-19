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

use super::model::PagEdge;
use super::model::PagEdgeKind;
use super::model::PagError;
use super::model::PagNode;
use super::model::PagNodeData;
use super::model::PagNodeId;
use super::model::PagNodeKind;
use super::model::PagValue;
use super::node::initial_data_for;
use crate::graph::pta::context::CONTAINER_ELEMENT_CID;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pts_ds::PtsCollectionType;
use crate::graph::pta::pts_ds::PtsData;
use indexmap::IndexMap;
use indexmap::IndexSet;
use std::collections::HashMap;

const ARRAY_PROPERTIES: &[&str] = &[
    "length",
    "push",
    "pop",
    "shift",
    "unshift",
    "splice",
    "slice",
    "concat",
    "join",
    "reverse",
    "sort",
    "indexOf",
    "lastIndexOf",
    "forEach",
    "map",
    "filter",
    "reduce",
    "reduceRight",
    "every",
    "some",
    "find",
    "findIndex",
];

#[derive(Clone, Debug, Default)]
pub struct Pag {
    next_id: PagNodeId,
    nodes: IndexMap<PagNodeId, PagNode>,
    edges: Vec<PagEdge>,
    pts_kind: PtsCollectionType,
    context_value_to_id: HashMap<PagValue, IndexMap<ContextId, PagNodeId>>,
    export_info_to_id: HashMap<String, PagNodeId>,
    context_base_to_id: HashMap<PagValue, IndexMap<ContextId, Vec<PagNodeId>>>,
    addr_edges: IndexSet<usize>,
    stash_addr_edges: IndexSet<usize>,
    cloned_node_map: HashMap<PagNodeId, HashMap<PagNodeId, PagNodeId>>,
    next_synthetic_value_id: u32,
    fields_by_key: HashMap<String, IndexSet<PagNodeId>>,
    container_elements: HashMap<(PagNodeId, String), PagNodeId>,
}

impl Pag {
    pub fn new(pts_kind: PtsCollectionType) -> Self {
        Self {
            next_id: 1,
            pts_kind,
            next_synthetic_value_id: 1_500_000_000,
            fields_by_key: HashMap::new(),
            container_elements: HashMap::new(),
            ..Self::default()
        }
    }

    pub fn pts_kind(&self) -> PtsCollectionType {
        self.pts_kind
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[doc(alias = "getNode")]
    pub fn get_node(&self, id: PagNodeId) -> Option<&PagNode> {
        self.nodes.get(&id)
    }

    #[doc(alias = "getNodeMut")]
    pub fn get_node_mut(&mut self, id: PagNodeId) -> Option<&mut PagNode> {
        self.nodes.get_mut(&id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = &PagNode> {
        self.nodes.values()
    }

    pub fn edges(&self) -> &[PagEdge] {
        &self.edges
    }

    pub fn add_node(&mut self, kind: PagNodeKind, cid: Option<ContextId>, value: PagValue, stmt: Option<u32>) -> PagNodeId {
        let data = initial_data_for(kind);
        self.add_node_with(kind, cid, value, stmt, data)
    }

    pub fn add_node_with(&mut self, kind: PagNodeKind, cid: Option<ContextId>, value: PagValue, stmt: Option<u32>, data: PagNodeData) -> PagNodeId {
        self.add_node_impl(kind, cid, value, stmt, data, true)
    }

    fn add_node_impl(&mut self, kind: PagNodeKind, cid: Option<ContextId>, value: PagValue, stmt: Option<u32>, data: PagNodeData, refresh: bool) -> PagNodeId {
        let id = self.next_id;
        self.next_id += 1;
        let node = PagNode {
            data,
            ..PagNode::new(id, kind, cid, value.clone(), stmt, self.pts_kind)
        };
        self.nodes.insert(id, node);
        if let Some(field_key) = value.field_key() {
            self.fields_by_key.entry(field_key.to_string()).or_default().insert(id);
        }
        if !refresh {
            return id;
        }
        if let PagValue::ExportInfo { name } = &value {
            self.export_info_to_id.insert(name.clone(), id);
        } else if let Some(cid) = cid {
            self.context_value_to_id.entry(value.clone()).or_default().insert(cid, id);
            if matches!(value, PagValue::InstanceField { .. } | PagValue::ArrayRef { .. }) {
                let base_key = match &value {
                    PagValue::InstanceField { base_value_id, .. } | PagValue::ArrayRef { base_value_id, .. } => *base_value_id,
                    _ => 0,
                };
                let base_value = PagValue::Local {
                    value_id: base_key,
                    name: String::new(),
                };
                self.context_base_to_id.entry(base_value).or_default().entry(cid).or_default().push(id);
            }
        }
        id
    }

    #[doc(alias = "hasExportNode")]
    pub fn has_export_node(&self, name: &str) -> Option<PagNodeId> {
        self.export_info_to_id.get(name).copied()
    }

    #[doc(alias = "hasCtxNode")]
    pub fn has_ctx_node(&self, cid: ContextId, value: &PagValue) -> Option<PagNodeId> {
        self.context_value_to_id.get(value).and_then(|by_cid| by_cid.get(&cid)).copied()
    }

    #[doc(alias = "getOrNewNodeWith")]
    pub fn get_or_new_node_with(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: Option<u32>, data: PagNodeData) -> PagNodeId {
        if let Some(id) = self.has_ctx_node(cid, &value) {
            return id;
        }
        self.add_node_with(kind, Some(cid), value, stmt, data)
    }

    #[doc(alias = "getOrNewNode")]
    pub fn get_or_new_node(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: Option<u32>) -> PagNodeId {
        if let PagValue::ExportInfo { name } = &value {
            if let Some(id) = self.has_export_node(name) {
                return id;
            }
            return self.add_node(kind, Some(cid), value, stmt);
        }
        if let Some(id) = self.has_ctx_node(cid, &value) {
            return id;
        }
        self.add_node(kind, Some(cid), value, stmt)
    }

    pub fn nodes_by_value_id(&self, value_id: u32) -> Vec<PagNodeId> {
        self.nodes.iter().filter(|(_, node)| node.value.value_id() == Some(value_id)).map(|(id, _)| *id).collect()
    }

    #[doc(alias = "getNodesByValue")]
    pub fn get_nodes_by_value(&self, value: &PagValue) -> Option<&IndexMap<ContextId, PagNodeId>> {
        self.context_value_to_id.get(value)
    }

    #[doc(alias = "getNodesByBaseValue")]
    pub fn get_nodes_by_base_value(&self, base_value_id: u32) -> Option<&IndexMap<ContextId, Vec<PagNodeId>>> {
        self.context_base_to_id.get(&PagValue::Local {
            value_id: base_value_id,
            name: String::new(),
        })
    }

    pub fn edge_exists(&self, src: PagNodeId, dst: PagNodeId, kind: PagEdgeKind) -> bool {
        self.edges.iter().any(|edge| edge.src == src && edge.dst == dst && edge.kind == kind)
    }

    pub fn add_edge(&mut self, src: PagNodeId, dst: PagNodeId, kind: PagEdgeKind, stmt: Option<u32>) -> bool {
        let stored_kind = match kind {
            // LoadPagEdge passes Copy to its constructor in the TypeScript version; keep that.
            PagEdgeKind::Load => PagEdgeKind::Copy,
            other => other,
        };
        if self.edge_exists(src, dst, stored_kind) {
            return false;
        }
        let index = self.edges.len();
        self.edges.push(PagEdge { src, dst, kind: stored_kind, stmt });
        let src_is_heap_like = matches!(self.nodes.get(&src).map(|node| node.kind), Some(PagNodeKind::Function | PagNodeKind::GlobalThis | PagNodeKind::HeapObj));
        match kind {
            PagEdgeKind::Copy | PagEdgeKind::InterProceduralCopy => {
                if let Some(node) = self.nodes.get_mut(&src) {
                    node.edges.copy_out.insert(index);
                }
                if let Some(node) = self.nodes.get_mut(&dst) {
                    node.edges.copy_in.insert(index);
                }
                if src_is_heap_like {
                    self.addr_edges.insert(index);
                    self.stash_addr_edges.insert(index);
                }
            }
            PagEdgeKind::Address => {
                if let Some(node) = self.nodes.get_mut(&src) {
                    node.edges.address_out.insert(index);
                }
                if let Some(node) = self.nodes.get_mut(&dst) {
                    node.edges.address_in.insert(index);
                }
                self.addr_edges.insert(index);
                self.stash_addr_edges.insert(index);
            }
            PagEdgeKind::Write => {
                if let Some(node) = self.nodes.get_mut(&src) {
                    node.edges.write_out.insert(index);
                }
                if let Some(node) = self.nodes.get_mut(&dst) {
                    node.edges.write_in.insert(index);
                }
            }
            PagEdgeKind::Load => {
                if let Some(node) = self.nodes.get_mut(&src) {
                    node.edges.load_out.insert(index);
                }
                if let Some(node) = self.nodes.get_mut(&dst) {
                    node.edges.load_in.insert(index);
                }
            }
            PagEdgeKind::This => {
                if let Some(node) = self.nodes.get_mut(&src) {
                    node.edges.this_out.insert(index);
                }
                if let Some(node) = self.nodes.get_mut(&dst) {
                    node.edges.this_in.insert(index);
                }
            }
            PagEdgeKind::Unknown => {}
        }
        true
    }

    #[doc(alias = "getAddrEdges")]
    pub fn get_addr_edges(&self) -> Vec<usize> {
        self.stash_addr_edges.iter().copied().collect()
    }

    pub fn reset_addr_edges(&mut self) {
        self.stash_addr_edges.clear();
    }

    #[doc(alias = "setPtForNode")]
    pub fn set_pt_for_node(&mut self, id: PagNodeId, pts: PtsData) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.set_point_to(pts);
        }
    }

    pub fn field_peers(&self, field_key: &str) -> Vec<PagNodeId> {
        self.fields_by_key.get(field_key).map(|nodes| nodes.iter().copied().collect()).unwrap_or_default()
    }

    #[doc(alias = "getNodesByBaseValueOf")]
    pub fn get_nodes_by_base_value_of(&self, value: &PagValue) -> Option<&IndexMap<ContextId, Vec<PagNodeId>>> {
        let base_value = match value.value_id() {
            Some(value_id) => PagValue::Local { value_id, name: String::new() },
            None => value.clone(),
        };
        self.context_base_to_id.get(&base_value)
    }

    fn container_class(&self, id: PagNodeId) -> Option<String> {
        match self.get_node(id).map(|node| &node.data) {
            Some(PagNodeData::Container(data)) => Some(data.class_name.clone()),
            _ => None,
        }
    }

    #[doc(alias = "getOrClonePagFuncNode")]
    pub fn get_or_clone_pag_func_node(&mut self, base_pt: PagNodeId) -> Option<PagNodeId> {
        let kind = self.get_node(base_pt)?.kind;
        if kind != PagNodeKind::Function {
            return None;
        }
        self.get_or_clone_node(base_pt, base_pt).ok()
    }

    #[doc(alias = "getOrClonePagFieldNode")]
    pub fn get_or_clone_pag_field_node(&mut self, src: PagNodeId, base_pt: PagNodeId) -> Option<PagNodeId> {
        let base_kind = self.get_node(base_pt).map(|node| node.kind)?;
        let field_key = self.get_node(src).and_then(|node| node.value.field_key().map(|key| key.to_string()))?;
        let is_field_cached = matches!(self.get_node(base_pt).map(|node| &node.data), Some(PagNodeData::NewExpr(_) | PagNodeData::GlobalThis(_)));
        if is_field_cached {
            if let Some(existing) = self.get_node(base_pt).and_then(|node| node.get_field_node(&field_key)) {
                return Some(existing);
            }
            let clone = self.get_or_clone_node(src, base_pt).ok()?;
            if let Some(node) = self.nodes.get_mut(&base_pt) {
                node.add_field_node(&field_key, clone);
            }
            if let Some(node) = self.nodes.get_mut(&clone) {
                node.base_pt = Some(base_pt);
            }
            return Some(clone);
        }
        if base_kind == PagNodeKind::HeapObj && self.container_class(base_pt).is_some() {
            return self.handle_container_field_access(base_pt, src, &field_key);
        }
        None
    }

    fn handle_container_field_access(&mut self, base_pt: PagNodeId, src: PagNodeId, field_key: &str) -> Option<PagNodeId> {
        let container_class = self.container_class(base_pt)?;
        let field_name = field_key.rsplit('.').next().unwrap_or(field_key);
        let (container_type, is_element_access) = if container_class.contains("lib.es5.d.ts: Array") || container_class.contains("ArrayType") {
            ("Array", !ARRAY_PROPERTIES.contains(&field_name))
        } else if container_class.contains("lib.es2015.collection.d.ts: Map") {
            ("Map", field_name == "field")
        } else if container_class.contains("lib.es2015.collection.d.ts: Set") {
            ("Set", field_name == "field")
        } else {
            ("", false)
        };
        if is_element_access && !container_type.is_empty() {
            return self.get_or_clone_pag_container_field_node(base_pt, container_type);
        }
        let clone = self.get_or_clone_node(src, base_pt).ok()?;
        if let Some(node) = self.nodes.get_mut(&clone) {
            node.base_pt = Some(base_pt);
        }
        Some(clone)
    }

    #[doc(alias = "getOrClonePagContainerFieldNode")]
    pub fn get_or_clone_pag_container_field_node(&mut self, base_pt: PagNodeId, class_name: &str) -> Option<PagNodeId> {
        let base_kind = self.get_node(base_pt).map(|node| node.kind)?;
        if base_kind != PagNodeKind::HeapObj {
            return None;
        }
        if let Some(element) = self.container_elements.get(&(base_pt, class_name.to_string())) {
            return Some(*element);
        }
        if let Some(PagNodeData::Container(data)) = self.get_node(base_pt).map(|node| &node.data) {
            if let Some(element) = data.element_node {
                return Some(element);
            }
        }
        if !matches!(class_name, "Array" | "Set" | "Map") {
            return None;
        }
        let base_value_id = self.get_node(base_pt).and_then(|node| node.value.value_id()).unwrap_or(0);
        let value = PagValue::InstanceField {
            value_id: self.next_synthetic_value_id,
            base_value_id,
            field_key: "field".to_string(),
        };
        self.next_synthetic_value_id = self.next_synthetic_value_id.wrapping_add(1);
        let element = self.add_node_with(PagNodeKind::RefVar, Some(CONTAINER_ELEMENT_CID), value, None, PagNodeData::Plain);
        if let Some(PagNodeData::Container(data)) = self.nodes.get_mut(&base_pt).map(|node| &mut node.data) {
            data.element_node = Some(element);
        }
        if let Some(node) = self.nodes.get_mut(&element) {
            node.base_pt = Some(base_pt);
        }
        self.container_elements.insert((base_pt, class_name.to_string()), element);
        Some(element)
    }

    #[doc(alias = "getOrCloneNode")]
    pub fn get_or_clone_node(&mut self, src: PagNodeId, base_pt: PagNodeId) -> Result<PagNodeId, PagError> {
        let source = self.nodes.get(&src).cloned().ok_or(PagError::ClonedNodeRecloned)?;
        if source.base_pt.is_some() {
            return Err(PagError::ClonedNodeRecloned);
        }
        let cached = self.cloned_node_map.entry(src).or_default().get(&base_pt).copied();
        if let Some(cached) = cached {
            return Ok(cached);
        }
        // Clones are not registered in the context maps (`addPagNode(..., refresh = false)`).
        let clone_id = self.add_node_impl(source.kind, source.cid, source.value.clone(), source.stmt, source.data.clone(), false);
        if let Some(node) = self.nodes.get_mut(&clone_id) {
            node.cloned_from = Some(src);
        }
        self.cloned_node_map.entry(src).or_default().insert(base_pt, clone_id);
        Ok(clone_id)
    }
}
