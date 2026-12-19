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

mod callbacks;
mod hierarchy;
mod model;
mod solve;

use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::graph::call_graph::CallEdgeKind;
use crate::graph::call_graph::CallGraph;
use crate::graph::call_graph::CallGraphNodeKind;
use crate::graph::call_graph::build_call_graph;
use crate::model::ark_class::class_category;
use crate::scene::Scene;
use hierarchy::class_name_of_type;

pub use crate::graph::cha::{ChaOptions, build_cha_call_graph};
pub(in crate::graph) use callbacks::{base_is_this, class_of_key, ensure_graph_node, function_sig_of_type, invoke_data_of, invoke_of_stmt, value_type_id};
pub use hierarchy::pick_entries;
pub(in crate::graph) use hierarchy::{build_class_info, callee_identity, compute_descendants, is_sdk_method};
pub(in crate::graph) use model::{ClassInfo, ClassKey, InvokeKind};
pub use model::{RtaEdge, RtaOptions, RtaOutcome, RtaResult};
pub use solve::analyze_rta;

pub fn run_rta(scene: &Scene, call_graph: &CallGraph) -> RtaResult {
    analyze_rta(scene, call_graph, &RtaOptions::whole_project()).result
}

#[doc(alias = "buildRtaCallGraph")]
pub fn build_rta_call_graph(scene: &Scene, options: &RtaOptions) -> CallGraph {
    let static_graph = build_call_graph(scene);
    analyze_rta(scene, &static_graph, options).call_graph
}

pub fn apply_rta(scene: &Scene, call_graph: &mut CallGraph, result: &RtaResult) {
    for edge in &result.virtual_edges {
        if call_graph.get_node(edge.callee).is_none() {
            let text = scene
                .get_method(edge.callee as u32)
                .and_then(|method| method.get_signature(&scene.registry))
                .map(|signature| signature.to_string_repr(&scene.registry))
                .unwrap_or_default();
            call_graph.add_node_with(edge.callee, &text, CallGraphNodeKind::Real, false);
        }
        let kind = match scene.get_method(edge.callee as u32) {
            Some(method) => match scene.get_class(method.declaring_class_id) {
                Some(class) if class.get_category() == class_category::INTERFACE => CallEdgeKind::Interface,
                _ => CallEdgeKind::Virtual,
            },
            None => CallEdgeKind::Virtual,
        };
        call_graph.add_call_site(edge.caller, edge.callee, edge.stmt, kind);
    }
}

pub fn collect_instantiated_classes(scene: &Scene) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for value in &scene.ir_arena.values {
        let ValueData::NewExpr { class_type_id } = value else {
            continue;
        };
        let Some(name) = class_name_of_type(scene, *class_type_id) else {
            continue;
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort();
    names
}

pub fn count_dispatch_sites(scene: &Scene) -> usize {
    let mut count = 0;
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for method in class.get_methods(&scene.registry, true) {
                count += count_method_dispatch_sites(scene, &method);
            }
        }
    }
    count
}

fn count_method_dispatch_sites(scene: &Scene, method: &crate::model::ark_method::ArkMethod) -> usize {
    let Some(body) = method.get_body() else {
        return 0;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return 0;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return 0;
    };
    let mut count = 0;
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let value = match scene.ir_arena.stmt(stmt_id).kind {
                StmtKind::Invoke { invoke_expr } => invoke_expr,
                StmtKind::Assign { right, .. } => right,
                _ => continue,
            };
            let ValueData::InstanceInvokeExpr { invoke, .. } = scene.ir_arena.value(value) else {
                continue;
            };
            if invoke.method_sig_id < 0 {
                count += 1;
            }
        }
    }
    count
}
