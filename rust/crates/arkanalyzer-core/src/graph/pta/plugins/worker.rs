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
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::classify_node_kind;

#[derive(Debug, Default)]
pub struct WorkerPlugin {
    worker_obj_to_func: std::collections::HashMap<String, u32>,
}

impl WorkerPlugin {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn worker_obj_to_func(&self) -> &std::collections::HashMap<String, u32> {
        &self.worker_obj_to_func
    }
}

impl PagPlugin for WorkerPlugin {
    fn name(&self) -> &'static str {
        "WorkerPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && call_site.worker.is_some() && callee.namespace.as_deref() == Some("worker")
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = call_site.worker.clone() else {
            return Vec::new();
        };
        if info.method_name == "constructor" {
            if let Some((key, func_id)) = &info.register {
                self.worker_obj_to_func.insert(key.clone(), *func_id);
            }
            return Vec::new();
        }
        if info.method_name != "postMessage" && info.method_name != "postMessageWithSharedSendable" {
            return Vec::new();
        }
        let mut src_nodes = Vec::new();
        for target in &info.targets {
            let callee_cid = ctx.select_context(cid, call_site.call_stmt, target.func_id, base_pt as i32);
            ctx.enqueue_callee(callee_cid, target.func_id);
            if let (Some(data_arg), Some((left, left_kind))) = (&info.data_arg, &target.data_left) {
                let src = ctx.get_or_new_node(cid, classify_node_kind(data_arg, false, false, false), data_arg.clone(), call_site.call_stmt);
                let dst = ctx.get_or_new_node(callee_cid, *left_kind, left.clone(), call_site.call_stmt);
                ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(src);
            }
        }
        src_nodes
    }
}
