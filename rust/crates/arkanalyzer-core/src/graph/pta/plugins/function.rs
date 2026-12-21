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

use super::PagPlugin;
use super::PluginContext;
use super::types::FunctionMethodKind;
use super::types::PluginCallSite;
use super::types::PluginCallee;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::utils::BuiltApiType;

#[derive(Debug, Default)]
pub struct FunctionPlugin;

impl FunctionPlugin {
    pub fn new() -> Self {
        Self
    }
}

impl PagPlugin for FunctionPlugin {
    fn name(&self) -> &'static str {
        "FunctionPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && matches!(call_site.method_type, BuiltApiType::FunctionCall | BuiltApiType::FunctionApply | BuiltApiType::FunctionBind)
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = &call_site.function else {
            return Vec::new();
        };
        let callee_cid = ctx.select_context(cid, call_site.call_stmt, call_site.callee_func_id, base_pt as i32);
        match info.kind {
            FunctionMethodKind::Call | FunctionMethodKind::Apply => {
                let mut src_nodes = Vec::new();
                ctx.enqueue_callee(callee_cid, call_site.callee_func_id);
                let (args, offset) = if info.kind == FunctionMethodKind::Call {
                    (info.args.as_slice(), 1)
                } else {
                    (info.apply_args.as_slice(), 0)
                };
                src_nodes.extend(ctx.add_call_param_edges(&info.params, args, cid, callee_cid, offset, call_site.call_stmt));
                if !info.this_is_null
                    && let (Some(this_arg), Some(this_ref)) = (&info.this_arg, &info.this_ref)
                    && let Some(node) = ctx.add_this_call_edge(cid, this_arg, callee_cid, this_ref)
                {
                    src_nodes.push(node);
                }
                src_nodes
            }
            FunctionMethodKind::Bind => {
                let Some(clone) = ctx.pag_mut().get_or_clone_pag_func_node(base_pt) else {
                    return Vec::new();
                };
                if let Some((left, left_kind)) = &info.bind_left {
                    let dst = ctx.get_or_new_node(cid, *left_kind, left.clone(), call_site.call_stmt);
                    ctx.add_edge(clone, dst, PagEdgeKind::Copy, call_site.call_stmt);
                }
                if let Some(node) = ctx.pag_mut().get_node_mut(clone)
                    && let PagNodeData::Func(func) = &mut node.data
                {
                    func.this_pt = info.bind_this_pt.or(func.this_pt);
                    func.origin_call_site = Some(call_site.call_stmt as i32);
                    func.args_offset = 1;
                    func.origin_cid = Some(cid);
                }
                vec![clone]
            }
        }
    }
}
