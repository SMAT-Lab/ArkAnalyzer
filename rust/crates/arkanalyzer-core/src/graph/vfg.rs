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

    pub fn get_nodes(&self) -> &[String] {
        &self.nodes
    }

    pub fn get_edges(&self) -> &[(usize, usize)] {
        &self.edges
    }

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

pub fn build_vfg(scene: &Scene) -> ValueFlowGraph {
    let mut graph = ValueFlowGraph::default();
    let mut string_type_id = 0;
    for cfg in &scene.cfgs {
        for chain in cfg.get_def_use_chains() {
            let def_text = scene.ir_arena.value_to_string(&scene.registry, chain.value, string_type_id);
            let use_text = scene.ir_arena.stmt_to_string(&scene.registry, chain.r#use, string_type_id);
            if def_text.is_empty() || use_text.is_empty() {
                continue;
            }
            graph.add_edge(&def_text, &use_text);
        }
    }
    let _ = &mut string_type_id;
    graph
}
