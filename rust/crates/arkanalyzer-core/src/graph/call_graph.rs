use crate::base::ir::{StmtKind, ValueData};
use crate::scene::Scene;
use indexmap::IndexMap;

#[derive(Clone, Debug)]
pub struct CallSite {
    pub caller: i32,
    pub callee: i32,
    pub stmt: u32,
}

#[derive(Clone, Debug, Default)]
pub struct CallGraph {
    nodes: IndexMap<i32, String>,
    call_sites: Vec<CallSite>,
    callees: IndexMap<i32, Vec<usize>>,
    callers: IndexMap<i32, Vec<usize>>,
}

impl CallGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, method_sig_id: i32, signature_text: &str) -> i32 {
        self.nodes.entry(method_sig_id).or_insert_with(|| signature_text.to_string());
        method_sig_id
    }

    pub fn add_call_site(&mut self, caller: i32, callee: i32, stmt: u32) {
        let index = self.call_sites.len();
        self.call_sites.push(CallSite { caller, callee, stmt });
        self.callees.entry(caller).or_default().push(index);
        self.callers.entry(callee).or_default().push(index);
    }

    pub fn get_nodes(&self) -> &IndexMap<i32, String> {
        &self.nodes
    }

    pub fn get_node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn get_call_sites(&self) -> &[CallSite] {
        &self.call_sites
    }

    pub fn get_callees(&self, caller: i32) -> Vec<&CallSite> {
        self.callees.get(&caller).map(|sites| sites.iter().map(|&index| &self.call_sites[index]).collect()).unwrap_or_default()
    }

    pub fn get_callers(&self, callee: i32) -> Vec<&CallSite> {
        self.callers.get(&callee).map(|sites| sites.iter().map(|&index| &self.call_sites[index]).collect()).unwrap_or_default()
    }

    pub fn has_edge(&self, caller: i32, callee: i32) -> bool {
        self.get_callees(caller).iter().any(|site| site.callee == callee)
    }

    pub fn dump_dot(&self) -> String {
        let mut out = String::from("digraph \"CallGraph\" {\n");
        for (&method_id, text) in &self.nodes {
            out.push_str(&format!("  n{method_id} [label=\"{}\"];\n", text.replace('\\', "\\\\").replace('"', "\\\"").replace('@', "")));
        }
        for site in &self.call_sites {
            out.push_str(&format!("  n{} -> n{};\n", site.caller, site.callee));
        }
        out.push_str("}\n");
        out
    }
}

pub fn build_call_graph(scene: &Scene) -> CallGraph {
    let mut graph = CallGraph::new();
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for method in class.get_methods(&scene.registry, true) {
                let Some(caller_sig_id) = method.get_method_sig_id() else {
                    continue;
                };
                let caller_id = caller_sig_id as i32;
                let caller_text = method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).unwrap_or_default();
                graph.add_node(caller_id, &caller_text);
                let Some(body) = method.get_body() else {
                    continue;
                };
                let Some(cfg_id) = body.get_cfg() else {
                    continue;
                };
                let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                    continue;
                };
                for block in &cfg.blocks {
                    for &stmt_id in &block.stmts {
                        let value_id = match scene.ir_arena.stmt(stmt_id).kind {
                            StmtKind::Invoke { invoke_expr } => invoke_expr,
                            StmtKind::Assign { right, .. } => right,
                            _ => continue,
                        };
                        let invoke = match scene.ir_arena.value(value_id) {
                            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke,
                            _ => continue,
                        };
                        let callee_id = if invoke.method_sig_id >= 0 {
                            invoke.method_sig_id
                        } else {
                            continue;
                        };
                        let callee_text = scene
                            .registry
                            .method_sig_canonicalizer
                            .get(callee_id as usize)
                            .map(|signature| signature.to_string_repr(&scene.registry))
                            .unwrap_or_default();
                        graph.add_node(callee_id, &callee_text);
                        graph.add_call_site(caller_id, callee_id, stmt_id);
                    }
                }
            }
        }
    }
    graph
}
