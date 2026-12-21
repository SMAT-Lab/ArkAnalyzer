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

use super::PagBuilder;
use super::model::CSFuncID;
use super::model::CallArg;
use super::model::CallContext;
use super::model::CalleeInfo;
use super::model::DynamicCallInput;
use super::model::ExternalScopeValue;
use super::model::FuncQuery;
use super::model::ReachabilityContext;
use super::model::ReturnValue;
use super::model::StaticCallSite;
use super::ports::CallGraphQueries;
use super::ports::CalleeResolver;
use super::ports::ContextSelection;
use super::ports::DynamicCallSink;
use super::ports::ExternalScopeResolver;
use super::ports::PluginDispatch;
use super::ports::StaticCalleeProvider;
use super::ports::get_dynamic_callee;
use super::ports::source_from_external_scope;
use crate::graph::pta::config::PtaAnalysisScale;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::context::EMPTY_ID;
use crate::graph::pta::pag::InterProceduralEdge;
use crate::graph::pta::pag::IntraProceduralEdge;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagError;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag::classify_node_kind;

impl PagBuilder {
    /// Mirrors `handleValueFromExternalScope`: values without a declaring statement (and not
    /// `this`) are resolved through the default method or the export table, then connected with an
    /// inter-procedural copy edge; field refs recurse on their base with the field as origin.
    pub fn handle_value_from_external_scope(
        &mut self,
        value: &ExternalScopeValue,
        func_id: u32,
        origin: Option<&PagValue>,
        resolver: &dyn ExternalScopeResolver,
        func_query: &FuncQuery<'_>,
        call_ctx: &mut CallContext<'_>,
    ) {
        match value {
            ExternalScopeValue::Local {
                value,
                has_declaring_stmt,
                is_this,
                has_type,
            } => {
                if *has_declaring_stmt || *is_this || !*has_type {
                    return;
                }
                if let Some(src) = source_from_external_scope(resolver, value, func_id) {
                    self.add_inter_func_edge(src, origin.unwrap_or(value), func_id, func_query, call_ctx);
                }
            }
            ExternalScopeValue::InstanceField { field, base } => {
                self.handle_value_from_external_scope(base, func_id, Some(field), resolver, func_query, call_ctx);
            }
        }
    }

    /// Mirrors `addInterFuncEdge`: records the inter-procedural copy edge (or the export-base use
    /// for field destinations) and queues the function that declares the source local.
    pub fn add_inter_func_edge(&mut self, src: PagValue, dst: &PagValue, func_id: u32, func_query: &FuncQuery<'_>, call_ctx: &mut CallContext<'_>) {
        let entry = self.inter_func_pags.entry(func_id).or_default();
        match dst {
            PagValue::Local { .. } => {
                entry.add_to_inter_procedural_edge_set(InterProceduralEdge {
                    src: src.clone(),
                    dst: dst.clone(),
                    kind: PagEdgeKind::InterProceduralCopy,
                });
                self.add_export_variable_map(&src, dst);
            }
            PagValue::InstanceField { base_value_id, .. } => {
                let base = PagValue::Local {
                    value_id: *base_value_id,
                    name: String::new(),
                };
                self.add_export_variable_map(&src, &base);
            }
            _ => {}
        }
        if let Some(src_func_id) = (func_query.src_func_of)(&src) {
            let cid = call_ctx.ctx.empty_context(func_id);
            self.build_func_pag_and_add_to_worklist(CSFuncID::new(cid, src_func_id), &(func_query.stmts_for)(src_func_id), call_ctx.queries, false, &[]);
        }
    }

    /// Mirrors `addEdgesFromInterFuncPag`: every existing node of the exported local reaches the
    /// destination node in `cid`, and each source node is retriggered.
    pub fn add_edges_from_inter_func_pag(&mut self, func_id: u32, cid: ContextId) -> bool {
        let Some(inter) = self.inter_func_pags.get(&func_id) else {
            return false;
        };
        if inter.get_inter_procedural_edges().is_empty() {
            return false;
        }
        let edges: Vec<InterProceduralEdge> = inter.get_inter_procedural_edges().iter().cloned().collect();
        for edge in edges {
            let dst_kind = classify_node_kind(&edge.dst, false, false, false);
            let dst_node = self.pag.get_or_new_node(cid, dst_kind, edge.dst.clone(), None);
            let Some(by_cid) = self.pag.get_nodes_by_value(&edge.src) else {
                continue;
            };
            let nodes: Vec<PagNodeId> = by_cid.values().copied().collect();
            for node in nodes {
                self.pag.add_edge(node, dst_node, edge.kind, None);
                self.retrigger_nodes.insert(node);
            }
        }
        true
    }

    /// Mirrors `setupArrowFunctionThis`: arrow functions (`%AM` in the name) take their `this`
    /// from the outer function's `this` node in the context where the arrow object was created.
    pub fn setup_arrow_function_this(&mut self, func_name: &str, cid: ContextId, arrow_func_this_ref: &PagValue, arrow_func_obj_node: Option<PagNodeId>, outer_this_node: Option<PagNodeId>) -> bool {
        if !func_name.contains("%AM") {
            return false;
        }
        let this_ref_node = self.record_this_ref_node(cid, arrow_func_this_ref);
        if let Some(obj_node) = arrow_func_obj_node {
            self.set_function_this_pt(obj_node, this_ref_node);
        }
        let Some(outer) = outer_this_node else {
            return false;
        };
        if self.pag.add_edge(outer, this_ref_node, PagEdgeKind::This, None) {
            self.retrigger_nodes.insert(outer);
            return true;
        }
        false
    }

    fn set_function_this_pt(&mut self, node_id: PagNodeId, this_ref_node: PagNodeId) {
        let Some(node) = self.pag.get_node_mut(node_id) else {
            return;
        };
        if let PagNodeData::Func(func) = &mut node.data {
            func.this_pt = Some(this_ref_node);
        }
    }

    pub fn arrow_function_object_node(&self, name: &str) -> Option<PagNodeId> {
        self.arrow_function_object_map.get(name).copied()
    }

    pub fn find_this_node_for_method(&self, this_local: &PagValue, context: Option<ContextId>) -> Option<PagNodeId> {
        let by_cid = self.pag.get_nodes_by_value(this_local)?;
        match context {
            Some(cid) => by_cid.get(&cid).copied(),
            None => by_cid.values().next().copied(),
        }
    }

    pub fn add_this_ref_call_edge(&mut self, caller_cid: ContextId, base: &PagValue, fallback_base: Option<&PagValue>, callee_cid: ContextId, this_ref: &PagValue) -> Result<PagNodeId, PagError> {
        let this_ref_node = self.record_this_ref_node(callee_cid, this_ref);
        let mut src = self.pag.has_ctx_node(caller_cid, base);
        if src.is_none() {
            if let Some(fallback) = fallback_base {
                src = self.pag.has_ctx_node(caller_cid, fallback);
            }
        }
        let src = src.ok_or(PagError::MissingThisBase)?;
        self.pag.add_edge(src, this_ref_node, PagEdgeKind::This, None);
        Ok(src)
    }

    /// Mirrors `addSDKMethodReturnPagEdge`: class-typed SDK returns get a cached fake heap object
    /// per `(callee, callee_cid)` so every use in the same context points at the same node.
    pub fn add_sdk_method_return_pag_edge(
        &mut self,
        callee_func_id: u32,
        caller_cid: ContextId,
        callee_cid: ContextId,
        call_stmt: u32,
        call_stmt_left: Option<&(PagValue, PagNodeKind)>,
        return_is_class_type: bool,
    ) -> Vec<PagNodeId> {
        let Some((left, left_kind)) = call_stmt_left else {
            return Vec::new();
        };
        if !return_is_class_type {
            return Vec::new();
        }
        let key = (callee_func_id, callee_cid);
        let value_id = match self.sdk_return_value_ids.get(&key) {
            Some(value_id) => *value_id,
            None => {
                let value_id = self.next_synthetic_value_id;
                self.next_synthetic_value_id = self.next_synthetic_value_id.wrapping_add(1);
                self.sdk_return_value_ids.insert(key, value_id);
                value_id
            }
        };
        let new_expr = PagValue::NewExpr { value_id };
        let src = self.pag.get_or_new_node(callee_cid, PagNodeKind::HeapObj, new_expr, Some(call_stmt));
        let dst = self.pag.get_or_new_node(caller_cid, *left_kind, left.clone(), Some(call_stmt));
        self.pag.add_edge(src, dst, PagEdgeKind::Address, Some(call_stmt));
        vec![src]
    }

    /// Mirrors `addReachable`-driven dynamic dispatch: for every resolved callee the call graph
    /// gets a dynamic edge, circular callees stop the walk, method-level analysis only adds the
    /// SDK return edge, plugins may take over, and the normal path adds parameter/return/this edges.
    pub fn add_dynamic_call_edge(
        &mut self,
        input: &DynamicCallInput,
        resolver: &dyn CalleeResolver,
        sink: &mut dyn DynamicCallSink,
        provider: &dyn StaticCalleeProvider,
        call_ctx: &mut CallContext<'_>,
        plugins: Option<&mut dyn PluginDispatch>,
    ) -> Vec<PagNodeId> {
        let mut src_nodes: Vec<PagNodeId> = Vec::new();
        let Some(pt_node) = self.pag.get_node(input.base_pt).cloned() else {
            return src_nodes;
        };
        let callees = get_dynamic_callee(resolver, &pt_node, &input.method_name, input.invoke_signature, &input.key);
        let mut plugins = plugins;
        for callee_func_id in callees {
            sink.add_call_edge(input.caller_func_id, callee_func_id, input.call.call_stmt);
            if sink.detect_reachable(callee_func_id, input.caller_func_id) {
                return src_nodes;
            }
            let Some(callee) = provider.callee_info(callee_func_id) else {
                continue;
            };
            if self.scale == PtaAnalysisScale::MethodLevel {
                let callee_cid = call_ctx.ctx.select_context(input.caller_cid, input.call.call_stmt, callee_func_id, input.base_pt as i32);
                src_nodes.extend(self.add_sdk_method_return_pag_edge(
                    callee_func_id,
                    input.caller_cid,
                    callee_cid,
                    input.call.call_stmt,
                    input.call.call_stmt_left.as_ref(),
                    callee.return_is_class_type,
                ));
                continue;
            }
            let handled = plugins
                .as_deref_mut()
                .and_then(|dispatcher| dispatcher.process_call_site(callee_func_id, input.caller_cid, input.base_pt));
            if let Some(handled) = handled {
                src_nodes.extend(handled);
                continue;
            }
            let callee_cid = call_ctx.ctx.select_context(input.caller_cid, input.call.call_stmt, callee_func_id, input.base_pt as i32);
            src_nodes.extend(self.add_static_pag_call_edge(&callee, &input.call, input.caller_cid, Some(callee_cid), call_ctx.ctx, call_ctx.queries));
            if callee.is_sdk {
                continue;
            }
            if let Some(node) = self.add_dynamic_this_ref_edge(input, callee_cid) {
                src_nodes.push(node);
            }
        }
        src_nodes
    }

    fn add_dynamic_this_ref_edge(&mut self, input: &DynamicCallInput, callee_cid: ContextId) -> Option<PagNodeId> {
        let (Some(base), Some(this_ref)) = (&input.this_base, &input.this_ref) else {
            return None;
        };
        self.add_this_ref_call_edge(input.caller_cid, base, input.this_fallback.as_ref(), callee_cid, this_ref).ok()
    }

    /// Mirrors `addStaticPagCallEdge`: select the callee context, queue the callee's FuncPag,
    /// then connect arguments to parameters and returns to the call statement's left operand.
    /// SDK callees and callees without a CFG return no source nodes before any edge is built.
    pub fn add_static_pag_call_edge(
        &mut self,
        callee: &CalleeInfo,
        call: &StaticCallSite,
        caller_cid: ContextId,
        callee_cid: Option<ContextId>,
        ctx: &mut dyn ContextSelection,
        queries: &dyn CallGraphQueries,
    ) -> Vec<PagNodeId> {
        let mut src_nodes: Vec<PagNodeId> = Vec::new();
        let selected_cid = callee_cid.unwrap_or_else(|| ctx.select_context(caller_cid, call.call_stmt, callee.func_id, EMPTY_ID));
        if callee.is_sdk || !callee.has_cfg {
            return src_nodes;
        }
        let mut caller_cid = caller_cid;
        let (real_args, offset) = match &call.bind {
            Some(bind) => {
                caller_cid = bind.origin_cid;
                (bind.args.as_slice(), bind.offset)
            }
            None => (call.args.as_slice(), 0),
        };
        let callee_cs = self.build_func_pag_and_add_to_worklist(
            CSFuncID::new(selected_cid, callee.func_id),
            &callee.statements,
            queries,
            callee.is_static,
            &callee.returns.iter().map(|ret| ret.value.clone()).collect::<Vec<_>>(),
        );
        let callee_cid = callee_cs.cid;
        src_nodes.extend(self.add_call_param_pag_edge(&callee.params, real_args, caller_cid, callee_cid, offset, call.call_stmt));
        src_nodes.extend(self.add_call_return_pag_edge(&callee.returns, call.call_stmt_left.as_ref(), caller_cid, callee_cid, call.call_stmt));
        if let (Some(base), Some(this_ref)) = (&call.base, &call.this_ref) {
            let base_node = self.node_for_value(caller_cid, classify_node_kind(base, false, false, false), base.clone(), Some(call.call_stmt));
            let this_node = self.node_for_value(callee_cid, PagNodeKind::ThisRef, this_ref.clone(), Some(call.call_stmt));
            self.pag.add_edge(base_node, this_node, PagEdgeKind::This, Some(call.call_stmt));
        }
        src_nodes
    }

    /// Mirrors `addCallParamPagEdge`: every argument gets a copy edge into the matching
    /// callee parameter node. The loop stops at the first missing parameter, exactly like the
    /// TypeScript `return` inside the loop.
    pub fn add_call_param_pag_edge(&mut self, params: &[PagValue], args: &[CallArg], caller_cid: i32, callee_cid: i32, offset: usize, call_stmt: u32) -> Vec<PagNodeId> {
        let mut created: Vec<PagNodeId> = Vec::new();
        for (index, arg) in args.iter().enumerate().skip(offset) {
            let Some(param) = params.get(index - offset) else {
                break;
            };
            if arg.is_constant || arg.is_expression {
                continue;
            }
            let src = self.pag.get_or_new_node(caller_cid, arg.kind, arg.value.clone(), Some(call_stmt));
            let dst = self.pag.get_or_new_node(callee_cid, PagNodeKind::Param, param.clone(), Some(call_stmt));
            self.pag.add_edge(src, dst, PagEdgeKind::Copy, Some(call_stmt));
            created.push(src);
        }
        created
    }

    /// Mirrors `addCallReturnPagEdge`: every local returned by the callee reaches the call
    /// statement's left operand through a copy edge. Constants and expressions are skipped.
    pub fn add_call_return_pag_edge(&mut self, returns: &[ReturnValue], call_stmt_left: Option<&(PagValue, PagNodeKind)>, caller_cid: i32, callee_cid: i32, call_stmt: u32) -> Vec<PagNodeId> {
        let Some((left_value, left_kind)) = call_stmt_left else {
            return Vec::new();
        };
        for ret in returns {
            if ret.is_constant || ret.is_expression {
                continue;
            }
            let src = self.pag.get_or_new_node(callee_cid, ret.kind, ret.value.clone(), Some(ret.stmt));
            let dst = self.pag.get_or_new_node(caller_cid, *left_kind, left_value.clone(), Some(call_stmt));
            self.pag.add_edge(src, dst, PagEdgeKind::Copy, Some(ret.stmt));
        }
        Vec::new()
    }

    pub fn add_closure_edges(&mut self, func_id: u32, cid: i32, reach: &mut ReachabilityContext<'_>) {
        let Some(closure_of) = reach.closures else {
            return;
        };
        let edges: Vec<IntraProceduralEdge> = self
            .func_pags
            .get(&func_id)
            .map(|func_pag| func_pag.get_internal_edges().iter().filter(|edge| matches!(edge.src, PagValue::ClosureField { .. })).cloned().collect())
            .unwrap_or_default();
        for edge in edges {
            let dst = self.node_for_value(cid, edge.dst_kind, edge.dst.clone(), Some(edge.stmt));
            self.add_closure_value_edges(&edge.src, dst, edge.kind, edge.stmt, closure_of);
        }
    }

    fn add_closure_value_edges(&mut self, src: &PagValue, dst: PagNodeId, kind: PagEdgeKind, stmt: u32, closure_of: &dyn Fn(&PagValue) -> Vec<u32>) {
        for value_id in closure_of(src) {
            for node in self.pag.nodes_by_value_id(value_id) {
                self.pag.add_edge(node, dst, kind, Some(stmt));
                self.retrigger_nodes.insert(node);
            }
        }
    }
}
