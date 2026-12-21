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
use arkanalyzer_core::save::snapshot::{dump_scene_snapshot, scene_snapshot_delta_binary, scene_snapshot_delta_value};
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
fn delta_returns_only_the_unknown_files_and_classes() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let file_ids: Vec<i64> = full["files"]["id"].as_array().expect("files").iter().filter_map(|id| id.as_i64()).collect();
    let class_ids: Vec<i64> = full["classes"]["id"].as_array().expect("classes").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!file_ids.is_empty() && !class_ids.is_empty());
    let known_file = file_ids[0] as i32;
    let known_class = class_ids[0] as i32;
    let delta = scene_snapshot_delta_value(&scene, false, &[known_file], &[known_class]);
    let delta_files: Vec<i64> = delta["files"]["id"].as_array().unwrap().iter().filter_map(|id| id.as_i64()).collect();
    let delta_classes: Vec<i64> = delta["classes"]["id"].as_array().unwrap().iter().filter_map(|id| id.as_i64()).collect();
    assert!(!delta_files.contains(&(known_file as i64)), "known file must be excluded");
    assert!(!delta_classes.contains(&(known_class as i64)), "known class must be excluded");
    for id in &delta_files {
        assert!(file_ids.contains(id));
    }
    let extra: Vec<i64> = class_ids.iter().copied().filter(|id| !delta_classes.contains(id)).collect();
    let mut merged = delta_classes.clone();
    merged.extend(extra);
    assert_eq!(merged.len(), class_ids.len());
    let empty = scene_snapshot_delta_value(
        &scene,
        false,
        &file_ids.iter().map(|id| *id as i32).collect::<Vec<_>>(),
        &class_ids.iter().map(|id| *id as i32).collect::<Vec<_>>(),
    );
    assert_eq!(empty["counts"]["files"].as_u64().unwrap(), 0);
    assert_eq!(empty["counts"]["classes"].as_u64().unwrap(), 0);
}

#[test]
fn delta_binary_snapshot_decodes_to_the_delta_json() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let file_ids: Vec<i64> = full["files"]["id"].as_array().unwrap().iter().filter_map(|id| id.as_i64()).collect();
    let known: Vec<i32> = file_ids.iter().take(1).map(|id| *id as i32).collect();
    let json = scene_snapshot_delta_value(&scene, false, &known, &[]);
    let bytes = scene_snapshot_delta_binary(&scene, false, &known, &[]);
    assert_eq!(&bytes[..4], b"ARKB");
    assert_eq!(binary::decode(&bytes).expect("decodable delta"), json);
}
