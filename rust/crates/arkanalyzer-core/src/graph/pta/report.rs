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

//! Text and JSON reports for a solved pointer analysis.

use serde_json::{Value, json};

use crate::graph::pta::pointer_analysis::PointerAnalysis;
use crate::scene::Scene;

fn method_rows(scene: &Scene, analysis: &PointerAnalysis) -> Vec<Value> {
    let mut rows = Vec::new();
    for method in scene.get_all_methods() {
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let mut locals: Vec<Value> = Vec::new();
        for (local, local_id) in body.get_locals().iter(&scene.ir_arena.strings) {
            let count: usize = analysis
                .pag()
                .nodes_by_value_id(*local_id)
                .into_iter()
                .map(|node| analysis.pag().get_node(node).map(|node| node.get_point_to().count()).unwrap_or(0))
                .sum();
            if count > 0 {
                locals.push(json!({ "local": local, "pts": count }));
            }
        }
        if !locals.is_empty() {
            rows.push(json!({ "func": method.get_name(&scene.registry), "locals": locals }));
        }
    }
    rows
}

pub fn pta_report_json(scene: &Scene, analysis: &PointerAnalysis, mode: &str) -> String {
    let stat = analysis.stat();
    let result = json!({
        "mode": mode,
        "nodes": analysis.pag().node_count(),
        "edges": analysis.pag().edges().len(),
        "stats": {
            "processedAddr": stat.processed_addr,
            "processedCopy": stat.processed_copy,
            "processedThis": stat.processed_this,
            "processedLoad": stat.processed_load,
            "processedWrite": stat.processed_write,
            "iterations": stat.iter_times,
        },
        "locals": method_rows(scene, analysis),
    });
    result.to_string()
}

pub fn pta_report_text(scene: &Scene, analysis: &PointerAnalysis, mode: &str) -> String {
    let mut lines = vec![format!("mode: {mode}"), format!("nodes: {}, edges: {}", analysis.pag().node_count(), analysis.pag().edges().len())];
    for row in method_rows(scene, analysis) {
        lines.push(format!("{}:", row["func"].as_str().unwrap_or("")));
        if let Some(locals) = row["locals"].as_array() {
            for local in locals {
                lines.push(format!("  {} -> {}", local["local"].as_str().unwrap_or(""), local["pts"]));
            }
        }
    }
    lines.join("\n")
}
