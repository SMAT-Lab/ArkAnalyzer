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
use super::model::PendingPluginCall;
use super::ports::ContextSelection;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagValue;

impl PagBuilder {
    #[doc(alias = "setPluginSelector")]
    pub fn set_plugin_selector(&mut self, selector: Box<dyn ContextSelection>) {
        self.plugin_selector = Some(selector);
    }

    pub fn add_plugin_call_param_edges(&mut self, params: &[PagValue], args: &[CallArg], caller_cid: ContextId, callee_cid: ContextId, offset: usize, stmt: u32) -> Vec<PagNodeId> {
        self.add_call_param_pag_edge(params, args, caller_cid, callee_cid, offset, stmt)
    }

    pub fn add_plugin_this_edge(&mut self, caller_cid: ContextId, base: &PagValue, callee_cid: ContextId, this_ref: &PagValue) -> Option<PagNodeId> {
        self.add_this_ref_call_edge(caller_cid, base, None, callee_cid, this_ref).ok()
    }

    pub fn select_plugin_context(&mut self, caller_cid: ContextId, call_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        match self.plugin_selector.as_mut() {
            Some(selector) => selector.select_context(caller_cid, call_stmt, callee_func_id, obj_pt),
            None => caller_cid,
        }
    }

    pub fn enqueue_plugin_callee(&mut self, cid: ContextId, func_id: u32) {
        let entry = CSFuncID::new(cid, func_id);
        if !self.worklist.contains(&entry) {
            self.worklist.push(entry);
        }
    }

    pub fn take_pending_plugin_calls(&mut self) -> Vec<PendingPluginCall> {
        std::mem::take(&mut self.pending_plugin_calls)
    }
}
