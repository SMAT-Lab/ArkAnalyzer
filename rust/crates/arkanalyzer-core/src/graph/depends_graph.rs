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

use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct DependsGraph<N, E> {
    nodes: IndexMap<usize, (String, N)>,
    edges: Vec<(usize, usize, E)>,
    succ: HashMap<usize, Vec<usize>>,
    pred: HashMap<usize, Vec<usize>>,
}

impl<N, E: Clone> DependsGraph<N, E> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_deps_node(&mut self, name: &str, value: N) -> usize {
        let id = self.nodes.len();
        self.nodes.insert(id, (name.to_string(), value));
        self.succ.entry(id).or_default();
        self.pred.entry(id).or_default();
        id
    }

    pub fn add_edge(&mut self, src: usize, dst: usize, attr: E) {
        if !self.nodes.contains_key(&src) || !self.nodes.contains_key(&dst) {
            return;
        }
        self.succ.entry(src).or_default().push(dst);
        self.pred.entry(dst).or_default().push(src);
        self.edges.push((src, dst, attr));
    }

    #[doc(alias = "getNode")]
    pub fn get_node(&self, id: usize) -> Option<&(String, N)> {
        self.nodes.get(&id)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    #[doc(alias = "getSuccIDs")]
    pub fn get_succ_ids(&self, id: usize) -> Vec<usize> {
        self.succ.get(&id).cloned().unwrap_or_default()
    }

    #[doc(alias = "getPredIDs")]
    pub fn get_pred_ids(&self, id: usize) -> Vec<usize> {
        self.pred.get(&id).cloned().unwrap_or_default()
    }

    #[doc(alias = "hasEdge")]
    pub fn has_edge(&self, src: usize, dst: usize) -> bool {
        self.succ.get(&src).map(|ids| ids.contains(&dst)).unwrap_or(false)
    }

    #[doc(alias = "getTopoOrder")]
    pub fn get_topo_order(&self) -> Option<Vec<usize>> {
        let mut in_degree: HashMap<usize, usize> = self.nodes.keys().map(|&id| (id, 0)).collect();
        for (_, dst, _) in &self.edges {
            if let Some(degree) = in_degree.get_mut(dst) {
                *degree += 1;
            }
        }
        let mut ready: Vec<usize> = in_degree.iter().filter(|(_, degree)| **degree == 0).map(|(id, _)| *id).collect();
        ready.sort_unstable();
        let mut order = Vec::new();
        while let Some(id) = ready.first().copied() {
            ready.remove(0);
            order.push(id);
            relax_successors(self, id, &mut in_degree, &mut ready);
        }
        (order.len() == self.nodes.len()).then_some(order)
    }

    #[doc(alias = "hasCycle")]
    pub fn has_cycle(&self) -> bool {
        self.get_topo_order().is_none()
    }

    #[doc(alias = "getSccGroups")]
    pub fn get_scc_groups(&self) -> Vec<Vec<usize>> {
        let mut visited: HashSet<usize> = HashSet::new();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for &id in self.nodes.keys() {
            let component = self.reachable(id, &mut visited);
            if !component.is_empty() {
                groups.push(component);
            }
        }
        groups
    }

    fn reachable(&self, id: usize, visited: &mut HashSet<usize>) -> Vec<usize> {
        if !visited.insert(id) {
            return Vec::new();
        }
        let mut group = vec![id];
        for next in self.get_succ_ids(id) {
            group.extend(self.reachable(next, visited));
        }
        group
    }

    #[doc(alias = "dumpDot")]
    pub fn dump_dot(&self) -> String {
        let mut out = String::from("digraph \"DependsGraph\" {\n\n\tlabel=\"DependsGraph\";\n\n");
        for (&id, (name, _)) in &self.nodes {
            out.push_str(&format!("\tNode{id} [shape=recode,shape=box,label=\"{name}\"];\n"));
            for dst in self.get_succ_ids(id) {
                out.push_str(&format!("\tNode{id} -> Node{dst}[color=black]\n"));
            }
        }
        out.push('}');
        out
    }
}

fn relax_successors<N, E: Clone>(graph: &DependsGraph<N, E>, id: usize, in_degree: &mut HashMap<usize, usize>, ready: &mut Vec<usize>) {
    let mut succ = graph.get_succ_ids(id);
    succ.sort_unstable();
    for next in succ {
        let Some(degree) = in_degree.get_mut(&next) else {
            continue;
        };
        *degree -= 1;
        if *degree == 0 {
            ready.push(next);
            ready.sort_unstable();
        }
    }
}

impl<N, E: Clone> Default for DependsGraph<N, E> {
    fn default() -> Self {
        Self {
            nodes: IndexMap::new(),
            edges: Vec::new(),
            succ: HashMap::new(),
            pred: HashMap::new(),
        }
    }
}
