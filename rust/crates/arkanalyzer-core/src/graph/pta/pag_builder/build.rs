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
use super::model::FuncStmt;
use super::model::ReachabilityContext;
use super::model::StmtOperand;
use super::ports::CallGraphQueries;
use super::ports::ContextSelection;
use super::stmt_graph::get_edge_kind_for_assign_stmt;
use crate::graph::pta::config::PtaAnalysisScale;
use crate::graph::pta::context::DUMMY_CID;
use crate::graph::pta::pag::FuncPag;
use crate::graph::pta::pag::IntraProceduralEdge;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;

impl PagBuilder {
    #[doc(alias = "buildFuncPagAndAddToWorklist")]
    pub fn build_func_pag_and_add_to_worklist(&mut self, cs: CSFuncID, stmts: &[FuncStmt], queries: &dyn CallGraphQueries, func_is_static: bool, return_values: &[PagValue]) -> CSFuncID {
        if self.worklist.contains(&cs) {
            return cs;
        }
        self.build_func_pag(cs.func_id, stmts, queries);
        let func_pag = self.func_pags.get(&cs.func_id).cloned().unwrap_or_default();
        let mut cs = cs;
        if self.is_singleton_function(cs.func_id, func_is_static, &func_pag, return_values) {
            cs = CSFuncID::new(DUMMY_CID, cs.func_id);
        }
        self.worklist.push(cs);
        cs
    }

    #[doc(alias = "buildFuncPag")]
    pub fn build_func_pag(&mut self, func_id: u32, stmts: &[FuncStmt], queries: &dyn CallGraphQueries) -> bool {
        if self.func_pags.contains_key(&func_id) {
            return false;
        }
        let mut func_pag = FuncPag::new();
        let mut call_stmts: Vec<u32> = Vec::new();
        let whole_program = self.scale == PtaAnalysisScale::WholeProgram;
        for stmt in stmts {
            let info = match stmt {
                FuncStmt::Assign(info) => info,
                FuncStmt::Invoke { stmt } => {
                    call_stmts.extend(whole_program.then_some(*stmt));
                    continue;
                }
            };
            let kind = get_edge_kind_for_assign_stmt(&info.shape);
            if kind == PagEdgeKind::Unknown {
                call_stmts.push(info.stmt);
                continue;
            }
            let src_is_static_field = matches!(info.shape.right, StmtOperand::StaticField { .. });
            let dst_is_static_field = matches!(info.shape.left, StmtOperand::StaticField { .. });
            if !info.rhs_is_constant() {
                func_pag.add_internal_edge(IntraProceduralEdge {
                    src: info.right.clone(),
                    dst: info.left.clone(),
                    src_kind: info.right_kind,
                    dst_kind: info.left_kind,
                    kind,
                    stmt: info.stmt,
                    src_is_static_field,
                    dst_is_static_field,
                });
            }
        }
        self.func_pags.insert(func_id, func_pag);
        for stmt in call_stmts {
            self.build_invoke_expr_in_stmt(stmt, func_id, queries);
        }
        self.num_total_function += 1;
        true
    }

    /// Mirrors `buildForEntries` + `handleReachable`: queue every entry with its empty context,
    /// then drain the worklist and lower each `(cid, func)` into the PAG exactly once.
    #[doc(alias = "buildForEntriesWithCalls")]
    pub fn build_for_entries_with_calls(
        &mut self,
        entries: &[u32],
        stmts_for: &dyn Fn(u32) -> Vec<FuncStmt>,
        func_is_static: &dyn Fn(u32) -> bool,
        returns_for: &dyn Fn(u32) -> Vec<PagValue>,
        reach: &mut ReachabilityContext<'_>,
    ) -> bool {
        self.worklist.clear();
        for func_id in entries {
            let cid = reach.ctx.empty_context(*func_id);
            self.build_func_pag_and_add_to_worklist(CSFuncID::new(cid, *func_id), &stmts_for(*func_id), reach.queries, func_is_static(*func_id), &returns_for(*func_id));
        }
        self.handle_reachable_with(reach)
    }

    pub fn handle_reachable_with(&mut self, reach: &mut ReachabilityContext<'_>) -> bool {
        if self.worklist.is_empty() {
            return false;
        }
        self.clear_func_handled_this_round();
        while let Some(cs) = self.pop_worklist() {
            self.build_pag_from_func_pag_with_calls(cs.func_id, cs.cid, reach);
            self.add_to_func_handled_list_this_round(cs.func_id);
        }
        true
    }

    #[doc(alias = "buildPagFromFuncPagWithCalls")]
    pub fn build_pag_from_func_pag_with_calls(&mut self, func_id: u32, cid: i32, reach: &mut ReachabilityContext<'_>) -> bool {
        let lowered = self.build_pag_from_func_pag(func_id, cid);
        if let Some(after_build) = reach.after_build {
            after_build(self, func_id, cid);
        }
        self.add_closure_edges(func_id, cid, reach);
        self.add_edges_from_inter_func_pag(func_id, cid);
        self.add_calls_edges_from_func_pag(func_id, cid, reach);
        lowered
    }

    #[doc(alias = "buildForEntries")]
    pub fn build_for_entries(
        &mut self,
        entries: &[u32],
        stmts_for: &dyn Fn(u32) -> Vec<FuncStmt>,
        queries: &dyn CallGraphQueries,
        ctx: &mut dyn ContextSelection,
        func_is_static: &dyn Fn(u32) -> bool,
        returns_for: &dyn Fn(u32) -> Vec<PagValue>,
    ) -> bool {
        self.worklist.clear();
        for func_id in entries {
            let cid = ctx.empty_context(*func_id);
            self.build_func_pag_and_add_to_worklist(CSFuncID::new(cid, *func_id), &stmts_for(*func_id), queries, func_is_static(*func_id), &returns_for(*func_id));
        }
        self.handle_reachable()
    }

    pub fn handle_reachable(&mut self) -> bool {
        if self.worklist.is_empty() {
            return false;
        }
        self.clear_func_handled_this_round();
        while let Some(cs) = self.pop_worklist() {
            self.build_pag_from_func_pag(cs.func_id, cs.cid);
            self.add_to_func_handled_list_this_round(cs.func_id);
        }
        true
    }

    #[doc(alias = "buildPagFromFuncPag")]
    pub fn build_pag_from_func_pag(&mut self, func_id: u32, cid: i32) -> bool {
        if self.handled_func.contains(&(cid, func_id)) {
            return false;
        }
        let added = self.add_edges_from_func_pag(func_id, cid);
        self.handled_func.insert((cid, func_id));
        added
    }

    pub fn add_edges_from_func_pag(&mut self, func_id: u32, cid: i32) -> bool {
        let Some(edges) = self.func_pags.get(&func_id).map(|func_pag| func_pag.get_internal_edges().iter().cloned().collect::<Vec<_>>()) else {
            return false;
        };
        for edge in edges {
            if matches!(edge.src, PagValue::ClosureField { .. }) {
                continue;
            }
            let src = self.node_for_value(cid, edge.src_kind, edge.src.clone(), Some(edge.stmt));
            let dst = self.node_for_value(cid, edge.dst_kind, edge.dst.clone(), Some(edge.stmt));
            self.pag.add_edge(src, dst, edge.kind, Some(edge.stmt));
            if edge.src_kind == PagNodeKind::Function
                && let PagValue::Local { name, .. } = &edge.src
                && name.contains("%AM")
            {
                self.arrow_function_object_map.insert(name.clone(), src);
            }
            if self.return_stmt_ids.contains(&edge.stmt)
                && let Some(node) = self.pag.get_node_mut(dst)
            {
                node.stmt = Some(edge.stmt);
            }
        }
        true
    }
}
