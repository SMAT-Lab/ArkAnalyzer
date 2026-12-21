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
use super::types::PluginCallSite;
use super::types::PluginCallee;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag::classify_node_kind;

#[derive(Debug, Default)]
pub struct TaskPoolPlugin {
    task_obj_to_func: std::collections::HashMap<String, u32>,
    fake_return_value_ids: std::collections::HashMap<(u32, ContextId), u32>,
    next_fake_value_id: u32,
}

impl TaskPoolPlugin {
    pub fn new() -> Self {
        Self {
            task_obj_to_func: std::collections::HashMap::new(),
            fake_return_value_ids: std::collections::HashMap::new(),
            next_fake_value_id: 1_800_000_000,
        }
    }

    pub fn task_obj_to_func(&self) -> &std::collections::HashMap<String, u32> {
        &self.task_obj_to_func
    }

    fn fake_return_value(&mut self, func_id: u32, callee_cid: ContextId) -> u32 {
        if let Some(value_id) = self.fake_return_value_ids.get(&(func_id, callee_cid)) {
            return *value_id;
        }
        let value_id = self.next_fake_value_id;
        self.next_fake_value_id = self.next_fake_value_id.wrapping_add(1);
        self.fake_return_value_ids.insert((func_id, callee_cid), value_id);
        value_id
    }

    fn mark_sdk_param(ctx: &mut dyn PluginContext, dst: PagNodeId, dyn_call_site: Option<DynCallSiteKey>) {
        let Some(node) = ctx.pag_mut().get_node_mut(dst) else {
            return;
        };
        let PagNodeData::Local(data) = &mut node.data else {
            return;
        };
        data.sdk_param = true;
        if let Some(site) = dyn_call_site {
            data.related_dyn_call_sites.insert(site);
        }
    }
}

const TASKPOOL_METHOD_NAMES: &[&str] = &["execute", "executeDelayed", "executePeriodically", "addTask", "constructor"];

impl PagPlugin for TaskPoolPlugin {
    fn name(&self) -> &'static str {
        "TaskPoolPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && call_site.taskpool.is_some() && callee.namespace.as_deref() == Some("taskpool")
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = call_site.taskpool.clone() else {
            return Vec::new();
        };
        let mut src_nodes = Vec::new();
        if info.method_name == "constructor" {
            if let (Some(task_obj), Some(task_func)) = (&info.task_obj, info.task_func) {
                self.task_obj_to_func.insert(task_obj.clone(), task_func);
            }
            return src_nodes;
        }
        if !TASKPOOL_METHOD_NAMES.contains(&info.method_name.as_str()) {
            return src_nodes;
        }
        let Some(func_index) = info.func_index else {
            return src_nodes;
        };
        let callee_cid = ctx.select_context(cid, call_site.call_stmt, call_site.callee_func_id, base_pt as i32);
        ctx.enqueue_callee(callee_cid, call_site.callee_func_id);
        if let (Some(param0), Some(func_arg)) = (&info.callee_param0, info.args.get(func_index)) {
            if !func_arg.is_constant && !func_arg.is_expression {
                let src = ctx.get_or_new_node(cid, classify_node_kind(&func_arg.value, false, false, false), func_arg.value.clone(), call_site.call_stmt);
                let dst = ctx.get_or_new_node(callee_cid, PagNodeKind::LocalVar, param0.clone(), call_site.call_stmt);
                Self::mark_sdk_param(ctx, dst, info.dyn_call_site);
                ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(src);
            }
        }
        for arg in &info.args {
            if arg.is_constant || arg.is_expression {
                continue;
            }
            let src = ctx.get_or_new_node(cid, classify_node_kind(&arg.value, false, false, false), arg.value.clone(), call_site.call_stmt);
            let dst = ctx.get_or_new_node(callee_cid, classify_node_kind(&arg.value, false, false, false), arg.value.clone(), call_site.call_stmt);
            ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
            src_nodes.push(src);
        }
        if info.return_is_class {
            if let Some((left, left_kind)) = &info.left {
                let value_id = self.fake_return_value(call_site.callee_func_id, callee_cid);
                let src = ctx.get_or_new_node(callee_cid, PagNodeKind::HeapObj, PagValue::NewExpr { value_id }, call_site.call_stmt);
                let dst = ctx.get_or_new_node(callee_cid, *left_kind, left.clone(), call_site.call_stmt);
                ctx.add_edge(src, dst, PagEdgeKind::Address, call_site.call_stmt);
                src_nodes.push(src);
            }
        }
        src_nodes
    }
}
