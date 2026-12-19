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

use super::edges::CallSiteKey;
use super::edges::DynCallSiteKey;
use super::edges::InterProceduralEdge;
use super::edges::IntraProceduralEdge;
use indexmap::IndexSet;

#[derive(Clone, Debug, Default)]
pub struct FuncPag {
    internal_edges: IndexSet<IntraProceduralEdge>,
    normal_call_sites: IndexSet<CallSiteKey>,
    dynamic_call_sites: IndexSet<DynCallSiteKey>,
    unknown_call_sites: IndexSet<CallSiteKey>,
}

#[derive(Clone, Debug, Default)]
pub struct InterFuncPag {
    inter_func_edges: IndexSet<InterProceduralEdge>,
}

impl FuncPag {
    pub fn new() -> Self {
        Self::default()
    }

    #[doc(alias = "getInternalEdges")]
    pub fn get_internal_edges(&self) -> &IndexSet<IntraProceduralEdge> {
        &self.internal_edges
    }

    pub fn add_normal_call_site(&mut self, call_site: CallSiteKey) {
        self.normal_call_sites.insert(call_site);
    }

    #[doc(alias = "getNormalCallSites")]
    pub fn get_normal_call_sites(&self) -> &IndexSet<CallSiteKey> {
        &self.normal_call_sites
    }

    pub fn add_dynamic_call_site(&mut self, call_site: DynCallSiteKey) {
        self.dynamic_call_sites.insert(call_site);
    }

    #[doc(alias = "getDynamicCallSites")]
    pub fn get_dynamic_call_sites(&self) -> &IndexSet<DynCallSiteKey> {
        &self.dynamic_call_sites
    }

    pub fn add_unknown_call_site(&mut self, call_site: CallSiteKey) {
        self.unknown_call_sites.insert(call_site);
    }

    #[doc(alias = "getUnknownCallSites")]
    pub fn get_unknown_call_sites(&self) -> &IndexSet<CallSiteKey> {
        &self.unknown_call_sites
    }

    pub fn add_internal_edge(&mut self, edge: IntraProceduralEdge) -> bool {
        self.internal_edges.insert(edge);
        true
    }
}

impl InterFuncPag {
    pub fn new() -> Self {
        Self::default()
    }

    #[doc(alias = "getInterProceduralEdges")]
    pub fn get_inter_procedural_edges(&self) -> &IndexSet<InterProceduralEdge> {
        &self.inter_func_edges
    }

    pub fn add_to_inter_procedural_edge_set(&mut self, edge: InterProceduralEdge) {
        self.inter_func_edges.insert(edge);
    }
}
