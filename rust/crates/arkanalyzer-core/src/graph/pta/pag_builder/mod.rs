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

mod build;
mod calls;
mod contexts;
mod edges;
mod model;
mod plugin_hooks;
mod ports;
mod stmt_graph;

use super::config::PtaAnalysisScale;
use super::context::ContextId;
use super::pag::ContainerNodeData;
use super::pag::DynCallSiteKey;
use super::pag::FuncNodeData;
use super::pag::FuncPag;
use super::pag::InterFuncPag;
use super::pag::Pag;
use super::pag::PagNodeData;
use super::pag::PagNodeId;
use super::pag::PagNodeKind;
use super::pag::PagValue;
use crate::graph::pta::pts_ds::PtsData;
use std::collections::HashMap;
use std::collections::HashSet;

pub use model::{
    AssignStmtInfo, AssignStmtShape, BindOverride, CSFuncID, CallArg, CallContext, CalleeInfo, DynCallSiteInfo, DynamicCallInput, ExternalScopeValue, FuncQuery, FuncStmt, GLOBAL_THIS_NAME,
    InvokeCallSite, PendingPluginCall, ReachabilityContext, ReturnValue, StaticCallSite, StmtOperand, UnknownDynamicCallInput,
};
pub use ports::{
    CallGraphQueries, CalleeResolver, ContextSelection, DynamicCallSink, EmptyCallGraphQueries, ExternalScopeResolver, PluginDispatch, StaticCalleeProvider, UnknownCalleeResolver,
    UnknownDynamicHandler, get_dynamic_callee, source_from_external_scope,
};
pub use stmt_graph::{get_edge_kind_for_assign_stmt, stmt_is_copy_kind, stmt_is_create_address_obj, stmt_is_read_kind, stmt_is_write_kind};

#[cfg(test)]
use crate::graph::pta::context::DUMMY_CID;
#[cfg(test)]
use crate::graph::pta::pag::{CallSiteKey, IntraProceduralEdge, PagError};
#[cfg(test)]
mod tests;

pub struct PagBuilder {
    pub(super) pag: Pag,
    pub(super) scale: PtaAnalysisScale,
    pub(super) func_pags: HashMap<u32, FuncPag>,
    pub(super) handled_func: HashSet<(i32, u32)>,
    pub(super) return_stmt_ids: HashSet<u32>,
    pub(super) num_total_function: usize,
    pub(super) num_dynamic_call: usize,
    pub(super) unresolved_call_stmts: Vec<u32>,
    pub(super) worklist: Vec<CSFuncID>,
    pub(super) sdk_return_value_ids: HashMap<(u32, i32), u32>,
    pub(super) next_synthetic_value_id: u32,
    pub(super) singleton_func_map: HashMap<u32, bool>,
    pub(super) unresolved_dyn_bases: Vec<DynCallSiteKey>,
    pub(super) func_handled_this_round: HashSet<u32>,
    pub(super) retrigger_nodes: indexmap::IndexSet<PagNodeId>,
    pub(super) inter_func_pags: HashMap<u32, InterFuncPag>,
    pub(super) external_scope_variable_map: HashMap<PagValue, Vec<PagValue>>,
    pub(super) updated_nodes_this_round: HashMap<PagNodeId, PtsData>,
    pub(super) plugin_selector: Option<Box<dyn ContextSelection>>,
    pub(super) container_classes: HashMap<u32, String>,
    pub(super) function_method_ids: HashMap<u32, u32>,
    pub(super) pending_plugin_calls: Vec<PendingPluginCall>,
    pub(super) arrow_function_object_map: HashMap<String, PagNodeId>,
}

pub fn real_this_local(input: &PagValue, method_this_local: Option<&PagValue>) -> PagValue {
    match input {
        PagValue::Local { name, .. } if name == "this" => method_this_local.cloned().unwrap_or_else(|| input.clone()),
        _ => input.clone(),
    }
}

impl PagBuilder {
    pub fn new(pag: Pag, scale: PtaAnalysisScale) -> Self {
        Self {
            pag,
            scale,
            func_pags: HashMap::new(),
            handled_func: HashSet::new(),
            return_stmt_ids: HashSet::new(),
            num_total_function: 0,
            num_dynamic_call: 0,
            unresolved_call_stmts: Vec::new(),
            worklist: Vec::new(),
            sdk_return_value_ids: HashMap::new(),
            next_synthetic_value_id: 1_000_000_000,
            singleton_func_map: HashMap::new(),
            unresolved_dyn_bases: Vec::new(),
            func_handled_this_round: HashSet::new(),
            retrigger_nodes: indexmap::IndexSet::new(),
            inter_func_pags: HashMap::new(),
            external_scope_variable_map: HashMap::new(),
            updated_nodes_this_round: HashMap::new(),
            plugin_selector: None,
            container_classes: HashMap::new(),
            function_method_ids: HashMap::new(),
            pending_plugin_calls: Vec::new(),
            arrow_function_object_map: HashMap::new(),
        }
    }

    pub fn take_pag(&mut self) -> Pag {
        std::mem::take(self.pag_mut())
    }

    pub fn export_variable_map_snapshot(&self) -> HashMap<PagValue, Vec<PagValue>> {
        self.external_scope_variable_map.clone()
    }

    pub fn pag(&self) -> &Pag {
        &self.pag
    }

    pub fn pag_mut(&mut self) -> &mut Pag {
        &mut self.pag
    }

    pub fn scale(&self) -> PtaAnalysisScale {
        self.scale
    }

    pub fn func_pag(&self, func_id: u32) -> Option<&FuncPag> {
        self.func_pags.get(&func_id)
    }

    pub fn num_total_function(&self) -> usize {
        self.num_total_function
    }

    pub fn num_dynamic_call(&self) -> usize {
        self.num_dynamic_call
    }

    pub fn unresolved_call_stmts(&self) -> &[u32] {
        &self.unresolved_call_stmts
    }

    pub fn worklist(&self) -> &[CSFuncID] {
        &self.worklist
    }

    pub fn pop_worklist(&mut self) -> Option<CSFuncID> {
        if self.worklist.is_empty() { None } else { Some(self.worklist.remove(0)) }
    }

    pub fn record_this_ref_node(&mut self, callee_cid: ContextId, this_ref: &PagValue) -> PagNodeId {
        self.pag.get_or_new_node(callee_cid, PagNodeKind::ThisRef, this_ref.clone(), None)
    }

    #[doc(alias = "setFunctionMethodIDs")]
    pub fn set_function_method_ids(&mut self, function_method_ids: HashMap<u32, u32>) {
        self.function_method_ids = function_method_ids;
    }

    #[doc(alias = "setContainerClasses")]
    pub fn set_container_classes(&mut self, container_classes: HashMap<u32, String>) {
        self.container_classes = container_classes;
    }

    /// Function-kind nodes can be created by call/return edges before `node_for_value` sees
    /// them; backfill their method signature so dynamic-call dispatch can resolve them.
    pub fn attach_function_method_ids(&mut self) -> usize {
        let ids: Vec<PagNodeId> = self.pag.nodes().filter(|node| node.kind == PagNodeKind::Function).map(|node| node.id).collect();
        let mut updated = 0;
        for id in ids {
            let Some(value_id) = self.pag.get_node(id).and_then(|node| node.value.value_id()) else {
                continue;
            };
            let Some(method_sig_id) = self.function_method_ids.get(&value_id).copied() else {
                continue;
            };
            if let Some(node) = self.pag.get_node_mut(id)
                && Self::backfill_func_method_sig(node, method_sig_id)
            {
                updated += 1;
            }
        }
        updated
    }

    pub fn node_for_value(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: Option<u32>) -> PagNodeId {
        if kind == PagNodeKind::Function
            && let Some(method_sig_id) = value.value_id().and_then(|id| self.function_method_ids.get(&id).copied())
        {
            let data = PagNodeData::Func(FuncNodeData {
                method_sig_id: Some(method_sig_id as i32),
                ..FuncNodeData::default()
            });
            let id = self.pag.get_or_new_node_with(cid, kind, value, stmt, data);
            if let Some(node) = self.pag.get_node_mut(id) {
                Self::backfill_func_method_sig(node, method_sig_id);
            }
            return id;
        }
        if kind == PagNodeKind::HeapObj {
            if let Some(class_name) = value.value_id().and_then(|id| self.container_classes.get(&id).cloned()) {
                let data = PagNodeData::Container(ContainerNodeData { class_name, element_node: None });
                return self.pag.get_or_new_node_with(cid, kind, value, stmt, data);
            }
        }
        self.pag.get_or_new_node(cid, kind, value, stmt)
    }

    fn backfill_func_method_sig(node: &mut crate::graph::pta::pag::PagNode, method_sig_id: u32) -> bool {
        let PagNodeData::Func(func) = &mut node.data else {
            return false;
        };
        if func.method_sig_id.is_some() {
            return false;
        }
        func.method_sig_id = Some(method_sig_id as i32);
        true
    }

    pub fn retrigger_nodes(&self) -> impl Iterator<Item = PagNodeId> + '_ {
        self.retrigger_nodes.iter().copied()
    }

    pub fn take_retrigger_nodes(&mut self) -> Vec<PagNodeId> {
        self.retrigger_nodes.iter().copied().collect()
    }

    pub fn inter_func_pag(&self, func_id: u32) -> Option<&InterFuncPag> {
        self.inter_func_pags.get(&func_id)
    }

    #[doc(alias = "getExportVariableMap")]
    pub fn get_export_variable_map(&self, src: &PagValue) -> &[PagValue] {
        self.external_scope_variable_map.get(src).map(|values| values.as_slice()).unwrap_or(&[])
    }

    pub fn add_export_variable_map(&mut self, src: &PagValue, dst: &PagValue) {
        let exported = self.external_scope_variable_map.entry(src.clone()).or_default();
        if !exported.contains(dst) {
            exported.push(dst.clone());
        }
    }

    pub fn add_updated_node(&mut self, node: PagNodeId, diff: &PtsData) {
        let updated = self.updated_nodes_this_round.entry(node).or_default();
        updated.union_with(diff);
    }

    #[doc(alias = "getUpdatedNodes")]
    pub fn get_updated_nodes(&self) -> &HashMap<PagNodeId, PtsData> {
        &self.updated_nodes_this_round
    }

    pub fn reset_updated_nodes(&mut self) {
        self.updated_nodes_this_round.clear();
    }

    pub fn unresolved_dyn_bases(&self) -> &[DynCallSiteKey] {
        &self.unresolved_dyn_bases
    }

    pub fn add_to_func_handled_list_this_round(&mut self, func_id: u32) {
        self.func_handled_this_round.insert(func_id);
    }

    pub fn clear_func_handled_this_round(&mut self) {
        self.func_handled_this_round.clear();
    }

    pub fn func_handled_this_round(&self) -> &HashSet<u32> {
        &self.func_handled_this_round
    }

    pub fn handled_count(&self) -> usize {
        self.handled_func.len()
    }

    pub fn handled_funcs(&self) -> Vec<(ContextId, u32)> {
        self.handled_func.iter().copied().collect()
    }

    pub fn mark_return_stmt(&mut self, stmt: u32) {
        self.return_stmt_ids.insert(stmt);
    }

    pub fn inter_func_pag_ids(&self) -> Vec<u32> {
        self.inter_func_pags.keys().copied().collect()
    }

    #[doc(alias = "setPag")]
    pub fn set_pag(&mut self, pag: Pag) {
        self.pag = pag;
    }
}
