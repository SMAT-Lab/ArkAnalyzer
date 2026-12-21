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

use crate::model::ark_file::ArkFile;
use crate::scene::Scene;

fn dot_escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

fn node_id(index: usize) -> String {
    format!("n{index}")
}

#[doc(alias = "dumpModuleDepGraphDot")]
pub fn dump_module_dep_graph_dot(scene: &Scene) -> String {
    let mut out = String::from("digraph \"moduleDepGraph\" {\n");
    let Some(graph) = scene.get_module_dep_graph() else {
        out.push_str("}\n");
        return out;
    };
    for (&module_id, module) in graph.get_modules() {
        let label = if module.get_package_name().is_empty() || module.get_package_name() == module.get_module_name() {
            module.get_module_name().to_string()
        } else {
            format!("{}\\n{}", module.get_module_name(), module.get_package_name())
        };
        out.push_str(&format!("  {} [label=\"{}\"];\n", node_id(module_id as usize), dot_escape(&label)));
    }
    for (&module_id, _) in graph.get_modules() {
        for successor in graph.get_succ_module_ids(module_id) {
            let edge_type = graph.get_edge_type(module_id, successor).unwrap_or(crate::graph::module_dep_graph::DEPENDENCY_TYPE_DEPENDENCIES);
            let style = match edge_type {
                crate::graph::module_dep_graph::DEPENDENCY_TYPE_DYNAMIC => " [style=dashed]",
                crate::graph::module_dep_graph::DEPENDENCY_TYPE_DEV_DEPENDENCIES => " [style=dotted]",
                _ => "",
            };
            out.push_str(&format!("  {} -> {}{};\n", node_id(module_id as usize), node_id(successor as usize), style));
        }
    }
    out.push_str("}\n");
    out
}

#[doc(alias = "dumpFileDepGraphDot")]
pub fn dump_file_dep_graph_dot(scene: &Scene) -> String {
    let files = scene.get_files();
    let mut index_by_path: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (index, file) in files.iter().enumerate() {
        index_by_path.insert(file.get_absolute_file_path(), index);
    }
    let mut out = String::from("digraph \"fileDepGraph\" {\n");
    for (index, file) in files.iter().enumerate() {
        out.push_str(&format!("  {} [label=\"{}\"];\n", node_id(index), dot_escape(&file.get_name(&scene.registry))));
    }
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (index, file) in files.iter().enumerate() {
        for import in file.get_import_infos() {
            let Some(from) = import.get_from() else {
                continue;
            };
            let Some(target_index) = resolve_import_target(scene, file, from, &index_by_path) else {
                continue;
            };
            if target_index == index {
                continue;
            }
            edges.push((index, target_index));
        }
    }
    edges.sort_unstable();
    edges.dedup();
    for (from, to) in edges {
        out.push_str(&format!("  {} -> {};\n", node_id(from), node_id(to)));
    }
    out.push_str("}\n");
    out
}

fn resolve_import_target(scene: &Scene, file: &ArkFile, from: &str, index_by_path: &std::collections::HashMap<&str, usize>) -> Option<usize> {
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from)?;
    index_by_path.get(target.get_absolute_file_path()).copied()
}
