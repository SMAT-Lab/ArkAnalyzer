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

use arkanalyzer_core::config::SceneConfig;

use arkanalyzer_core::graph::call_graph::{CallGraph, build_call_graph};

use arkanalyzer_core::graph::rta::{RtaResult, collect_instantiated_classes, run_rta};

use arkanalyzer_core::scene::Scene;

#[test]
fn works_without_entry_method() {
    let scene = build_scene(NO_ENTRY_FIXTURE);
    assert_eq!(collect_instantiated_classes(&scene), vec!["Circle".to_string()]);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "%dflt.describe"), vec!["Circle.name".to_string()]);
}

#[test]
fn empty_scene_is_empty() {
    let scene = Scene::new();
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert!(result.instantiated_classes.is_empty());
    assert!(result.virtual_edges.is_empty());
}

const NO_ENTRY_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rta/project");

fn build_scene(project: &str) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn class_and_method(signature_text: &str) -> Option<String> {
    let paren = signature_text.find('(')?;
    let head = &signature_text[..paren];
    let dot = head.rfind('.')?;
    let start = head[..dot]
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$' || c == '%'))
        .map(|index| index + 1)
        .unwrap_or(0);
    Some(format!("{}.{}", &head[start..dot], &head[dot + 1..]))
}

fn dispatch_targets(result: &RtaResult, graph: &CallGraph, caller: &str) -> Vec<String> {
    let mut targets = Vec::new();
    for edge in &result.virtual_edges {
        let Some(caller_node) = graph.get_node(edge.caller) else {
            continue;
        };
        if class_and_method(&caller_node.signature).as_deref() != Some(caller) {
            continue;
        }
        if let Some(callee_node) = graph.get_node(edge.callee) {
            if let Some(name) = class_and_method(&callee_node.signature) {
                targets.push(name);
            }
        }
    }
    targets.sort();
    targets.dedup();
    targets
}
