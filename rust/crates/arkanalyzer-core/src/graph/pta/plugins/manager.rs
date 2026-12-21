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
use super::container::ContainerPlugin;
use super::function::FunctionPlugin;
use super::sdk::SdkPlugin;
use super::storage::StoragePlugin;
use super::task_pool::TaskPoolPlugin;
use super::types::PluginCallSite;
use super::types::PluginCallee;
use super::types::PluginResult;
use super::worker::WorkerPlugin;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::PagNodeId;

#[derive(Default)]
pub struct PluginManager {
    plugins: Vec<Box<dyn PagPlugin>>,
}

impl PluginManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, plugin: Box<dyn PagPlugin>) {
        self.plugins.push(plugin);
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.plugins.iter().map(|plugin| plugin.name()).collect()
    }

    pub fn find(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> Option<usize> {
        self.plugins.iter().position(|plugin| plugin.can_handle(call_site, callee))
    }

    pub fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, callee: &PluginCallee, cid: ContextId, base_pt: PagNodeId) -> PluginResult {
        let Some(index) = self.find(call_site, callee) else {
            return PluginResult::default();
        };
        let src_nodes = self.plugins[index].process_call_site(ctx, call_site, cid, base_pt);
        PluginResult {
            handled: true,
            src_nodes,
            enqueued: Vec::new(),
        }
    }
}

pub fn default_plugin_manager() -> PluginManager {
    let mut manager = PluginManager::new();
    manager.register(Box::new(StoragePlugin::new()));
    manager.register(Box::new(TaskPoolPlugin::new()));
    manager.register(Box::new(WorkerPlugin::new()));
    manager.register(Box::new(FunctionPlugin::new()));
    manager.register(Box::new(SdkPlugin::new()));
    manager.register(Box::new(ContainerPlugin::new()));
    manager
}
