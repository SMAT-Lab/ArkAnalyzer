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
use arkanalyzer_core::graph::pta::config::PointerAnalysisConfig;
use arkanalyzer_core::graph::pta::glue::pointer_analysis_for_method;
use arkanalyzer_core::save::binary;
use arkanalyzer_core::save::snapshot::{dump_pta_snapshot, dump_pta_snapshot_binary};
use arkanalyzer_core::scene::Scene;
use serde_json::Value;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pta/project");

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(FIXTURE, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn entry_signature(scene: &Scene) -> i32 {
    let graph = build_call_graph(scene);
    *graph
        .get_nodes()
        .iter()
        .find(|(_, node)| node.signature.contains("entry()"))
        .map(|(id, _)| id)
        .expect("entry method in the call graph")
}

#[test]
fn pta_snapshot_is_columnar_and_csr_consistent() {
    let scene = build_scene();
    let signature = entry_signature(&scene);
    let out_dir = std::env::temp_dir().join(format!("pta-snapshot-{}", std::process::id()));
    let config = PointerAnalysisConfig::create(2, out_dir).expect("config");
    let outcome = pointer_analysis_for_method(&scene, &build_call_graph(&scene), signature, &config).expect("analysis");
    let raw = dump_pta_snapshot(&scene, &outcome.analysis, false);
    let value: Value = serde_json::from_str(&raw).expect("valid json");
    let binary_snapshot = dump_pta_snapshot_binary(&scene, &outcome.analysis, false);
    assert_eq!(&binary_snapshot[..4], b"ARKB");
    assert_eq!(binary::decode(&binary_snapshot).expect("decodable"), value);

    let method_ids = value["methods"]["id"].as_array().expect("method ids");
    let method_names = value["methods"]["name"].as_array().expect("method names");
    assert!(!method_ids.is_empty(), "{raw}");
    assert_eq!(method_ids.len(), method_names.len());

    let local_methods = value["locals"]["method"].as_array().expect("local methods");
    let local_names = value["locals"]["name"].as_array().expect("local names");
    let local_ids = value["locals"]["id"].as_array().expect("local ids");
    let pts_counts = value["locals"]["pts_count"].as_array().expect("pts counts");
    assert_eq!(local_methods.len(), local_names.len());
    assert_eq!(local_methods.len(), local_ids.len());
    assert_eq!(local_methods.len(), pts_counts.len());
    assert!(!local_methods.is_empty(), "{raw}");

    let offsets = value["points_to"]["offsets"].as_array().expect("offsets");
    let nodes = value["points_to"]["nodes"].as_array().expect("nodes");
    assert_eq!(offsets.len(), local_methods.len() + 1);
    assert_eq!(offsets[0].as_u64().unwrap(), 0);
    let mut previous = 0u64;
    for offset in offsets {
        let current = offset.as_u64().unwrap();
        assert!(current >= previous, "offsets must be monotonic: {raw}");
        previous = current;
    }
    assert_eq!(previous, nodes.len() as u64, "final offset must cover the node array");
    let total_from_counts: u64 = pts_counts.iter().map(|count| count.as_u64().unwrap_or(0)).sum();
    assert_eq!(total_from_counts, nodes.len() as u64);

    let method_id_set: Vec<i64> = method_ids.iter().filter_map(|id| id.as_i64()).collect();
    for local_method in local_methods {
        assert!(method_id_set.contains(&local_method.as_i64().unwrap()), "local must reference a listed method: {raw}");
    }
    assert_eq!(value["counts"]["methods"].as_u64().unwrap(), method_ids.len() as u64);
    assert_eq!(value["counts"]["locals"].as_u64().unwrap(), local_methods.len() as u64);
    assert_eq!(value["counts"]["points_to"].as_u64().unwrap(), nodes.len() as u64);
    assert!(value["counts"]["pag_nodes"].as_u64().unwrap() > 0);
    for counter in ["processed_addr", "processed_copy", "processed_this", "processed_load", "processed_write", "iterations"] {
        assert!(value["counts"][counter].as_u64().is_some(), "missing {counter}");
    }
}
