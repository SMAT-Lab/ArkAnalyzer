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

//! Call graph construction and rapid type analysis (RTA).

use crate::api::scene::Scene;

pub use arkanalyzer_core::graph::call_graph::{CallEdgeKind, CallGraph, CallGraphNode, CallGraphNodeKind, CallGraphStats, CallSite, ChaOptions, build_call_graph, build_cha_call_graph};
pub use arkanalyzer_core::graph::rta::{RtaEdge, RtaOptions, RtaOutcome, RtaResult, analyze_rta, apply_rta, build_rta_call_graph, pick_entries, run_rta};

/// Builds the class-hierarchy call graph for every project method.
pub fn cha_call_graph(scene: &Scene) -> CallGraph {
    build_cha_call_graph(scene, &ChaOptions::whole_project())
}

/// Builds the whole-project RTA call graph, keeping only instantiated targets.
pub fn rta_call_graph(scene: &Scene) -> CallGraph {
    build_rta_call_graph(scene, &RtaOptions::whole_project())
}

/// Builds the RTA call graph reachable from `entries` (`MethodSignature` ids).
pub fn rta_call_graph_from_entries(scene: &Scene, entries: Vec<i32>) -> CallGraph {
    build_rta_call_graph(scene, &RtaOptions::from_entries(entries))
}

/// Returns the call graph as Graphviz DOT, with edge kinds as labels.
pub fn call_graph_dot(graph: &CallGraph) -> String {
    graph.dump_dot()
}

/// Returns node, edge and kind counts for the call graph.
pub fn call_graph_stats(graph: &CallGraph) -> CallGraphStats {
    graph.stats()
}

/// Returns the call graph as JSON with `entries`, `nodes` and `edges`.
pub fn call_graph_json(graph: &CallGraph) -> String {
    graph.dump_json()
}
