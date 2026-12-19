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
use arkanalyzer_core::save::snapshot::{dump_file_snapshot, dump_scene_snapshot, dump_scene_snapshot_filtered};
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
fn filtering_by_one_file_matches_the_file_snapshot() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let file_ids: Vec<i64> = full["files"]["id"].as_array().expect("file ids").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!file_ids.is_empty());
    for file_id in file_ids {
        let filtered: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &[file_id as i32], &[])).expect("filtered");
        let single: Value = serde_json::from_str(&dump_file_snapshot(&scene, file_id as i32).expect("file snapshot")).expect("json");
        assert_eq!(filtered, single, "filtered scene snapshot must equal the single-file snapshot");
    }
}

#[test]
fn empty_filter_keeps_everything_and_unknown_ids_empty_it() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let unfiltered: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &[], &[])).expect("empty filter");
    assert_eq!(unfiltered, full);

    let empty: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &[i32::MAX], &[])).expect("unknown filter");
    for column in ["files", "classes", "methods", "fields", "imports", "exports"] {
        assert_eq!(empty["counts"][column].as_u64().unwrap(), 0, "{column} must be empty");
    }
}

#[test]
fn multiple_file_filter_keeps_only_their_classes() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let file_ids: Vec<i64> = full["files"]["id"].as_array().expect("file ids").iter().filter_map(|id| id.as_i64()).collect();
    if file_ids.len() < 2 {
        return;
    }
    let ids: Vec<i32> = file_ids.iter().take(2).map(|id| *id as i32).collect();
    let filtered: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &ids, &[])).expect("filtered");
    assert_eq!(filtered["counts"]["files"].as_u64().unwrap(), 2);
    for declaring in filtered["classes"]["fileId"].as_array().unwrap() {
        assert!(ids.contains(&(declaring.as_i64().unwrap() as i32)), "classes must belong to the selected files");
    }
}

#[test]
fn class_filter_keeps_only_the_selected_classes() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let class_ids: Vec<i64> = full["classes"]["id"].as_array().expect("class ids").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!class_ids.is_empty());
    let target = class_ids[0] as i32;
    let filtered: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &[], &[target])).expect("class filter");
    assert_eq!(filtered["counts"]["classes"].as_u64().unwrap(), 1);
    for id in filtered["classes"]["id"].as_array().unwrap() {
        assert_eq!(id.as_i64().unwrap(), target as i64);
    }
    let class_id = filtered["classes"]["id"][0].as_i64().unwrap();
    for declaring in filtered["methods"]["classId"].as_array().unwrap() {
        assert_eq!(declaring.as_i64().unwrap(), class_id, "only methods of the selected class");
    }
    for declaring in filtered["fields"]["classId"].as_array().unwrap() {
        assert_eq!(declaring.as_i64().unwrap(), class_id, "only fields of the selected class");
    }

    let empty: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &[], &[i32::MAX])).expect("unknown class");
    assert_eq!(empty["counts"]["classes"].as_u64().unwrap(), 0);
    assert_eq!(empty["counts"]["methods"].as_u64().unwrap(), 0);
}
