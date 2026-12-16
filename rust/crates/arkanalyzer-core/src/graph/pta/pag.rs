//! Pointer assignment graph (PAG) for the pointer analysis.
//!
//! Ported from `src/callgraph/pointerAnalysis/Pag.ts`. Node ids are `usize` and are
//! allocated by `Pag` starting at 1 (the TypeScript version uses `nodeNum + 1`).
//! Value factory dispatch (which `Value` becomes which node kind) stays in the
//! builder layer; this module owns the graph, the edge side effects and the points-to
//! sets, so the builder port can be validated against the same behavior.

use std::collections::HashMap;
use std::fmt;

use indexmap::{IndexMap, IndexSet};

use super::context::{CONTAINER_ELEMENT_CID, ContextId};
use super::pts_ds::{PtsCollectionType, PtsData, PtsIdx};
use super::utils::BuiltApiType;

pub type PagNodeId = usize;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PagEdgeKind {
    Address,
    Copy,
    Load,
    Write,
    This,
    Unknown,
    InterProceduralCopy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PagNodeKind {
    HeapObj,
    LocalVar,
    RefVar,
    Param,
    ThisRef,
    Function,
    GlobalThis,
    ExportInfo,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PagValue {
    Local { value_id: u32, name: String },
    InstanceField { value_id: u32, base_value_id: u32, field_key: String },
    StaticField { value_id: u32, field_key: String },
    ArrayRef { value_id: u32, base_value_id: u32 },
    NewExpr { value_id: u32 },
    NewArrayExpr { value_id: u32 },
    Parameter { value_id: u32, index: u32 },
    ThisRef { value_id: u32 },
    Constant { value_id: u32, text: String },
    Function { value_id: u32, signature_key: String },
    GlobalThis { value_id: u32 },
    ClosureField { value_id: u32, field_name: String },
    ExportInfo { name: String },
}

impl PagValue {
    pub fn value_id(&self) -> Option<u32> {
        match self {
            PagValue::Local { value_id, .. }
            | PagValue::InstanceField { value_id, .. }
            | PagValue::StaticField { value_id, .. }
            | PagValue::ArrayRef { value_id, .. }
            | PagValue::NewExpr { value_id }
            | PagValue::NewArrayExpr { value_id }
            | PagValue::Parameter { value_id, .. }
            | PagValue::ThisRef { value_id }
            | PagValue::Constant { value_id, .. }
            | PagValue::Function { value_id, .. }
            | PagValue::GlobalThis { value_id }
            | PagValue::ClosureField { value_id, .. } => Some(*value_id),
            PagValue::ExportInfo { .. } => None,
        }
    }

    pub fn field_key(&self) -> Option<&str> {
        match self {
            PagValue::InstanceField { field_key, .. } | PagValue::StaticField { field_key, .. } => Some(field_key),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagEdge {
    pub src: PagNodeId,
    pub dst: PagNodeId,
    pub kind: PagEdgeKind,
    pub stmt: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EdgeSets {
    pub address_in: IndexSet<usize>,
    pub address_out: IndexSet<usize>,
    pub copy_in: IndexSet<usize>,
    pub copy_out: IndexSet<usize>,
    pub load_in: IndexSet<usize>,
    pub load_out: IndexSet<usize>,
    pub write_in: IndexSet<usize>,
    pub write_out: IndexSet<usize>,
    pub this_in: IndexSet<usize>,
    pub this_out: IndexSet<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalNodeData {
    pub related_dyn_call_sites: IndexSet<DynCallSiteKey>,
    pub related_unknown_call_sites: IndexSet<CallSiteKey>,
    pub storage_link: Option<(String, String)>,
    pub sdk_param: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldNodeData {
    pub field_nodes: IndexMap<String, PagNodeId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContainerNodeData {
    pub class_name: String,
    pub element_node: Option<PagNodeId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThisRefNodeData {
    pub point_to_nodes: Vec<PagNodeId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncNodeData {
    pub method_sig_id: Option<i32>,
    pub this_pt: Option<PagNodeId>,
    pub method_type: BuiltApiType,
    pub origin_call_site: Option<i32>,
    pub args_offset: usize,
    pub origin_cid: Option<ContextId>,
}

impl Default for FuncNodeData {
    fn default() -> Self {
        Self {
            method_sig_id: None,
            this_pt: None,
            method_type: BuiltApiType::NotBuiltIn,
            origin_call_site: None,
            args_offset: 0,
            origin_cid: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PagNodeData {
    #[default]
    Plain,
    Local(LocalNodeData),
    NewExpr(FieldNodeData),
    Container(ContainerNodeData),
    ThisRef(ThisRefNodeData),
    Func(FuncNodeData),
    GlobalThis(FieldNodeData),
}

#[derive(Clone, Debug)]
pub struct PagNode {
    pub id: PagNodeId,
    pub kind: PagNodeKind,
    pub cid: Option<ContextId>,
    pub value: PagValue,
    pub stmt: Option<u32>,
    pub base_pt: Option<PagNodeId>,
    pub cloned_from: Option<PagNodeId>,
    pub edges: EdgeSets,
    pub data: PagNodeData,
    point_to: PtsData,
}

impl PagNode {
    pub fn new(id: PagNodeId, kind: PagNodeKind, cid: Option<ContextId>, value: PagValue, stmt: Option<u32>, pts_kind: PtsCollectionType) -> Self {
        Self {
            id,
            kind,
            cid,
            value,
            stmt,
            base_pt: None,
            cloned_from: None,
            edges: EdgeSets::default(),
            data: PagNodeData::default(),
            point_to: PtsData::new(pts_kind),
        }
    }

    pub fn get_point_to(&self) -> &PtsData {
        &self.point_to
    }

    pub fn add_point_to_element(&mut self, node: PagNodeId) {
        self.point_to.insert(node as PtsIdx);
    }

    pub fn set_point_to(&mut self, pts: PtsData) {
        self.point_to = pts;
    }

    pub fn has_outgoing_copy_edge(&self) -> bool {
        !self.edges.copy_out.is_empty()
    }

    pub fn field_nodes(&self) -> Option<&IndexMap<String, PagNodeId>> {
        match &self.data {
            PagNodeData::NewExpr(fields) | PagNodeData::GlobalThis(fields) => Some(&fields.field_nodes),
            _ => None,
        }
    }

    pub fn add_field_node(&mut self, field_key: &str, node: PagNodeId) -> bool {
        match &mut self.data {
            PagNodeData::NewExpr(fields) | PagNodeData::GlobalThis(fields) => {
                if fields.field_nodes.contains_key(field_key) {
                    return false;
                }
                fields.field_nodes.insert(field_key.to_string(), node);
                true
            }
            _ => false,
        }
    }

    pub fn get_field_node(&self, field_key: &str) -> Option<PagNodeId> {
        self.field_nodes().and_then(|fields| fields.get(field_key).copied())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PagError {
    ClonedNodeRecloned,
    MissingThisBase,
    MissingThisPtr,
    MissingMethod(u32),
}

impl fmt::Display for PagError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PagError::ClonedNodeRecloned => write!(formatter, "This is a cloned ref node, can not be cloned again"),
            PagError::MissingThisBase => write!(formatter, "Can not get base node"),
            PagError::MissingThisPtr => write!(formatter, "Can not get this ptr"),
            PagError::MissingMethod(func_id) => write!(formatter, "can not find ArkMethod by FuncID {func_id}"),
        }
    }
}

impl std::error::Error for PagError {}

/// Dispatches the node kind for a value, mirroring `handleLocalNode`, `createFieldNode`
/// and `handleNewExprNode`.
pub fn classify_node_kind(value: &PagValue, is_function_type: bool, is_global_this: bool, is_collection_class: bool) -> PagNodeKind {
    match value {
        PagValue::Local { .. } => {
            if is_function_type {
                PagNodeKind::Function
            } else if is_global_this {
                PagNodeKind::GlobalThis
            } else {
                PagNodeKind::LocalVar
            }
        }
        PagValue::InstanceField { .. } | PagValue::StaticField { .. } => {
            if is_function_type {
                PagNodeKind::Function
            } else {
                PagNodeKind::RefVar
            }
        }
        PagValue::ArrayRef { .. } => PagNodeKind::LocalVar,
        PagValue::NewExpr { .. } => {
            let _ = is_collection_class;
            PagNodeKind::HeapObj
        }
        PagValue::NewArrayExpr { .. } => PagNodeKind::HeapObj,
        PagValue::Parameter { .. } => PagNodeKind::Param,
        PagValue::ThisRef { .. } => PagNodeKind::ThisRef,
        PagValue::Constant { .. } => PagNodeKind::LocalVar,
        PagValue::Function { .. } => PagNodeKind::Function,
        PagValue::GlobalThis { .. } => PagNodeKind::GlobalThis,
        PagValue::ClosureField { .. } => PagNodeKind::RefVar,
        PagValue::ExportInfo { .. } => PagNodeKind::ExportInfo,
    }
}

pub fn initial_data_for(kind: PagNodeKind) -> PagNodeData {
    match kind {
        PagNodeKind::LocalVar => PagNodeData::Local(LocalNodeData::default()),
        PagNodeKind::HeapObj => PagNodeData::NewExpr(FieldNodeData::default()),
        PagNodeKind::ThisRef => PagNodeData::ThisRef(ThisRefNodeData::default()),
        PagNodeKind::Function => PagNodeData::Func(FuncNodeData::default()),
        PagNodeKind::GlobalThis => PagNodeData::GlobalThis(FieldNodeData::default()),
        _ => PagNodeData::Plain,
    }
}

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

    pub fn get_node(&self, id: PagNodeId) -> Option<&PagNode> {
        self.nodes.get(&id)
    }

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

    pub fn has_export_node(&self, name: &str) -> Option<PagNodeId> {
        self.export_info_to_id.get(name).copied()
    }

    pub fn has_ctx_node(&self, cid: ContextId, value: &PagValue) -> Option<PagNodeId> {
        self.context_value_to_id.get(value).and_then(|by_cid| by_cid.get(&cid)).copied()
    }

    pub fn get_or_new_node_with(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: Option<u32>, data: PagNodeData) -> PagNodeId {
        if let Some(id) = self.has_ctx_node(cid, &value) {
            return id;
        }
        self.add_node_with(kind, Some(cid), value, stmt, data)
    }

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

    pub fn get_nodes_by_value(&self, value: &PagValue) -> Option<&IndexMap<ContextId, PagNodeId>> {
        self.context_value_to_id.get(value)
    }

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

    pub fn get_addr_edges(&self) -> Vec<usize> {
        self.stash_addr_edges.iter().copied().collect()
    }

    pub fn reset_addr_edges(&mut self) {
        self.stash_addr_edges.clear();
    }

    pub fn set_pt_for_node(&mut self, id: PagNodeId, pts: PtsData) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.set_point_to(pts);
        }
    }

    pub fn field_peers(&self, field_key: &str) -> Vec<PagNodeId> {
        self.fields_by_key.get(field_key).map(|nodes| nodes.iter().copied().collect()).unwrap_or_default()
    }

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

    pub fn get_or_clone_pag_func_node(&mut self, base_pt: PagNodeId) -> Option<PagNodeId> {
        let kind = self.get_node(base_pt)?.kind;
        if kind != PagNodeKind::Function {
            return None;
        }
        self.get_or_clone_node(base_pt, base_pt).ok()
    }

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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntraProceduralEdge {
    pub src: PagValue,
    pub dst: PagValue,
    pub src_kind: PagNodeKind,
    pub dst_kind: PagNodeKind,
    pub kind: PagEdgeKind,
    pub stmt: u32,
    pub src_is_static_field: bool,
    pub dst_is_static_field: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InterProceduralEdge {
    pub src: PagValue,
    pub dst: PagValue,
    pub kind: PagEdgeKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallSiteKey {
    pub caller: i32,
    pub callee: i32,
    pub stmt: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DynCallSiteKey {
    pub caller: i32,
    pub stmt: u32,
}

#[derive(Clone, Debug, Default)]
pub struct FuncPag {
    internal_edges: IndexSet<IntraProceduralEdge>,
    normal_call_sites: IndexSet<CallSiteKey>,
    dynamic_call_sites: IndexSet<DynCallSiteKey>,
    unknown_call_sites: IndexSet<CallSiteKey>,
}

impl FuncPag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_internal_edges(&self) -> &IndexSet<IntraProceduralEdge> {
        &self.internal_edges
    }

    pub fn add_normal_call_site(&mut self, call_site: CallSiteKey) {
        self.normal_call_sites.insert(call_site);
    }

    pub fn get_normal_call_sites(&self) -> &IndexSet<CallSiteKey> {
        &self.normal_call_sites
    }

    pub fn add_dynamic_call_site(&mut self, call_site: DynCallSiteKey) {
        self.dynamic_call_sites.insert(call_site);
    }

    pub fn get_dynamic_call_sites(&self) -> &IndexSet<DynCallSiteKey> {
        &self.dynamic_call_sites
    }

    pub fn add_unknown_call_site(&mut self, call_site: CallSiteKey) {
        self.unknown_call_sites.insert(call_site);
    }

    pub fn get_unknown_call_sites(&self) -> &IndexSet<CallSiteKey> {
        &self.unknown_call_sites
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_internal_edge(
        &mut self,
        src: PagValue,
        dst: PagValue,
        src_kind: PagNodeKind,
        dst_kind: PagNodeKind,
        kind: PagEdgeKind,
        stmt: u32,
        rhs_is_constant: bool,
        src_is_static_field: bool,
        dst_is_static_field: bool,
    ) -> bool {
        if rhs_is_constant {
            return false;
        }
        self.internal_edges.insert(IntraProceduralEdge {
            src,
            dst,
            src_kind,
            dst_kind,
            kind,
            stmt,
            src_is_static_field,
            dst_is_static_field,
        });
        true
    }
}

#[derive(Clone, Debug, Default)]
pub struct InterFuncPag {
    inter_func_edges: IndexSet<InterProceduralEdge>,
}

impl InterFuncPag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_inter_procedural_edges(&self) -> &IndexSet<InterProceduralEdge> {
        &self.inter_func_edges
    }

    pub fn add_to_inter_procedural_edge_set(&mut self, edge: InterProceduralEdge) {
        self.inter_func_edges.insert(edge);
    }
}

#[cfg(test)]
mod tests {
    use super::{FuncPag, InterProceduralEdge, Pag, PagEdgeKind, PagError, PagNodeKind, PagValue, classify_node_kind};
    use crate::graph::pta::pts_ds::PtsCollectionType;

    fn local(value_id: u32, name: &str) -> PagValue {
        PagValue::Local { value_id, name: name.to_string() }
    }

    #[test]
    fn node_ids_start_at_one_and_increase() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), Some(10));
        let second = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "b"), Some(11));
        assert_eq!(first, 1);
        assert_eq!(second, 2);
        assert_eq!(pag.node_count(), 2);
        assert_eq!(pag.get_node(first).map(|node| node.kind), Some(PagNodeKind::LocalVar));
    }

    #[test]
    fn classifies_nodes_like_the_typescript_handlers() {
        assert_eq!(classify_node_kind(&local(1, "cb"), true, false, false), PagNodeKind::Function);
        assert_eq!(classify_node_kind(&local(1, "globalThis"), false, true, false), PagNodeKind::GlobalThis);
        assert_eq!(classify_node_kind(&local(1, "x"), false, false, false), PagNodeKind::LocalVar);
        let field = PagValue::InstanceField {
            value_id: 2,
            base_value_id: 1,
            field_key: "obj.f".to_string(),
        };
        assert_eq!(classify_node_kind(&field, true, false, false), PagNodeKind::Function);
        assert_eq!(classify_node_kind(&field, false, false, false), PagNodeKind::RefVar);
        let array_ref = PagValue::ArrayRef { value_id: 3, base_value_id: 1 };
        assert_eq!(classify_node_kind(&array_ref, false, false, false), PagNodeKind::LocalVar);
    }

    #[test]
    fn edges_are_deduplicated_by_source_target_and_kind() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let src = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), Some(1));
        let dst = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "b"), Some(2));
        assert!(pag.add_edge(src, dst, PagEdgeKind::Copy, Some(3)));
        assert!(!pag.add_edge(src, dst, PagEdgeKind::Copy, Some(4)), "the same edge is not added twice");
        assert!(pag.add_edge(src, dst, PagEdgeKind::Write, Some(5)));
        assert_eq!(pag.edges().len(), 2);
        let source = pag.get_node(src).expect("source");
        assert_eq!(source.edges.copy_out.len(), 1);
        assert_eq!(source.edges.write_out.len(), 1);
        let target = pag.get_node(dst).expect("target");
        assert_eq!(target.edges.copy_in.len(), 1);
        assert_eq!(target.edges.write_in.len(), 1);
    }

    // The TypeScript `LoadPagEdge` constructor passes `PagEdgeKind.Copy`; the edge lands in the
    // load sets but is stored as a copy edge, which also drives the duplicate check.
    #[test]
    fn load_edges_are_stored_as_copy_edges() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let src = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
        let dst = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "b"), None);
        assert!(pag.add_edge(src, dst, PagEdgeKind::Load, None));
        assert!(!pag.add_edge(src, dst, PagEdgeKind::Copy, None), "a load edge blocks a copy edge for the same pair");
        assert_eq!(pag.edges()[0].kind, PagEdgeKind::Copy);
        assert_eq!(pag.get_node(src).expect("source").edges.load_out.len(), 1);
        assert_eq!(pag.get_node(dst).expect("target").edges.load_in.len(), 1);
    }

    #[test]
    fn heap_like_sources_contribute_address_edges() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 7 }, None);
        let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
        assert!(pag.add_edge(heap, local_node, PagEdgeKind::Copy, None));
        assert_eq!(pag.get_addr_edges().len(), 1);
        pag.reset_addr_edges();
        assert!(pag.get_addr_edges().is_empty());
        assert!(pag.add_edge(heap, local_node, PagEdgeKind::Address, None));
        assert_eq!(pag.get_addr_edges().len(), 1);
    }

    #[test]
    fn context_lookup_reuses_nodes_per_context() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let first = pag.get_or_new_node(0, PagNodeKind::LocalVar, local(1, "a"), None);
        let again = pag.get_or_new_node(0, PagNodeKind::LocalVar, local(1, "a"), None);
        let other_context = pag.get_or_new_node(3, PagNodeKind::LocalVar, local(1, "a"), None);
        assert_eq!(first, again);
        assert_ne!(first, other_context);
        assert_eq!(pag.node_count(), 2);
        assert!(pag.get_nodes_by_value(&local(1, "a")).map(|by_cid| by_cid.len()) == Some(2));
    }

    #[test]
    fn cloning_reuses_the_base_pt_and_refuses_double_clones() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let source = pag.add_node(PagNodeKind::RefVar, Some(0), local(1, "f"), Some(9));
        let first = pag.get_or_clone_node(source, 5).expect("clone");
        let again = pag.get_or_clone_node(source, 5).expect("clone reused");
        assert_eq!(first, again);
        let other_base = pag.get_or_clone_node(source, 6).expect("clone for another base");
        assert_ne!(first, other_base);
        let clone = pag.get_node(first).expect("clone node");
        assert_eq!(clone.cloned_from, Some(source));
        assert_eq!(clone.cid, Some(0));
        if let Some(node) = pag.get_node_mut(first) {
            node.base_pt = Some(5);
        }
        assert_eq!(pag.get_or_clone_node(first, 5), Err(PagError::ClonedNodeRecloned));
    }

    #[test]
    fn points_to_sets_follow_the_configured_backend() {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
        if let Some(node) = pag.get_node_mut(node) {
            node.add_point_to_element(7);
            node.add_point_to_element(3);
            assert_eq!(node.get_point_to().iter_items(), vec![7, 3]);
        }
        let mut bitvector = Pag::new(PtsCollectionType::BitVector);
        let node = bitvector.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
        if let Some(node) = bitvector.get_node_mut(node) {
            node.add_point_to_element(9);
            node.add_point_to_element(1);
            assert_eq!(node.get_point_to().iter_items(), vec![1, 9]);
        }
    }

    #[test]
    fn func_pag_skips_constant_assignments() {
        let mut func = FuncPag::new();
        let src = local(1, "a");
        let dst = local(2, "b");
        assert!(!func.add_internal_edge(src.clone(), dst.clone(), PagNodeKind::LocalVar, PagNodeKind::LocalVar, PagEdgeKind::Copy, 3, true, false, false));
        assert!(func.add_internal_edge(src, dst, PagNodeKind::LocalVar, PagNodeKind::LocalVar, PagEdgeKind::Copy, 3, false, false, false));
        assert_eq!(func.get_internal_edges().len(), 1);
        let call_site = super::CallSiteKey { caller: 1, callee: 2, stmt: 3 };
        func.add_normal_call_site(call_site);
        func.add_normal_call_site(call_site);
        assert_eq!(func.get_normal_call_sites().len(), 1);
        let mut inter = super::InterFuncPag::new();
        inter.add_to_inter_procedural_edge_set(InterProceduralEdge {
            src: local(1, "external"),
            dst: local(2, "local"),
            kind: PagEdgeKind::InterProceduralCopy,
        });
        assert_eq!(inter.get_inter_procedural_edges().len(), 1);
    }
}
