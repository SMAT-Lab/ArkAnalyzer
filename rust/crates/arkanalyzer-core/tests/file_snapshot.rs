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
use arkanalyzer_core::save::snapshot::{dump_file_snapshot, dump_scene_snapshot};
use arkanalyzer_core::scene::Scene;
use serde_json::Value;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(FIXTURE, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn file_snapshot_matches_the_scene_snapshot_slice() {
    let scene = build_scene();
    let scene_value: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene json");
    let file_ids: Vec<i64> = scene_value["files"]["id"].as_array().expect("file ids").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!file_ids.is_empty(), "fixture must contain project files");
    let scene_classes = scene_value["counts"]["classes"].as_u64().unwrap();
    let mut class_total = 0u64;
    for file_id in file_ids {
        let raw = dump_file_snapshot(&scene, file_id as i32).expect("file snapshot");
        let value: Value = serde_json::from_str(&raw).expect("file json");
        assert_eq!(value["counts"]["files"].as_u64().unwrap(), 1);
        let ids = value["files"]["id"].as_array().unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(ids[0].as_i64().unwrap(), file_id);
        let class_ids: Vec<i64> = value["classes"]["id"].as_array().unwrap().iter().filter_map(|id| id.as_i64()).collect();
        for declaring in value["classes"]["fileId"].as_array().unwrap() {
            assert_eq!(declaring.as_i64().unwrap(), file_id, "only classes of this file belong to the file snapshot");
        }
        for declaring in value["methods"]["classId"].as_array().unwrap() {
            assert!(class_ids.contains(&declaring.as_i64().unwrap()), "method class must be in the file snapshot");
        }
        class_total += value["counts"]["classes"].as_u64().unwrap();
    }
    assert_eq!(class_total, scene_classes, "file snapshots must partition the scene classes");
}

#[test]
fn missing_file_yields_none() {
    let scene = build_scene();
    assert!(dump_file_snapshot(&scene, -1).is_none());
    assert!(dump_file_snapshot(&scene, i32::MAX).is_none());
}
