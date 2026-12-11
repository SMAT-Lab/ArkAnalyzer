use crate::base::ir::{StmtKind, ValueData};
use crate::graph::call_graph::CallGraph;
use crate::scene::Scene;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct RtaResult {
    pub instantiated_classes: Vec<String>,
    pub virtual_edges: Vec<(i32, i32)>,
}

impl RtaResult {
    pub fn has_virtual_edge(&self, caller: i32, callee: i32) -> bool {
        self.virtual_edges.contains(&(caller, callee))
    }
}

fn class_name_of_type(scene: &Scene, type_id: u32) -> Option<String> {
    use crate::base::r#type::TypeData;
    let TypeData::Class { class_sig_id, temp_sig_id, .. } = scene.registry.type_canonicalizer.get(type_id)? else {
        return None;
    };
    if let Some(temp_id) = temp_sig_id {
        if let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize) {
            return Some(signature.class_name.clone());
        }
    }
    if class_sig_id > 0 {
        return scene.registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone());
    }
    None
}

pub fn collect_instantiated_classes(scene: &Scene) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for value in &scene.ir_arena.values {
        if let ValueData::NewExpr { class_type_id } = value {
            if let Some(name) = class_name_of_type(scene, *class_type_id) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names.sort();
    names
}

pub fn run_rta(scene: &Scene, call_graph: &CallGraph) -> RtaResult {
    let instantiated = collect_instantiated_classes(scene);
    let mut method_by_class_and_name: HashMap<(String, String), Vec<i32>> = HashMap::new();
    let mut super_of: HashMap<String, String> = HashMap::new();
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            let class_name = class.get_name(&scene.registry);
            let super_name = class.get_super_class_name();
            if !super_name.is_empty() {
                super_of.insert(class_name.clone(), super_name);
            }
            for method in class.get_methods(&scene.registry, true) {
                let Some(sig_id) = method.get_method_sig_id() else {
                    continue;
                };
                method_by_class_and_name.entry((class_name.clone(), method.get_name(&scene.registry))).or_default().push(sig_id as i32);
            }
        }
    }
    let mut virtual_edges: Vec<(i32, i32)> = Vec::new();
    for (&callee_id, text) in call_graph.get_nodes() {
        let Some((declaring_class, method_name)) = split_signature(text) else {
            continue;
        };
        for caller_site in call_graph.get_callers(callee_id) {
            for candidate in &instantiated {
                if candidate == &declaring_class {
                    continue;
                }
                if !extends(scene, candidate, &declaring_class, &super_of) {
                    continue;
                }
                let Some(targets) = method_by_class_and_name.get(&(candidate.clone(), method_name.clone())) else {
                    continue;
                };
                for &target in targets {
                    if target == callee_id {
                        continue;
                    }
                    virtual_edges.push((caller_site.caller, target));
                }
            }
        }
    }
    virtual_edges.sort_unstable();
    virtual_edges.dedup();
    RtaResult {
        instantiated_classes: instantiated,
        virtual_edges,
    }
}

fn split_signature(text: &str) -> Option<(String, String)> {
    let after_colon = text.rsplit(": ").next()?;
    let dot = after_colon.find('.')?;
    let class_name = after_colon[..dot].to_string();
    let rest = &after_colon[dot + 1..];
    let paren = rest.find('(')?;
    Some((class_name, rest[..paren].to_string()))
}

fn extends(scene: &Scene, candidate: &str, base: &str, super_of: &HashMap<String, String>) -> bool {
    let mut current = candidate.to_string();
    let mut guard = 0;
    while let Some(parent) = super_of.get(&current) {
        if parent == base {
            return true;
        }
        current = parent.clone();
        guard += 1;
        if guard > 32 {
            break;
        }
    }
    let _ = scene;
    false
}

pub fn count_dispatch_sites(scene: &Scene) -> usize {
    let mut count = 0;
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for method in class.get_methods(&scene.registry, true) {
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
                        let value = match scene.ir_arena.stmt(stmt_id).kind {
                            StmtKind::Invoke { invoke_expr } => invoke_expr,
                            StmtKind::Assign { right, .. } => right,
                            _ => continue,
                        };
                        if let ValueData::InstanceInvokeExpr { invoke, .. } = scene.ir_arena.value(value) {
                            if invoke.method_sig_id < 0 {
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    count
}
