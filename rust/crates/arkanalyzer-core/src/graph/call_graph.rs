use crate::base::ir::{StmtKind, ValueData};
use crate::scene::Scene;
use indexmap::IndexMap;
use serde_json::json;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallEdgeKind {
    Direct,
    Virtual,
    Interface,
}

impl CallEdgeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            CallEdgeKind::Direct => "call",
            CallEdgeKind::Virtual => "virtual",
            CallEdgeKind::Interface => "interface",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallGraphNodeKind {
    Real,
    Virtual,
}

impl CallGraphNodeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            CallGraphNodeKind::Real => "real",
            CallGraphNodeKind::Virtual => "virtual",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CallGraphStats {
    pub node_count: usize,
    pub edge_count: usize,
    pub direct_edges: usize,
    pub virtual_edges: usize,
    pub interface_edges: usize,
    pub sdk_nodes: usize,
    pub virtual_nodes: usize,
}

#[derive(Clone, Debug)]
pub struct CallGraphNode {
    pub sig_id: i32,
    pub signature: String,
    pub kind: CallGraphNodeKind,
    pub is_sdk: bool,
}

#[derive(Clone, Debug)]
pub struct CallSite {
    pub caller: i32,
    pub callee: i32,
    pub stmt: u32,
    pub kind: CallEdgeKind,
}

#[derive(Clone, Debug, Default)]
pub struct CallGraph {
    nodes: IndexMap<i32, CallGraphNode>,
    call_sites: Vec<CallSite>,
    callees: IndexMap<i32, Vec<usize>>,
    callers: IndexMap<i32, Vec<usize>>,
    caller_sites: IndexMap<i32, Vec<usize>>,
    stmt_sites: HashMap<u32, Vec<usize>>,
    seen: HashSet<(i32, i32, u32, CallEdgeKind)>,
    entries: Vec<i32>,
}

impl CallGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, method_sig_id: i32, signature_text: &str) -> i32 {
        self.add_node_with(method_sig_id, signature_text, CallGraphNodeKind::Real, false)
    }

    pub fn add_node_with(&mut self, method_sig_id: i32, signature_text: &str, kind: CallGraphNodeKind, is_sdk: bool) -> i32 {
        if let Some(node) = self.nodes.get_mut(&method_sig_id) {
            if !signature_text.is_empty() && node.signature.is_empty() {
                node.signature = signature_text.to_string();
            }
            if is_sdk {
                node.is_sdk = true;
            }
            return method_sig_id;
        }
        self.nodes.insert(
            method_sig_id,
            CallGraphNode {
                sig_id: method_sig_id,
                signature: signature_text.to_string(),
                kind,
                is_sdk,
            },
        );
        method_sig_id
    }

    pub fn add_call_site(&mut self, caller: i32, callee: i32, stmt: u32, kind: CallEdgeKind) {
        if !self.seen.insert((caller, callee, stmt, kind)) {
            return;
        }
        let index = self.call_sites.len();
        self.call_sites.push(CallSite { caller, callee, stmt, kind });
        self.callees.entry(caller).or_default().push(index);
        self.callers.entry(callee).or_default().push(index);
        self.caller_sites.entry(caller).or_default().push(index);
        self.stmt_sites.entry(stmt).or_default().push(index);
    }

    pub fn get_nodes(&self) -> &IndexMap<i32, CallGraphNode> {
        &self.nodes
    }

    pub fn get_node(&self, id: i32) -> Option<&CallGraphNode> {
        self.nodes.get(&id)
    }

    pub fn signature_of(&self, id: i32) -> Option<&str> {
        self.nodes.get(&id).map(|node| node.signature.as_str())
    }

    pub fn get_node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn sdk_node_count(&self) -> usize {
        self.nodes.values().filter(|node| node.is_sdk).count()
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

    pub fn get_call_sites_of(&self, caller: i32) -> Vec<&CallSite> {
        self.caller_sites
            .get(&caller)
            .map(|sites| sites.iter().map(|&index| &self.call_sites[index]).collect())
            .unwrap_or_default()
    }

    pub fn call_sites_at_stmt(&self, stmt: u32) -> Vec<&CallSite> {
        self.stmt_sites.get(&stmt).map(|sites| sites.iter().map(|&index| &self.call_sites[index]).collect()).unwrap_or_default()
    }

    pub fn get_invoke_stmts_of(&self, caller: i32) -> Vec<u32> {
        let mut stmts: Vec<u32> = Vec::new();
        for site in self.get_call_sites_of(caller) {
            if !stmts.contains(&site.stmt) {
                stmts.push(site.stmt);
            }
        }
        stmts
    }

    pub fn get_call_pairs(&self) -> Vec<(i32, i32)> {
        let mut pairs: Vec<(i32, i32)> = Vec::new();
        for site in &self.call_sites {
            let pair = (site.caller, site.callee);
            if !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
        pairs
    }

    pub fn has_edge(&self, caller: i32, callee: i32) -> bool {
        self.get_callees(caller).iter().any(|site| site.callee == callee)
    }

    pub fn edge_kind_counts(&self) -> (usize, usize, usize) {
        let mut direct = 0;
        let mut virtual_count = 0;
        let mut interface = 0;
        for site in &self.call_sites {
            match site.kind {
                CallEdgeKind::Direct => direct += 1,
                CallEdgeKind::Virtual => virtual_count += 1,
                CallEdgeKind::Interface => interface += 1,
            }
        }
        (direct, virtual_count, interface)
    }

    pub fn stats(&self) -> CallGraphStats {
        let (direct_edges, virtual_edges, interface_edges) = self.edge_kind_counts();
        CallGraphStats {
            node_count: self.nodes.len(),
            edge_count: self.call_sites.len(),
            direct_edges,
            virtual_edges,
            interface_edges,
            sdk_nodes: self.sdk_node_count(),
            virtual_nodes: self.nodes.values().filter(|node| node.kind == CallGraphNodeKind::Virtual).count(),
        }
    }

    /// Adds the synthetic `@dummyMain` root and links it to `entries` with direct edges.
    ///
    /// The TypeScript call-graph builder always materializes this method so that a single
    /// root reaches every picked entry; the same holds here, but the node stays virtual.
    pub fn add_dummy_main(&mut self, entries: &[i32]) -> i32 {
        let dummy_id = self.nodes.keys().filter(|id| **id < 0).min().map(|id| *id - 1).unwrap_or(-1);
        self.add_node_with(dummy_id, DUMMY_MAIN_SIGNATURE, CallGraphNodeKind::Virtual, false);
        for entry in entries {
            if *entry == dummy_id {
                continue;
            }
            self.add_call_site(dummy_id, *entry, u32::MAX, CallEdgeKind::Direct);
        }
        dummy_id
    }

    pub fn set_entries(&mut self, entries: Vec<i32>) {
        self.entries = entries;
    }

    pub fn entries(&self) -> &[i32] {
        &self.entries
    }

    pub fn detect_reachable(&self, from: i32, to: i32) -> bool {
        let mut seen: HashSet<i32> = HashSet::new();
        let mut queue: Vec<i32> = vec![from];
        seen.insert(from);
        while let Some(current) = queue.pop() {
            if current == to {
                return true;
            }
            for site in self.get_callees(current) {
                if seen.insert(site.callee) {
                    queue.push(site.callee);
                }
            }
        }
        false
    }

    pub fn dump_dot(&self) -> String {
        let mut out = String::from("digraph \"CallGraph\" {\n");
        for node in self.nodes.values() {
            let shape = match node.kind {
                CallGraphNodeKind::Real => "box",
                CallGraphNodeKind::Virtual => "diamond",
            };
            out.push_str(&format!(
                "  n{} [shape={}, label=\"{}\"];\n",
                node.sig_id,
                shape,
                node.signature.replace('\\', "\\\\").replace('"', "\\\"").replace('@', "")
            ));
        }
        for site in &self.call_sites {
            out.push_str(&format!("  n{} -> n{} [label=\"{}\"];\n", site.caller, site.callee, site.kind.as_str()));
        }
        out.push_str("}\n");
        out
    }

    pub fn dump_json(&self) -> String {
        let nodes: Vec<_> = self
            .nodes
            .values()
            .map(|node| {
                json!({
                    "id": node.sig_id,
                    "signature": node.signature,
                    "kind": node.kind.as_str(),
                    "sdk": node.is_sdk,
                })
            })
            .collect();
        let edges: Vec<_> = self
            .call_sites
            .iter()
            .map(|site| {
                json!({
                    "caller": site.caller,
                    "callee": site.callee,
                    "stmt": site.stmt,
                    "kind": site.kind.as_str(),
                })
            })
            .collect();
        json!({
            "entries": self.entries,
            "nodes": nodes,
            "edges": edges,
        })
        .to_string()
    }
}

/// Signature text of the synthetic entry root, mirroring the TypeScript `@dummyMain`.
pub const DUMMY_MAIN_SIGNATURE: &str = "@dummy/@dummyFile: @dummyClass.@dummyMain()";

fn virtual_node_key(index: usize) -> i32 {
    -((index as i32) + 1)
}

fn resolve_unresolved_signature(scene: &Scene, invoke: &crate::base::ir::InvokeExprData) -> String {
    if let Some(signature) = &invoke.signature {
        return signature.to_string_repr(&scene.registry);
    }
    let name = invoke.method_name.clone().unwrap_or_else(|| "unknown".to_string());
    format!("@%unk/%unk: %unk.{name}()")
}

fn sdk_method_ids(scene: &Scene) -> HashSet<i32> {
    let mut ids: HashSet<i32> = HashSet::new();
    for file in scene.get_sdk_files() {
        for class in file.get_classes(&scene.registry) {
            for method in class.get_methods(&scene.registry, true) {
                if let Some(sig_id) = method.get_method_sig_id() {
                    ids.insert(sig_id as i32);
                }
            }
        }
    }
    ids
}

fn edge_kind_of(scene: &Scene, invoke_kind_is_direct: bool, callee_id: i32, class_category_cache: &mut HashMap<i32, u32>) -> CallEdgeKind {
    if invoke_kind_is_direct {
        return CallEdgeKind::Direct;
    }
    let Some(method) = scene.get_method(callee_id as u32) else {
        return CallEdgeKind::Virtual;
    };
    let class_id = method.declaring_class_id;
    let category = match class_category_cache.get(&class_id) {
        Some(category) => *category,
        None => {
            let category = scene.get_class(class_id).map(|class| class.get_category()).unwrap_or(0);
            class_category_cache.insert(class_id, category);
            category
        }
    };
    if category == crate::model::ark_class::class_category::INTERFACE {
        CallEdgeKind::Interface
    } else {
        CallEdgeKind::Virtual
    }
}

pub fn build_call_graph(scene: &Scene) -> CallGraph {
    let mut graph = CallGraph::new();
    let sdk_ids = sdk_method_ids(scene);
    let mut class_category_cache: HashMap<i32, u32> = HashMap::new();
    let mut virtual_nodes: HashMap<String, i32> = HashMap::new();
    let mut virtual_count: usize = 0;
    {
        for class in scene.get_all_classes() {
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
                        let (invoke, is_direct) = match scene.ir_arena.value(value_id) {
                            ValueData::InstanceInvokeExpr { invoke, .. } => (invoke, false),
                            ValueData::StaticInvokeExpr { invoke } => (invoke, true),
                            ValueData::PtrInvokeExpr { invoke, .. } => {
                                let target_has_body = scene.get_method(invoke.method_sig_id.max(0) as u32).map(|method| method.get_body().is_some()).unwrap_or(false);
                                if invoke.method_sig_id < 0 || !target_has_body {
                                    continue;
                                }
                                (invoke, true)
                            }
                            _ => continue,
                        };
                        if invoke.method_sig_id < 0 {
                            let text = resolve_unresolved_signature(scene, invoke);
                            let callee_id = match virtual_nodes.get(&text) {
                                Some(id) => *id,
                                None => {
                                    let id = virtual_node_key(virtual_count);
                                    virtual_count += 1;
                                    graph.add_node_with(id, &text, CallGraphNodeKind::Virtual, false);
                                    virtual_nodes.insert(text, id);
                                    id
                                }
                            };
                            let kind = if is_direct { CallEdgeKind::Direct } else { CallEdgeKind::Virtual };
                            graph.add_call_site(caller_id, callee_id, stmt_id, kind);
                            continue;
                        }
                        let callee_id = invoke.method_sig_id;
                        let callee_text = scene
                            .registry
                            .method_sig_canonicalizer
                            .get(callee_id as usize)
                            .map(|signature| signature.to_string_repr(&scene.registry))
                            .unwrap_or_default();
                        graph.add_node_with(callee_id, &callee_text, CallGraphNodeKind::Real, sdk_ids.contains(&callee_id));
                        let kind = edge_kind_of(scene, is_direct, callee_id, &mut class_category_cache);
                        graph.add_call_site(caller_id, callee_id, stmt_id, kind);
                    }
                }
            }
        }
    }
    graph
}
