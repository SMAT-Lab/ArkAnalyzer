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

use crate::model::ark_module::ArkModule;
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

pub const DEPENDENCY_TYPE_DEPENDENCIES: u32 = 0;
pub const DEPENDENCY_TYPE_DYNAMIC: u32 = 1;
pub const DEPENDENCY_TYPE_DEV_DEPENDENCIES: u32 = 2;

#[derive(Clone, Debug, Default)]
pub struct ModuleDepGraph {
    modules: IndexMap<i32, ArkModule>,
    path_to_id: HashMap<String, i32>,
    succ_edges: HashMap<i32, Vec<(i32, u32)>>,
    pred_edges: HashMap<i32, Vec<(i32, u32)>>,
}

impl ModuleDepGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_module(&mut self, module_id: i32, module: ArkModule) {
        self.path_to_id.insert(module.get_module_path().to_string(), module_id);
        self.succ_edges.entry(module_id).or_default();
        self.pred_edges.entry(module_id).or_default();
        self.modules.insert(module_id, module);
    }

    #[doc(alias = "getModule")]
    pub fn get_module(&self, module_id: i32) -> Option<&ArkModule> {
        self.modules.get(&module_id)
    }

    pub fn try_get_node_id(&self, module_path: &str) -> Option<i32> {
        self.path_to_id.get(module_path).copied()
    }

    #[doc(alias = "getModuleCount")]
    pub fn get_module_count(&self) -> usize {
        self.modules.len()
    }

    #[doc(alias = "getModules")]
    pub fn get_modules(&self) -> &IndexMap<i32, ArkModule> {
        &self.modules
    }

    pub fn add_dependency_edge(&mut self, src_id: i32, dst_id: i32, dependency_type: u32) {
        if !self.modules.contains_key(&src_id) || !self.modules.contains_key(&dst_id) {
            return;
        }
        let succ = self.succ_edges.entry(src_id).or_default();
        if let Some(edge) = succ.iter_mut().find(|(id, _)| *id == dst_id) {
            edge.1 = dependency_type;
        } else {
            succ.push((dst_id, dependency_type));
        }
        let pred = self.pred_edges.entry(dst_id).or_default();
        if let Some(edge) = pred.iter_mut().find(|(id, _)| *id == src_id) {
            edge.1 = dependency_type;
        } else {
            pred.push((src_id, dependency_type));
        }
    }

    pub fn remove_dependency_edge(&mut self, src_id: i32, dst_id: i32) {
        if let Some(succ) = self.succ_edges.get_mut(&src_id) {
            succ.retain(|(id, _)| *id != dst_id);
        }
        if let Some(pred) = self.pred_edges.get_mut(&dst_id) {
            pred.retain(|(id, _)| *id != src_id);
        }
    }

    #[doc(alias = "hasDependencyEdge")]
    pub fn has_dependency_edge(&self, src_id: i32, dst_id: i32) -> bool {
        self.succ_edges.get(&src_id).map(|edges| edges.iter().any(|(id, _)| *id == dst_id)).unwrap_or(false)
    }

    #[doc(alias = "getEdgeType")]
    pub fn get_edge_type(&self, src_id: i32, dst_id: i32) -> Option<u32> {
        self.succ_edges.get(&src_id).and_then(|edges| edges.iter().find(|(id, _)| *id == dst_id).map(|(_, kind)| *kind))
    }

    #[doc(alias = "getSuccModuleIDs")]
    pub fn get_succ_module_ids(&self, module_id: i32) -> Vec<i32> {
        self.succ_edges.get(&module_id).map(|edges| edges.iter().map(|(id, _)| *id).collect()).unwrap_or_default()
    }

    #[doc(alias = "getPredModuleIDs")]
    pub fn get_pred_module_ids(&self, module_id: i32) -> Vec<i32> {
        self.pred_edges.get(&module_id).map(|edges| edges.iter().map(|(id, _)| *id).collect()).unwrap_or_default()
    }

    #[doc(alias = "getEdgeCount")]
    pub fn get_edge_count(&self) -> usize {
        self.succ_edges.values().map(|edges| edges.len()).sum()
    }

    #[doc(alias = "getTopoOrder")]
    pub fn get_topo_order(&self) -> Option<Vec<i32>> {
        let mut in_degree: IndexMap<i32, usize> = self.modules.keys().map(|&id| (id, 0)).collect();
        for dst in self.succ_edges.values().flatten().map(|(dst, _)| dst) {
            if let Some(degree) = in_degree.get_mut(dst) {
                *degree += 1;
            }
        }
        let mut ready: Vec<i32> = in_degree.iter().filter(|(_, degree)| **degree == 0).map(|(id, _)| *id).collect();
        ready.sort_unstable();
        let mut order: Vec<i32> = Vec::with_capacity(self.modules.len());
        while let Some(module_id) = ready.first().copied() {
            ready.remove(0);
            order.push(module_id);
            let mut successors = self.get_succ_module_ids(module_id);
            successors.sort_unstable();
            for successor in successors {
                self.release_successor(successor, &mut in_degree, &mut ready);
            }
        }
        (order.len() == self.modules.len()).then_some(order)
    }

    fn release_successor(&self, successor: i32, in_degree: &mut IndexMap<i32, usize>, ready: &mut Vec<i32>) {
        let Some(degree) = in_degree.get_mut(&successor) else {
            return;
        };
        *degree -= 1;
        if *degree == 0 {
            ready.push(successor);
            ready.sort_unstable();
        }
    }

    #[doc(alias = "hasCycle")]
    pub fn has_cycle(&self) -> bool {
        self.get_topo_order().is_none()
    }

    #[doc(alias = "getSccGroups")]
    pub fn get_scc_groups(&self) -> Vec<Vec<i32>> {
        let mut state = TarjanState {
            index: 0,
            indices: HashMap::new(),
            low_links: HashMap::new(),
            stack: Vec::new(),
            on_stack: HashSet::new(),
            groups: Vec::new(),
        };
        for &module_id in self.modules.keys() {
            if !state.indices.contains_key(&module_id) {
                self.tarjan(module_id, &mut state);
            }
        }
        state.groups
    }

    #[doc(alias = "getCycleModules")]
    pub fn get_cycle_modules(&self) -> Vec<i32> {
        let mut cyclic: Vec<i32> = Vec::new();
        for group in self.get_scc_groups() {
            let is_cycle = group.len() > 1 || group.first().map(|&id| self.has_dependency_edge(id, id)).unwrap_or(false);
            if is_cycle {
                cyclic.extend(group);
            }
        }
        cyclic.sort_unstable();
        cyclic.dedup();
        cyclic
    }

    fn tarjan(&self, module_id: i32, state: &mut TarjanState) {
        state.indices.insert(module_id, state.index);
        state.low_links.insert(module_id, state.index);
        state.index += 1;
        state.stack.push(module_id);
        state.on_stack.insert(module_id);
        for successor in self.get_succ_module_ids(module_id) {
            if !state.indices.contains_key(&successor) {
                self.tarjan(successor, state);
                let low = *state.low_links.get(&module_id).unwrap_or(&0);
                let successor_low = *state.low_links.get(&successor).unwrap_or(&0);
                state.low_links.insert(module_id, low.min(successor_low));
            } else if state.on_stack.contains(&successor) {
                let low = *state.low_links.get(&module_id).unwrap_or(&0);
                let successor_index = *state.indices.get(&successor).unwrap_or(&0);
                state.low_links.insert(module_id, low.min(successor_index));
            }
        }
        let own_index = *state.indices.get(&module_id).unwrap_or(&0);
        if state.low_links.get(&module_id) == Some(&own_index) {
            let group = self.pop_scc_group(module_id, state);
            state.groups.push(group);
        }
    }

    fn pop_scc_group(&self, module_id: i32, state: &mut TarjanState) -> Vec<i32> {
        let mut group: Vec<i32> = Vec::new();
        while let Some(member) = state.stack.pop() {
            state.on_stack.remove(&member);
            group.push(member);
            if member == module_id {
                break;
            }
        }
        group.sort_unstable();
        group
    }
}

struct TarjanState {
    index: usize,
    indices: HashMap<i32, usize>,
    low_links: HashMap<i32, usize>,
    stack: Vec<i32>,
    on_stack: HashSet<i32>,
    groups: Vec<Vec<i32>>,
}
