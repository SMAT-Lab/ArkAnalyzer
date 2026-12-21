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

use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::names::source::CONSTRUCTOR_NAME;
use crate::graph::call_graph::CallEdgeKind;
use crate::graph::call_graph::CallGraph;
use crate::graph::rta::{
    ClassInfo, ClassKey, InvokeKind, base_is_this, build_class_info, callee_identity, class_of_key, compute_descendants, ensure_graph_node, function_sig_of_type, invoke_data_of, invoke_of_stmt,
    is_sdk_method, value_type_id,
};
use crate::model::ark_class::class_category;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct ChaOptions {
    pub entries: Vec<i32>,
    pub whole_project: bool,
    pub display_generated_method: bool,
}

impl ChaOptions {
    pub fn whole_project() -> Self {
        Self {
            entries: Vec::new(),
            whole_project: true,
            display_generated_method: false,
        }
    }

    pub fn from_entries(entries: Vec<i32>) -> Self {
        Self {
            entries,
            whole_project: false,
            display_generated_method: false,
        }
    }
}

struct ChaCallSite {
    caller: i32,
    callee: i32,
    stmt: u32,
    kind: CallEdgeKind,
}

fn add_cha_edge(scene: &Scene, graph: &mut CallGraph, queue: &mut Vec<i32>, processed: &HashSet<i32>, call_site: ChaCallSite, display_generated_method: bool) {
    let ChaCallSite { caller, callee, stmt, kind } = call_site;
    if callee < 0 {
        return;
    }
    ensure_graph_node(scene, graph, callee);
    let Some(method) = scene.get_method(callee as u32) else {
        return;
    };
    if !(display_generated_method || !method.is_generated()) {
        return;
    }
    graph.add_call_site(caller, callee, stmt, kind);
    if !processed.contains(&callee) && !is_sdk_method(scene, callee) {
        queue.push(callee);
    }
}

fn cha_edge_kind(scene: &Scene, class_id: i32) -> CallEdgeKind {
    match scene.get_class(class_id) {
        Some(class) if class.get_category() == class_category::INTERFACE => CallEdgeKind::Interface,
        _ => CallEdgeKind::Virtual,
    }
}

#[doc(alias = "buildChaCallGraph")]
pub fn build_cha_call_graph(scene: &Scene, options: &ChaOptions) -> CallGraph {
    let info = build_class_info(scene);
    let mut graph = CallGraph::new();
    let mut descendant_cache: HashMap<ClassKey, Vec<ClassKey>> = HashMap::new();
    let mut processed: HashSet<i32> = HashSet::new();
    let mut queue: Vec<i32> = Vec::new();
    {
        let mut context = ChaScanContext {
            scene,
            options,
            info: &info,
            graph: &mut graph,
            queue: &mut queue,
            processed: &mut processed,
            descendant_cache: &mut descendant_cache,
        };
        initialize_cha_worklist(&mut context);
        while let Some(method_id) = context.queue.pop() {
            process_cha_method(&mut context, method_id);
        }
    }
    if !options.whole_project {
        graph.set_entries(options.entries.clone());
    }
    graph
}

struct ChaScanContext<'a> {
    scene: &'a Scene,
    options: &'a ChaOptions,
    info: &'a ClassInfo,
    graph: &'a mut CallGraph,
    queue: &'a mut Vec<i32>,
    processed: &'a mut HashSet<i32>,
    descendant_cache: &'a mut HashMap<ClassKey, Vec<ClassKey>>,
}

fn initialize_cha_worklist(context: &mut ChaScanContext<'_>) {
    if context.options.whole_project {
        for method in context.scene.get_methods() {
            if let Some(sig_id) = method.get_method_sig_id() {
                let sig_id = sig_id as i32;
                ensure_graph_node(context.scene, context.graph, sig_id);
                context.queue.push(sig_id);
            }
        }
    } else {
        for &entry in &context.options.entries {
            ensure_graph_node(context.scene, context.graph, entry);
            context.queue.push(entry);
        }
    }
}

fn process_cha_method(context: &mut ChaScanContext<'_>, method_id: i32) {
    if !context.processed.insert(method_id) {
        return;
    }
    if is_sdk_method(context.scene, method_id) {
        return;
    }
    let Some(method) = context.scene.get_method(method_id as u32) else {
        return;
    };
    let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
        return;
    };
    let Some(cfg) = context.scene.cfgs.get(cfg_id as usize) else {
        return;
    };
    let stmt_class_id = method.declaring_class_id;
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let stmt = stmt_id.get();
            let Some((invoke_kind, value_id)) = invoke_of_stmt(context.scene, stmt) else {
                continue;
            };
            let Some(invoke) = invoke_data_of(context.scene, value_id) else {
                continue;
            };
            process_cha_argument_edges(context, method_id, stmt, invoke);
            process_cha_invoke_edges(context, method_id, stmt_class_id, stmt, invoke_kind, value_id, invoke);
        }
    }
}

fn process_cha_argument_edges(context: &mut ChaScanContext<'_>, method_id: i32, stmt: u32, invoke: &crate::base::ir::InvokeExprData) {
    for &arg in context.scene.ir_arena.invoke_args_of(invoke) {
        if let Some(type_id) = value_type_id(context.scene, arg.get()) {
            if let Some(fn_sig) = function_sig_of_type(context.scene, type_id) {
                let kind = context
                    .scene
                    .get_method(fn_sig as u32)
                    .map(|method| cha_edge_kind(context.scene, method.declaring_class_id))
                    .unwrap_or(CallEdgeKind::Virtual);
                add_cha_edge(
                    context.scene,
                    context.graph,
                    context.queue,
                    context.processed,
                    ChaCallSite {
                        caller: method_id,
                        callee: fn_sig,
                        stmt,
                        kind,
                    },
                    context.options.display_generated_method,
                );
            }
        }
    }
}

fn process_cha_invoke_edges(context: &mut ChaScanContext<'_>, method_id: i32, stmt_class_id: i32, stmt: u32, invoke_kind: InvokeKind, value_id: u32, invoke: &crate::base::ir::InvokeExprData) {
    if invoke.method_sig_id < 0 {
        return;
    }
    let Some(callee_method) = context.scene.get_method(invoke.method_sig_id as u32) else {
        return;
    };
    let callee_sig = invoke.method_sig_id;
    let declare_class_id = callee_method.declaring_class_id;
    let method_name = callee_method.get_name(&context.scene.registry);
    let super_invoke = match context.scene.ir_arena.value(ValueId::from(value_id)) {
        ValueData::InstanceInvokeExpr { base, .. } => base_is_this(context.scene, base.get()) && declare_class_id != stmt_class_id,
        _ => false,
    };
    let force_non_virtual = callee_method.base.is_private() || method_name == CONSTRUCTOR_NAME || super_invoke;
    if add_cha_direct_invoke_edge(context, method_id, stmt, callee_sig, declare_class_id, invoke_kind, force_non_virtual) {
        return;
    }
    let Some((declaring_key, _, _)) = callee_identity(context.scene, context.info, callee_sig) else {
        return;
    };
    let candidates = cha_descendant_candidates(context, declaring_key);
    for candidate in candidates {
        process_cha_candidate(context, method_id, stmt, declaring_key, &method_name, candidate);
    }
}

fn add_cha_direct_invoke_edge(context: &mut ChaScanContext<'_>, method_id: i32, stmt: u32, callee_sig: i32, declare_class_id: i32, invoke_kind: InvokeKind, force_non_virtual: bool) -> bool {
    if invoke_kind != InvokeKind::Static && !force_non_virtual {
        return false;
    }
    let kind = if invoke_kind == InvokeKind::Static {
        CallEdgeKind::Direct
    } else {
        cha_edge_kind(context.scene, declare_class_id)
    };
    add_cha_edge(
        context.scene,
        context.graph,
        context.queue,
        context.processed,
        ChaCallSite {
            caller: method_id,
            callee: callee_sig,
            stmt,
            kind,
        },
        context.options.display_generated_method,
    );
    true
}

fn cha_descendant_candidates(context: &mut ChaScanContext<'_>, declaring_key: ClassKey) -> Vec<ClassKey> {
    match context.descendant_cache.get(&declaring_key) {
        Some(cached) => cached.clone(),
        None => {
            let computed = compute_descendants(declaring_key, context.info);
            context.descendant_cache.insert(declaring_key, computed.clone());
            computed
        }
    }
}

fn process_cha_candidate(context: &mut ChaScanContext<'_>, method_id: i32, stmt: u32, declaring_key: ClassKey, method_name: &str, candidate: ClassKey) {
    let Some(class) = class_of_key(context.scene, context.info, candidate) else {
        return;
    };
    let Some(possible) = class.get_method_with_name(&context.scene.registry, method_name) else {
        return;
    };
    if possible.is_generated() && candidate != declaring_key {
        return;
    }
    if possible.base.is_abstract() {
        return;
    }
    let Some(target_sig) = possible.get_method_sig_id() else {
        return;
    };
    let kind = cha_edge_kind(context.scene, class.class_sig_id);
    add_cha_edge(
        context.scene,
        context.graph,
        context.queue,
        context.processed,
        ChaCallSite {
            caller: method_id,
            callee: target_sig as i32,
            stmt,
            kind,
        },
        context.options.display_generated_method,
    );
}
