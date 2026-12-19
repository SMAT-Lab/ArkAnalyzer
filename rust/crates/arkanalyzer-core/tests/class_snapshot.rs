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
use arkanalyzer_core::save::binary;
use arkanalyzer_core::save::snapshot::{dump_class_snapshot, dump_class_snapshot_binary, dump_scene_snapshot};
use arkanalyzer_core::scene::Scene;
use serde_json::Value;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn class_snapshot_contains_only_the_selected_class() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let class_ids: Vec<i64> = full["classes"]["id"].as_array().expect("classes").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!class_ids.is_empty());
    let target = class_ids[0] as i32;
    let raw = dump_class_snapshot(&scene, target).expect("class snapshot");
    let snapshot: Value = serde_json::from_str(&raw).expect("valid json");
    assert_eq!(snapshot["counts"]["classes"].as_u64().unwrap(), 1);
    assert_eq!(snapshot["classes"]["id"][0].as_i64().unwrap(), target as i64);
    for method_class in snapshot["methods"]["classId"].as_array().unwrap() {
        assert_eq!(method_class.as_i64().unwrap(), target as i64);
    }
    assert!(dump_class_snapshot(&scene, i32::MAX).is_none());
}

#[test]
fn class_binary_snapshot_round_trips_to_the_class_json() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let target = full["classes"]["id"][0].as_i64().unwrap() as i32;
    let json: Value = serde_json::from_str(&dump_class_snapshot(&scene, target).expect("class json")).expect("valid");
    let bytes = dump_class_snapshot_binary(&scene, target).expect("class binary");
    assert_eq!(&bytes[..4], b"ARKB");
    let decoded = binary::decode(&bytes).expect("decodable class snapshot");
    assert_eq!(decoded, json);
    assert!(dump_class_snapshot_binary(&scene, i32::MAX).is_none());
}
