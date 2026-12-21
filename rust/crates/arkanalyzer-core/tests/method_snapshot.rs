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
use arkanalyzer_core::save::snapshot::{dump_method_snapshot, dump_method_snapshot_binary, dump_scene_snapshot};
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
fn method_snapshot_keeps_exactly_one_method() {
    let scene = build_scene();
    let full: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene snapshot");
    let method_ids: Vec<i64> = full["methods"]["id"].as_array().expect("methods").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!method_ids.is_empty());
    let target = method_ids[0] as i32;
    let snapshot: Value = serde_json::from_str(&dump_method_snapshot(&scene, target).expect("method snapshot")).expect("valid");
    assert_eq!(snapshot["counts"]["methods"].as_u64().unwrap(), 1);
    assert_eq!(snapshot["methods"]["id"][0].as_i64().unwrap(), target as i64);
    for column in ["id", "name"] {
        assert_eq!(snapshot["methods"][column].as_array().unwrap().len(), 1);
    }
    let bytes = dump_method_snapshot_binary(&scene, target).expect("method binary");
    assert_eq!(&bytes[..4], b"ARKB");
    assert_eq!(binary::decode(&bytes).expect("decodable"), snapshot);
    assert!(dump_method_snapshot(&scene, i32::MAX).is_none());
}
