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

//! Plugin layer for built-in container APIs.
//!
//! Ported from `src/callgraph/pointerAnalysis/plugins/PluginManager.ts` and the plugin ports
//! under `src/callgraph/pointerAnalysis/plugins/`. The manager keeps a registry and dispatches
//! through a `PluginContext` so plugins never depend on `Scene`/`CallGraph` directly.

mod container;
mod function;
mod manager;
mod sdk;
mod storage;
mod task_pool;
mod types;
mod worker;

use super::pag::Pag;
use super::pag::PagEdgeKind;
use super::pag::PagNodeId;
use super::pag::PagNodeKind;
use super::pag::PagValue;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag_builder::PagBuilder;

pub use container::{ContainerPlugin, container_class_of};
pub use function::FunctionPlugin;
pub use manager::{PluginManager, default_plugin_manager};
pub use sdk::SdkPlugin;
pub use storage::StoragePlugin;
pub use task_pool::TaskPoolPlugin;
pub use types::{
    ForeachInfo, FunctionInfo, FunctionMethodKind, PluginCallSite, PluginCallee, PluginResult, SdkInfo, SdkParamBinding, SdkReturnKind, StorageApi, StorageInfo, StorageLinkEdgeType, StorageType,
    TaskPoolInfo, WorkerInfo, WorkerTarget,
};
pub use worker::WorkerPlugin;

#[cfg(test)]
use crate::graph::pta::pag::DynCallSiteKey;
#[cfg(test)]
mod tests;

pub trait PluginContext {
    fn pag(&self) -> &Pag;
    fn pag_mut(&mut self) -> &mut Pag;
    fn get_or_new_node(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: u32) -> PagNodeId;
    fn add_edge(&mut self, src: PagNodeId, dst: PagNodeId, kind: PagEdgeKind, stmt: u32) -> bool;
    fn select_context(&mut self, caller_cid: ContextId, call_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId;
    fn enqueue_callee(&mut self, cid: ContextId, func_id: u32);
    fn add_call_param_edges(&mut self, params: &[PagValue], args: &[crate::graph::pta::pag_builder::CallArg], caller_cid: ContextId, callee_cid: ContextId, offset: usize, stmt: u32)
    -> Vec<PagNodeId>;
    fn add_this_call_edge(&mut self, caller_cid: ContextId, base: &PagValue, callee_cid: ContextId, this_ref: &PagValue) -> Option<PagNodeId>;
}

impl PluginContext for PagBuilder {
    fn pag(&self) -> &Pag {
        self.pag()
    }

    fn pag_mut(&mut self) -> &mut Pag {
        self.pag_mut()
    }

    fn get_or_new_node(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: u32) -> PagNodeId {
        self.node_for_value(cid, kind, value, Some(stmt))
    }

    fn add_edge(&mut self, src: PagNodeId, dst: PagNodeId, kind: PagEdgeKind, stmt: u32) -> bool {
        self.pag_mut().add_edge(src, dst, kind, Some(stmt))
    }

    fn select_context(&mut self, caller_cid: ContextId, call_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        self.select_plugin_context(caller_cid, call_stmt, callee_func_id, obj_pt)
    }

    fn enqueue_callee(&mut self, cid: ContextId, func_id: u32) {
        self.enqueue_plugin_callee(cid, func_id);
    }

    fn add_call_param_edges(
        &mut self,
        params: &[PagValue],
        args: &[crate::graph::pta::pag_builder::CallArg],
        caller_cid: ContextId,
        callee_cid: ContextId,
        offset: usize,
        stmt: u32,
    ) -> Vec<PagNodeId> {
        self.add_plugin_call_param_edges(params, args, caller_cid, callee_cid, offset, stmt)
    }

    fn add_this_call_edge(&mut self, caller_cid: ContextId, base: &PagValue, callee_cid: ContextId, this_ref: &PagValue) -> Option<PagNodeId> {
        self.add_plugin_this_edge(caller_cid, base, callee_cid, this_ref)
    }
}

pub trait PagPlugin {
    fn name(&self) -> &'static str;
    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool;
    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId>;
}
