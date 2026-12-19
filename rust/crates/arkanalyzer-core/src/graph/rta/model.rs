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

use crate::graph::call_graph::CallGraph;
use std::collections::HashMap;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RtaEdge {
    pub caller: i32,
    pub callee: i32,
    pub stmt: u32,
}

#[derive(Clone, Debug, Default)]
pub struct RtaResult {
    pub instantiated_classes: Vec<String>,
    pub virtual_edges: Vec<RtaEdge>,
}

impl RtaResult {
    #[doc(alias = "hasVirtualEdge")]
    pub fn has_virtual_edge(&self, caller: i32, callee: i32) -> bool {
        self.virtual_edges.iter().any(|edge| edge.caller == caller && edge.callee == callee)
    }
}

#[derive(Clone, Debug)]
pub struct RtaOptions {
    pub entries: Vec<i32>,
    pub whole_project: bool,
}

impl RtaOptions {
    pub fn whole_project() -> Self {
        Self {
            entries: Vec::new(),
            whole_project: true,
        }
    }

    pub fn from_entries(entries: Vec<i32>) -> Self {
        Self { entries, whole_project: false }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RtaOutcome {
    pub call_graph: CallGraph,
    pub result: RtaResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::graph) enum ClassKey {
    Real(i32),
    Temp(u32),
}

#[derive(Clone, Debug)]
pub(super) struct BaseRef {
    pub(super) key: Option<ClassKey>,
    pub(super) name: String,
}

#[derive(Clone, Debug, Default)]
pub(in crate::graph) struct ClassInfo {
    pub(super) names: HashMap<ClassKey, String>,
    pub(super) categories: HashMap<ClassKey, u32>,
    pub(super) bases_of: HashMap<ClassKey, Vec<BaseRef>>,
    pub(super) children_of: HashMap<ClassKey, Vec<ClassKey>>,
    pub(super) methods: HashMap<ClassKey, HashMap<String, Vec<(i32, usize)>>>,
    pub(super) abstract_methods: HashSet<i32>,
    pub(super) temp_to_real: HashMap<u32, ClassKey>,
    pub(super) array_classes: Vec<ClassKey>,
}

pub(super) struct PendingDispatch {
    pub(super) caller: i32,
    pub(super) declared: i32,
    pub(super) stmt: u32,
    pub(super) target_class: ClassKey,
    pub(super) target_sig: i32,
}

pub(super) struct ClassLookup<'a> {
    pub(super) by_name: &'a HashMap<String, Vec<ClassKey>>,
    pub(super) ns_of: &'a HashMap<ClassKey, Option<i32>>,
    pub(super) file_of: &'a HashMap<ClassKey, i32>,
    pub(super) ns_names: &'a HashMap<i32, String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum BindingNode {
    Param(i32, usize),
    Field(i32),
}

struct CallbackSite {
    node: BindingNode,
    subscriber: i32,
    stmt: u32,
}

#[derive(Default)]
pub(super) struct CallbackEngine {
    targets: HashMap<BindingNode, Vec<i32>>,
    forwards: HashMap<BindingNode, Vec<BindingNode>>,
    sites: Vec<CallbackSite>,
}

impl CallbackEngine {
    pub(super) fn add_target(&mut self, node: BindingNode, target: i32) -> Vec<(i32, i32, u32)> {
        let targets = self.targets.entry(node).or_default();
        if targets.contains(&target) {
            return Vec::new();
        }
        targets.push(target);
        let mut edges: Vec<(i32, i32, u32)> = Vec::new();
        for site in &self.sites {
            if site.node == node {
                edges.push((site.subscriber, target, site.stmt));
            }
        }
        let forwards: Vec<BindingNode> = self.forwards.get(&node).cloned().unwrap_or_default();
        for forward in forwards {
            edges.extend(self.add_target(forward, target));
        }
        edges
    }

    pub(super) fn link(&mut self, source: BindingNode, dest: BindingNode) -> Vec<(i32, i32, u32)> {
        if source == dest {
            return Vec::new();
        }
        let forwards = self.forwards.entry(source).or_default();
        if forwards.contains(&dest) {
            return Vec::new();
        }
        forwards.push(dest);
        let existing: Vec<i32> = self.targets.get(&source).cloned().unwrap_or_default();
        let mut edges: Vec<(i32, i32, u32)> = Vec::new();
        for target in existing {
            edges.extend(self.add_target(dest, target));
        }
        edges
    }

    pub(super) fn add_site(&mut self, node: BindingNode, subscriber: i32, stmt: u32) -> Vec<(i32, i32, u32)> {
        if self.sites.iter().any(|site| site.node == node && site.subscriber == subscriber && site.stmt == stmt) {
            return Vec::new();
        }
        self.sites.push(CallbackSite { node, subscriber, stmt });
        let targets: Vec<i32> = self.targets.get(&node).cloned().unwrap_or_default();
        targets.into_iter().map(|target| (subscriber, target, stmt)).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::graph) enum InvokeKind {
    Static,
    Instance,
    Ptr,
}
