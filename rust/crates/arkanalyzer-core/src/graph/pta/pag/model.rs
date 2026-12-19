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

use super::edges::CallSiteKey;
use super::edges::DynCallSiteKey;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pts_ds::PtsCollectionType;
use crate::graph::pta::pts_ds::PtsData;
use crate::graph::pta::pts_ds::PtsIdx;
use crate::graph::pta::utils::BuiltApiType;
use indexmap::IndexMap;
use indexmap::IndexSet;
use std::fmt;

pub type PagNodeId = usize;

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
    SyntheticNewExpr { value_id: u32, type_name: String },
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
            | PagValue::SyntheticNewExpr { value_id, .. }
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
    pub(super) point_to: PtsData,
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

    #[doc(alias = "getPointTo")]
    pub fn get_point_to(&self) -> &PtsData {
        &self.point_to
    }

    pub fn add_point_to_element(&mut self, node: PagNodeId) {
        self.point_to.insert(node as PtsIdx);
    }

    #[doc(alias = "setPointTo")]
    pub fn set_point_to(&mut self, pts: PtsData) {
        self.point_to = pts;
    }

    #[doc(alias = "hasOutgoingCopyEdge")]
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

    #[doc(alias = "getFieldNode")]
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
