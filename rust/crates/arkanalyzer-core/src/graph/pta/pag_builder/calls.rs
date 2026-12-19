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
use super::model::CallContext;
use super::model::DynCallSiteInfo;
use super::model::InvokeCallSite;
use super::model::PendingPluginCall;
use super::model::ReachabilityContext;
use super::model::StaticCallSite;
use super::model::UnknownDynamicCallInput;
use super::ports::CallGraphQueries;
use super::ports::DynamicCallSink;
use super::ports::StaticCalleeProvider;
use super::ports::UnknownCalleeResolver;
use super::ports::UnknownDynamicHandler;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::context::EMPTY_ID;
use crate::graph::pta::pag::CallSiteKey;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::FuncPag;
use crate::graph::pta::pag::IntraProceduralEdge;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagError;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::utils::BuiltApiType;
use std::collections::HashMap;
use std::collections::HashSet;

fn is_value_connected(edges: &[&IntraProceduralEdge], left_nodes: &[PagValue], target_nodes: &[PagValue]) -> bool {
    let mut graph: HashMap<PagValue, Vec<PagValue>> = HashMap::new();
    let mut static_values: std::collections::HashSet<PagValue> = std::collections::HashSet::new();
    let mut has_static_field = false;
    for edge in edges {
        graph.entry(edge.dst.clone()).or_default();
        graph.entry(edge.src.clone()).or_default();
        if edge.src_is_static_field {
            static_values.insert(edge.src.clone());
            has_static_field = true;
        }
        if edge.dst_is_static_field {
            static_values.insert(edge.dst.clone());
            has_static_field = true;
        }
        graph.entry(edge.src.clone()).or_default().push(edge.dst.clone());
    }
    if !has_static_field {
        return false;
    }
    // The TypeScript version keeps `meetStaticField` at false and breaks after the first heap
    // object, so only the first left node is ever tried for each target.
    let Some(left) = left_nodes.first() else {
        return false;
    };
    for target in target_nodes {
        let mut visited: std::collections::HashSet<PagValue> = std::collections::HashSet::new();
        if func_pag_dfs(&graph, &static_values, &mut visited, left, target, false) {
            return true;
        }
    }
    false
}

fn func_pag_dfs(
    graph: &HashMap<PagValue, Vec<PagValue>>,
    static_values: &std::collections::HashSet<PagValue>,
    visited: &mut std::collections::HashSet<PagValue>,
    current: &PagValue,
    target: &PagValue,
    static_field_found: bool,
) -> bool {
    if current == target {
        return static_field_found;
    }
    visited.insert(current.clone());
    let Some(neighbors) = graph.get(current) else {
        return false;
    };
    for neighbor in neighbors {
        if visited.contains(neighbor) {
            continue;
        }
        let mut next_found = static_field_found;
        if static_values.contains(neighbor) {
            next_found = true;
        }
        if func_pag_dfs(graph, static_values, visited, neighbor, target, next_found) {
            return true;
        }
    }
    false
}

impl PagBuilder {
    /// Mirrors `addUnknownCallSite`: every unknown call site is attached to the local node named
    /// after the callee. The TypeScript version throws when the callee method is missing.
    pub fn add_unknown_call_site(&mut self, func_id: u32, method_exists: bool, base_by_call_site: &dyn Fn(&CallSiteKey) -> Option<PagValue>) -> Result<usize, PagError> {
        if !method_exists {
            return Err(PagError::MissingMethod(func_id));
        }
        let sites: Vec<CallSiteKey> = self
            .func_pags
            .get(&func_id)
            .map(|func_pag| func_pag.get_unknown_call_sites().iter().copied().collect())
            .unwrap_or_default();
        let mut attached = 0;
        for site in sites {
            attached += self.attach_unknown_call_site(site, base_by_call_site);
        }
        Ok(attached)
    }

    fn attach_unknown_call_site(&mut self, site: CallSiteKey, base_by_call_site: &dyn Fn(&CallSiteKey) -> Option<PagValue>) -> usize {
        let Some(base) = base_by_call_site(&site) else {
            return 0;
        };
        let Some(by_cid) = self.pag.get_nodes_by_value(&base) else {
            return 0;
        };
        let node_ids: Vec<PagNodeId> = by_cid.values().copied().collect();
        let mut attached = 0;
        for node_id in node_ids {
            if self.attach_unknown_call_site_to_node(node_id, site) {
                attached += 1;
            }
        }
        attached
    }

    fn attach_unknown_call_site_to_node(&mut self, node_id: PagNodeId, site: CallSiteKey) -> bool {
        let Some(node) = self.pag.get_node_mut(node_id) else {
            return false;
        };
        if node.kind != PagNodeKind::LocalVar {
            return false;
        }
        let PagNodeData::Local(local) = &mut node.data else {
            return false;
        };
        local.related_unknown_call_sites.insert(site);
        true
    }

    /// Mirrors `handleUnkownDynamicCall`: the invoke signature wins, otherwise every function-typed
    /// argument contributes a callee. Each callee gets a dynamic call-graph edge; unreachable ones
    /// are cloned into a static call site and lowered through `add_static_pag_call_edge`.
    pub fn handle_unknown_dynamic_call(
        &mut self,
        input: &UnknownDynamicCallInput,
        resolver: &dyn UnknownCalleeResolver,
        sink: &mut dyn DynamicCallSink,
        clone_call_site: &dyn Fn(&DynCallSiteKey, u32) -> StaticCallSite,
        provider: &dyn StaticCalleeProvider,
        call_ctx: &mut CallContext<'_>,
    ) -> Vec<PagNodeId> {
        let mut src_nodes: Vec<PagNodeId> = Vec::new();
        let callees = match resolver.method_by_invoke_signature(input.invoke_signature) {
            Some(callee) => vec![callee],
            None => resolver.function_typed_arg_methods(&input.key),
        };
        for callee_func_id in callees {
            sink.add_call_edge(input.caller_func_id, callee_func_id, input.key.stmt);
            if sink.detect_reachable(callee_func_id, input.caller_func_id) {
                continue;
            }
            let Some(callee) = provider.callee_info(callee_func_id) else {
                continue;
            };
            let static_call = clone_call_site(&input.key, callee_func_id);
            let callee_cid = call_ctx.ctx.select_context(input.caller_cid, static_call.call_stmt, callee_func_id, EMPTY_ID);
            src_nodes.extend(self.add_static_pag_call_edge(&callee, &static_call, input.caller_cid, Some(callee_cid), call_ctx.ctx, call_ctx.queries));
        }
        src_nodes
    }

    /// Mirrors `handleUnprocessedCallSites`: dynamic call sites of the functions handled this round
    /// that are not in `processed` are re-analyzed for every base context.
    pub fn handle_unprocessed_call_sites(
        &mut self,
        processed: &HashSet<DynCallSiteKey>,
        base_of: &dyn Fn(&DynCallSiteKey) -> Option<PagValue>,
        real_this: &dyn Fn(&PagValue, i32) -> PagValue,
        handler: &mut dyn UnknownDynamicHandler,
    ) -> Vec<PagNodeId> {
        let mut pending: Vec<(DynCallSiteKey, ContextId)> = Vec::new();
        for func_id in self.func_handled_this_round.iter().copied().collect::<Vec<_>>() {
            let Some(func_pag) = self.func_pags.get(&func_id) else {
                continue;
            };
            for site in func_pag.get_dynamic_call_sites().iter().copied().collect::<Vec<_>>() {
                self.collect_pending_dynamic_sites(site, processed, base_of, real_this, &mut pending);
            }
        }
        let mut nodes = Vec::new();
        for (site, cid) in pending {
            nodes.extend(handler.handle_unknown_dynamic_call(self, &site, cid));
        }
        nodes
    }

    fn collect_pending_dynamic_sites(
        &self,
        site: DynCallSiteKey,
        processed: &HashSet<DynCallSiteKey>,
        base_of: &dyn Fn(&DynCallSiteKey) -> Option<PagValue>,
        real_this: &dyn Fn(&PagValue, i32) -> PagValue,
        pending: &mut Vec<(DynCallSiteKey, ContextId)>,
    ) {
        if processed.contains(&site) {
            return;
        }
        let Some(base) = base_of(&site) else {
            return;
        };
        let base = real_this(&base, site.caller);
        let Some(by_cid) = self.pag.get_nodes_by_value(&base) else {
            return;
        };
        for cid in by_cid.keys().copied().collect::<Vec<_>>() {
            pending.push((site, cid));
        }
    }

    /// Mirrors `addDynamicCallSite`: attaches every dynamic call site to the local nodes of its
    /// base value, then materializes the call statement's left operand node.
    pub fn add_dynamic_call_site(&mut self, sites: &[DynCallSiteInfo], cid: ContextId, external_base: Option<&PagValue>) -> usize {
        let mut attached = 0;
        for site in sites {
            attached += self.add_one_dynamic_call_site(site, cid, external_base);
        }
        attached
    }

    fn add_one_dynamic_call_site(&mut self, site: &DynCallSiteInfo, cid: ContextId, external_base: Option<&PagValue>) -> usize {
        let Some(base) = &site.base else {
            // A pointer invoke through a field reference is skipped by the TypeScript version.
            return 0;
        };
        let base_nodes = self
            .pag
            .get_nodes_by_value(base)
            .or_else(|| external_base.and_then(|external| self.pag.get_nodes_by_value(external)))
            .map(|by_cid| by_cid.values().copied().collect::<Vec<_>>());
        let Some(nodes) = base_nodes else {
            self.unresolved_dyn_bases.push(site.key);
            return 0;
        };
        let mut attached = 0;
        for node_id in nodes {
            if self.attach_dynamic_call_site_to_node(node_id, site.key) {
                attached += 1;
            }
        }
        if let Some((left, left_kind)) = &site.left {
            self.pag.get_or_new_node(cid, *left_kind, left.clone(), Some(site.key.stmt));
        }
        attached
    }

    fn attach_dynamic_call_site_to_node(&mut self, node_id: PagNodeId, key: DynCallSiteKey) -> bool {
        let Some(node) = self.pag.get_node_mut(node_id) else {
            return false;
        };
        if node.kind != PagNodeKind::LocalVar {
            return false;
        }
        let PagNodeData::Local(local) = &mut node.data else {
            return false;
        };
        local.related_dyn_call_sites.insert(key);
        true
    }

    #[doc(alias = "isSingletonFunction")]
    pub fn is_singleton_function(&mut self, func_id: u32, func_is_static: bool, func_pag: &FuncPag, return_values: &[PagValue]) -> bool {
        if let Some(cached) = self.singleton_func_map.get(&func_id) {
            return *cached;
        }
        if !func_is_static {
            self.singleton_func_map.insert(func_id, false);
            return false;
        }
        let edges: Vec<&IntraProceduralEdge> = func_pag.get_internal_edges().iter().collect();
        let heap_objects: Vec<PagValue> = edges.iter().filter(|edge| edge.kind == PagEdgeKind::Address).map(|edge| edge.dst.clone()).collect();
        let result = is_value_connected(&edges, &heap_objects, return_values);
        self.singleton_func_map.insert(func_id, result);
        result
    }

    #[doc(alias = "buildInvokeExprInStmt")]
    pub fn build_invoke_expr_in_stmt(&mut self, stmt: u32, func_id: u32, queries: &dyn CallGraphQueries) {
        let call_sites = queries.call_sites_at_stmt(stmt);
        if !call_sites.is_empty() {
            self.record_call_sites(func_id, call_sites, queries);
            return;
        }
        if let Some(dyn_call_site) = queries.dyn_call_site_at_stmt(stmt) {
            if let Some(func_pag) = self.func_pags.get_mut(&func_id) {
                func_pag.add_dynamic_call_site(dyn_call_site);
            }
            self.num_dynamic_call += 1;
        } else {
            // The TypeScript version logs "can not find callSite by stmt"; keep the statement for diagnostics.
            self.unresolved_call_stmts.push(stmt);
        }
    }

    fn record_call_sites(&mut self, func_id: u32, call_sites: Vec<InvokeCallSite>, queries: &dyn CallGraphQueries) {
        let Some(func_pag) = self.func_pags.get_mut(&func_id) else {
            return;
        };
        for call_site in call_sites {
            if queries.is_unknown_method(call_site.callee_func_id) {
                func_pag.add_unknown_call_site(call_site.key);
            } else {
                func_pag.add_normal_call_site(call_site.key);
            }
        }
    }

    pub fn add_calls_edges_from_func_pag(&mut self, func_id: u32, cid: i32, reach: &mut ReachabilityContext<'_>) -> Vec<PagNodeId> {
        let sites: Vec<CallSiteKey> = self
            .func_pags
            .get(&func_id)
            .map(|func_pag| func_pag.get_normal_call_sites().iter().chain(func_pag.get_unknown_call_sites().iter()).copied().collect())
            .unwrap_or_default();
        let mut src_nodes = Vec::new();
        for site in sites {
            let Some((call, callee)) = (reach.calls_for)(&site) else {
                self.add_fallback_call_edges(&site, cid, reach, &mut src_nodes);
                continue;
            };
            let method_type = reach
                .queries
                .signature_of(callee.func_id)
                .map(|signature| crate::graph::pta::utils::get_built_in_api_type(&signature))
                .unwrap_or(BuiltApiType::NotBuiltIn);
            let container_api = matches!(
                method_type,
                BuiltApiType::ArrayPush | BuiltApiType::SetAdd | BuiltApiType::MapSet | BuiltApiType::MapGet | BuiltApiType::Foreach
            );
            let sdk_api = callee.is_sdk && method_type == BuiltApiType::NotBuiltIn;
            if (container_api && call.base.is_some()) || sdk_api {
                let base = call.base.clone();
                self.pending_plugin_calls.push(PendingPluginCall {
                    caller_cid: cid,
                    callee_func_id: callee.func_id,
                    callee_is_sdk: callee.is_sdk,
                    call,
                    base,
                    method_type,
                });
                continue;
            }
            src_nodes.extend(self.add_static_pag_call_edge(&callee, &call, cid, None, reach.ctx, reach.queries));
        }
        src_nodes
    }

    fn add_fallback_call_edges(&mut self, site: &CallSiteKey, cid: i32, reach: &mut ReachabilityContext<'_>, src_nodes: &mut Vec<PagNodeId>) {
        for callee_id in reach.queries.resolved_callees(site.stmt) {
            let fallback = CallSiteKey {
                caller: site.caller,
                callee: callee_id as i32,
                stmt: site.stmt,
            };
            if let Some((call, callee)) = (reach.calls_for)(&fallback) {
                src_nodes.extend(self.add_static_pag_call_edge(&callee, &call, cid, None, reach.ctx, reach.queries));
            }
        }
    }
}
