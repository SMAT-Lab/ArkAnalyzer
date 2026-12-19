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

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

use arkanalyzer::{CallEdgeKind, CallGraph, ChaOptions, RtaOptions, Scene, build_cha_call_graph, build_rta_call_graph, build_scene_config_from_project, pick_entries};
use serde_json::json;

use crate::cli::CgOpts;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Forward,
    Backward,
}

struct EdgeRow {
    src: String,
    dst: String,
    kind: &'static str,
}

struct CgResult {
    input: String,
    algorithm: String,
    format: String,
    direction: String,
    edges: String,
    entry: Vec<String>,
    reachable_from: Vec<String>,
    reachable: Vec<String>,
    nodes: Vec<String>,
    edges_data: Vec<EdgeRow>,
    stats: Option<serde_json::Value>,
}

fn resolve_method_ref(scene: &Scene, spec: &str) -> Option<u32> {
    let spec = spec.trim();
    let methods = scene.get_all_methods();
    for method in &methods {
        if let Some(signature) = method.get_signature(&scene.registry) {
            if signature.to_string_repr(&scene.registry) == spec {
                return method.get_method_sig_id();
            }
        }
    }
    if let Some((class_name, method_name)) = spec.split_once('.') {
        let mut hits: Vec<Option<u32>> = Vec::new();
        for method in &methods {
            if method.get_name(&scene.registry) != method_name {
                continue;
            }
            let class_matches = scene.get_class(method.declaring_class_id).map(|class| class.get_name(&scene.registry) == class_name).unwrap_or(false);
            if class_matches {
                hits.push(method.get_method_sig_id());
            }
        }
        if hits.len() == 1 {
            return hits[0];
        }
    }
    let mut hits: Vec<Option<u32>> = Vec::new();
    for method in &methods {
        if method.get_name(&scene.registry) == spec {
            hits.push(method.get_method_sig_id());
        }
    }
    if hits.len() == 1 {
        return hits[0];
    }
    None
}

fn method_signature_text(scene: &Scene, sig_id: u32) -> Option<String> {
    scene
        .get_method(sig_id)
        .and_then(|method| method.get_signature(&scene.registry))
        .map(|signature| signature.to_string_repr(&scene.registry))
}

fn edge_kind_name(kind: CallEdgeKind) -> &'static str {
    kind.as_str()
}

fn collect_edge_rows(graph: &CallGraph, filter: &str) -> Vec<EdgeRow> {
    let mut rows: Vec<EdgeRow> = Vec::new();
    for site in graph.get_call_sites() {
        let kind = edge_kind_name(site.kind);
        if filter != "all" && filter != kind {
            continue;
        }
        let src = graph.signature_of(site.caller).unwrap_or_default().to_string();
        let dst = graph.signature_of(site.callee).unwrap_or_default().to_string();
        if rows.iter().any(|row| row.src == src && row.dst == dst && row.kind == kind) {
            continue;
        }
        rows.push(EdgeRow { src, dst, kind });
    }
    rows
}

fn reachable_ids(rows: &[EdgeRow], starts: &[i32], direction: Direction, sig_to_id: &HashMap<String, i32>) -> HashSet<i32> {
    let mut forward: HashMap<i32, Vec<i32>> = HashMap::new();
    let mut backward: HashMap<i32, Vec<i32>> = HashMap::new();
    for row in rows {
        let (Some(&src), Some(&dst)) = (sig_to_id.get(&row.src), sig_to_id.get(&row.dst)) else {
            continue;
        };
        forward.entry(src).or_default().push(dst);
        backward.entry(dst).or_default().push(src);
    }
    let mut seen: HashSet<i32> = starts.iter().copied().collect();
    let mut queue: Vec<i32> = starts.to_vec();
    while let Some(current) = queue.pop() {
        let next = match direction {
            Direction::Forward => forward.get(&current),
            Direction::Backward => backward.get(&current),
        };
        let Some(next) = next else {
            continue;
        };
        for candidate in next {
            if seen.insert(*candidate) {
                queue.push(*candidate);
            }
        }
    }
    seen
}

fn build_graph(scene: &Scene, algorithm: &str, entries: &[u32]) -> CallGraph {
    let entries: Vec<i32> = entries.iter().map(|id| *id as i32).collect();
    match algorithm {
        "cha" => {
            if entries.is_empty() {
                build_cha_call_graph(scene, &ChaOptions::whole_project())
            } else {
                build_cha_call_graph(scene, &ChaOptions::from_entries(entries))
            }
        }
        _ => {
            if entries.is_empty() {
                build_rta_call_graph(scene, &RtaOptions::whole_project())
            } else {
                build_rta_call_graph(scene, &RtaOptions::from_entries(entries))
            }
        }
    }
}

fn analyze(opts: &CgOpts) -> Result<CgResult, String> {
    if !matches!(opts.algorithm.as_str(), "cha" | "rta") {
        return Err(format!("Invalid --algorithm: {} (expected cha | rta)", opts.algorithm));
    }
    if !matches!(opts.format.as_str(), "json" | "text" | "dot" | "csv") {
        return Err(format!("Invalid --format: {} (expected json | text | dot | csv)", opts.format));
    }
    if !matches!(opts.direction.as_str(), "forward" | "backward") {
        return Err(format!("Invalid --direction: {} (expected forward | backward)", opts.direction));
    }
    if !matches!(opts.edges.as_str(), "call" | "virtual" | "interface" | "all") {
        return Err(format!("Invalid --edges: {} (expected call | virtual | interface | all)", opts.edges));
    }
    if !Path::new(&opts.input).exists() {
        return Err(format!("project not found: {}", opts.input));
    }
    let mut config = build_scene_config_from_project(&opts.input, opts.ohos_sdk_home.as_deref(), None);
    if opts.stats {
        config.options.enable_statistics = true;
    }
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    if let Some(report) = scene.statistics_report() {
        eprintln!("{report}");
    }

    let mut entry_ids: Vec<u32> = Vec::new();
    for spec in &opts.entry {
        match resolve_method_ref(&scene, spec) {
            Some(id) => entry_ids.push(id),
            None => return Err(format!("cannot resolve entry method: {spec}")),
        }
    }
    let effective_entry_ids: Vec<i32> = if entry_ids.is_empty() {
        pick_entries(&scene).into_iter().collect()
    } else {
        entry_ids.iter().map(|id| *id as i32).collect()
    };
    let entry_signatures: Vec<String> = effective_entry_ids.iter().filter_map(|id| method_signature_text(&scene, *id as u32)).collect();
    let mut graph = build_graph(&scene, &opts.algorithm, &entry_ids);
    let entry_ids_i32: Vec<i32> = effective_entry_ids.clone();
    if !entry_ids_i32.is_empty() {
        graph.add_dummy_main(&entry_ids_i32);
    }

    let mut sig_to_id: HashMap<String, i32> = HashMap::new();
    let mut id_to_sig: HashMap<i32, String> = HashMap::new();
    for (id, node) in graph.get_nodes().iter() {
        sig_to_id.insert(node.signature.clone(), *id);
        id_to_sig.insert(*id, node.signature.clone());
    }
    let rows = collect_edge_rows(&graph, &opts.edges);

    let mut roots: Vec<String> = Vec::new();
    for spec in &opts.reachable_from {
        match resolve_method_ref(&scene, spec).and_then(|id| method_signature_text(&scene, id)) {
            Some(signature) => roots.push(signature),
            None => return Err(format!("cannot resolve reachable-from method: {spec}")),
        }
    }
    let start_ids: Vec<i32> = roots.iter().filter_map(|signature| sig_to_id.get(signature).copied()).collect();
    let direction = if opts.direction == "backward" { Direction::Backward } else { Direction::Forward };
    let reachable = if start_ids.is_empty() {
        HashSet::new()
    } else {
        reachable_ids(&rows, &start_ids, direction, &sig_to_id)
    };
    let edges_data: Vec<EdgeRow> = if reachable.is_empty() {
        rows
    } else {
        rows.into_iter()
            .filter(|row| {
                let src = sig_to_id.get(&row.src);
                let dst = sig_to_id.get(&row.dst);
                matches!((src, dst), (Some(src), Some(dst)) if reachable.contains(src) && reachable.contains(dst))
            })
            .collect()
    };
    let mut nodes: Vec<String> = if reachable.is_empty() {
        id_to_sig.values().cloned().collect()
    } else {
        reachable.iter().filter_map(|id| id_to_sig.get(id).cloned()).collect()
    };
    nodes.sort();
    let mut reachable_list: Vec<String> = reachable.iter().filter_map(|id| id_to_sig.get(id).cloned()).collect();
    reachable_list.sort();
    let stats = opts.stats.then(|| {
        let stats = graph.stats();
        json!({
            "nodes": stats.node_count,
            "edges": stats.edge_count,
            "directEdges": stats.direct_edges,
            "virtualEdges": stats.virtual_edges,
            "interfaceEdges": stats.interface_edges,
            "sdkNodes": stats.sdk_nodes,
            "virtualNodes": stats.virtual_nodes,
        })
    });

    Ok(CgResult {
        input: opts.input.clone(),
        algorithm: opts.algorithm.clone(),
        format: opts.format.clone(),
        direction: opts.direction.clone(),
        edges: opts.edges.clone(),
        entry: entry_signatures,
        reachable_from: roots,
        reachable: reachable_list,
        nodes,
        edges_data,
        stats,
    })
}

fn to_json(result: &CgResult) -> String {
    let edges: Vec<serde_json::Value> = result.edges_data.iter().map(|row| json!({"src": row.src, "dst": row.dst, "type": row.kind})).collect();
    let mut value = json!({
        "input": result.input,
        "algorithm": result.algorithm,
        "algorithmUsed": result.algorithm,
        "format": result.format,
        "direction": result.direction,
        "edges": result.edges,
        "entry": result.entry,
        "reachableFrom": result.reachable_from,
        "reachable": result.reachable,
        "nodes": result.nodes,
        "edgeCount": result.edges_data.len(),
        "edgesData": edges,
    });
    if let Some(stats) = &result.stats {
        value["stats"] = stats.clone();
    }
    value.to_string()
}

fn to_text(result: &CgResult) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("algorithm: {} (used: {})", result.algorithm, result.algorithm));
    lines.push(format!("edges-filter: {}", result.edges));
    lines.push(format!("nodes: {}, edges: {}", result.nodes.len(), result.edges_data.len()));
    if !result.reachable_from.is_empty() {
        lines.push(format!("reachable-from ({}):", result.direction));
        for signature in &result.reachable_from {
            lines.push(format!("  - {signature}"));
        }
        lines.push("reachable-set:".to_string());
        for signature in &result.reachable {
            lines.push(format!("  - {signature}"));
        }
    }
    lines.push("edges:".to_string());
    for row in &result.edges_data {
        lines.push(format!("  {} -> {} [{}]", row.src, row.dst, row.kind));
    }
    lines.join("\n")
}

fn to_dot(result: &CgResult) -> String {
    let mut lines: Vec<String> = vec!["digraph CG {".to_string()];
    for row in &result.edges_data {
        lines.push(format!("  \"{}\" -> \"{}\" [label=\"{}\"];", row.src, row.dst, row.kind));
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn to_csv(result: &CgResult) -> String {
    let mut lines: Vec<String> = vec!["src,dst,type".to_string()];
    for row in &result.edges_data {
        lines.push(format!("\"{}\",\"{}\",{}", row.src.replace('"', "\"\""), row.dst.replace('"', "\"\""), row.kind));
    }
    lines.join("\n")
}

pub fn run(opts: CgOpts) -> ExitCode {
    let result = match analyze(&opts) {
        Ok(result) => result,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let content = match opts.format.as_str() {
        "json" => to_json(&result),
        "text" => to_text(&result),
        "dot" => to_dot(&result),
        _ => to_csv(&result),
    };
    if opts.output == "stdout" {
        println!("{content}");
        return ExitCode::SUCCESS;
    }
    if let Some(parent) = Path::new(&opts.output).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&opts.output, format!("{content}\n")).is_err() {
        eprintln!("cannot write {}", opts.output);
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
