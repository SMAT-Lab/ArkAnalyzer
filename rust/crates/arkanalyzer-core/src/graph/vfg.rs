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

use crate::scene::Scene;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct ValueFlowGraph {
    nodes: Vec<String>,
    index_of: HashMap<String, usize>,
    edges: Vec<(usize, usize)>,
}

impl ValueFlowGraph {
    pub fn add_node(&mut self, key: &str) -> usize {
        if let Some(&index) = self.index_of.get(key) {
            return index;
        }
        let index = self.nodes.len();
        self.nodes.push(key.to_string());
        self.index_of.insert(key.to_string(), index);
        index
    }

    pub fn add_edge(&mut self, from: &str, to: &str) {
        let from = self.add_node(from);
        let to = self.add_node(to);
        if from != to && !self.edges.contains(&(from, to)) {
            self.edges.push((from, to));
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    #[doc(alias = "getNodes")]
    pub fn get_nodes(&self) -> &[String] {
        &self.nodes
    }

    #[doc(alias = "getEdges")]
    pub fn get_edges(&self) -> &[(usize, usize)] {
        &self.edges
    }

    #[doc(alias = "dumpDot")]
    pub fn dump_dot(&self) -> String {
        let mut out = String::from("digraph \"VFG\" {\n");
        for (index, label) in self.nodes.iter().enumerate() {
            out.push_str(&format!("  v{index} [label=\"{}\"];\n", label.replace('\\', "\\\\").replace('"', "\\\"")));
        }
        for (from, to) in &self.edges {
            out.push_str(&format!("  v{from} -> v{to};\n"));
        }
        out.push_str("}\n");
        out
    }
}

#[doc(alias = "buildVfg")]
pub fn build_vfg(scene: &Scene) -> ValueFlowGraph {
    let mut graph = ValueFlowGraph::default();
    let mut string_type_id = 0;
    for cfg in &scene.cfgs {
        for chain in cfg.get_def_use_chains() {
            let def_text = scene.ir_arena.value_to_string(&scene.registry, chain.value.into(), string_type_id);
            let use_text = scene.ir_arena.stmt_to_string(&scene.registry, chain.r#use.into(), string_type_id);
            if def_text.is_empty() || use_text.is_empty() {
                continue;
            }
            graph.add_edge(&def_text, &use_text);
        }
    }
    let _ = &mut string_type_id;
    graph
}
