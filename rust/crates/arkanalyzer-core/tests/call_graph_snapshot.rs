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
use arkanalyzer_core::graph::call_graph::build_call_graph;
use arkanalyzer_core::save::binary;
use arkanalyzer_core::save::snapshot::{dump_call_graph_snapshot, dump_call_graph_snapshot_binary};
use arkanalyzer_core::scene::Scene;
use serde_json::Value;

fn build_scene() -> (Scene, std::path::PathBuf) {
    static NEXT_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("aa_cg_snapshot_{}_{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "function callee(): void {\n}\nfunction caller(): void {\n  callee();\n}\ncaller();\n").unwrap();
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    (scene, root)
}

#[test]
fn call_graph_snapshot_is_columnar_and_consistent() {
    let (scene, root) = build_scene();
    let graph = build_call_graph(&scene);
    let raw = dump_call_graph_snapshot(&scene, &graph, false);
    let value: Value = serde_json::from_str(&raw).expect("valid json");
    let binary_snapshot = dump_call_graph_snapshot_binary(&scene, &graph, false);
    assert_eq!(&binary_snapshot[..4], b"ARKB");
    assert_eq!(binary::decode(&binary_snapshot).expect("decodable"), value);
    let nodes = value["nodes"]["id"].as_array().expect("node ids");
    let signatures = value["nodes"]["signature"].as_array().expect("signatures");
    let names = value["nodes"]["name"].as_array().expect("names");
    assert!(!nodes.is_empty(), "{raw}");
    assert_eq!(nodes.len(), signatures.len());
    assert_eq!(nodes.len(), names.len());
    assert!(names.iter().any(|name| name == "caller"), "{raw}");
    assert!(names.iter().any(|name| name == "callee"), "{raw}");

    let callers = value["edges"]["caller"].as_array().expect("edge callers");
    let callees = value["edges"]["callee"].as_array().expect("edge callees");
    let kinds = value["edges"]["kind"].as_array().expect("edge kinds");
    assert_eq!(callers.len(), callees.len());
    assert_eq!(callers.len(), kinds.len());
    let ids: Vec<i64> = nodes.iter().filter_map(|id| id.as_i64()).collect();
    for caller in callers {
        assert!(ids.contains(&caller.as_i64().unwrap()), "edge caller must be a node: {raw}");
    }
    for callee in callees {
        assert!(ids.contains(&callee.as_i64().unwrap()), "edge callee must be a node: {raw}");
    }
    assert_eq!(value["counts"]["nodes"].as_u64().unwrap(), nodes.len() as u64);
    assert_eq!(value["counts"]["edges"].as_u64().unwrap(), callers.len() as u64);
    let project_nodes = value["counts"]["project_nodes"].as_u64().unwrap();
    assert!(project_nodes >= 2 && project_nodes <= nodes.len() as u64, "{raw}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn call_graph_snapshot_skips_sdk_nodes_by_default() {
    let (scene, root) = build_scene();
    let graph = build_call_graph(&scene);
    let project_only: Value = serde_json::from_str(&dump_call_graph_snapshot(&scene, &graph, false)).unwrap();
    let with_sdk: Value = serde_json::from_str(&dump_call_graph_snapshot(&scene, &graph, true)).unwrap();
    let project_nodes = project_only["counts"]["nodes"].as_u64().unwrap();
    let all_nodes = with_sdk["counts"]["nodes"].as_u64().unwrap();
    assert!(all_nodes >= project_nodes);
    let _ = std::fs::remove_dir_all(root);
}
