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
use arkanalyzer_core::model::ark_file::ArkFile;
use arkanalyzer_core::save::binary;
use arkanalyzer_core::save::snapshot::{
    dump_file_snapshot, dump_file_snapshot_binary, dump_scene_snapshot, dump_scene_snapshot_binary, dump_scene_snapshot_filtered, dump_scene_snapshot_filtered_binary,
};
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
fn binary_snapshot_round_trips_to_the_json_snapshot() {
    let scene = build_scene();
    let json: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("json snapshot");
    let bytes = dump_scene_snapshot_binary(&scene, false);
    assert!(bytes.len() > 8, "binary snapshot must contain a header and a payload");
    assert_eq!(&bytes[..4], b"ARKB");
    assert_eq!(bytes[4], 1);
    let decoded = binary::decode(&bytes).expect("decodable snapshot");
    assert_eq!(decoded, json);
}

#[test]
fn decoder_rejects_corrupted_payloads() {
    let scene = build_scene();
    let mut bytes = dump_scene_snapshot_binary(&scene, false);
    assert!(binary::decode(&bytes).is_some());
    bytes.truncate(bytes.len() / 2);
    assert!(binary::decode(&bytes).is_none());
    let mut wrong_magic = dump_scene_snapshot_binary(&scene, false);
    wrong_magic[0] = b'X';
    assert!(binary::decode(&wrong_magic).is_none());
    assert!(binary::decode(b"").is_none());
}

#[test]
fn file_binary_snapshot_round_trips_to_the_file_json() {
    let scene = build_scene();
    let files: Vec<ArkFile> = scene.get_files();
    let file = files.first().expect("a project file");
    let json: Value = serde_json::from_str(&dump_file_snapshot(&scene, file.file_sig_id).expect("file json")).expect("valid");
    let bytes = dump_file_snapshot_binary(&scene, file.file_sig_id).expect("file binary");
    assert_eq!(&bytes[..4], b"ARKB");
    let decoded = binary::decode(&bytes).expect("decodable file snapshot");
    assert_eq!(decoded, json);
    assert!(dump_file_snapshot_binary(&scene, i32::MAX).is_none());
}

#[test]
fn filtered_binary_snapshot_decodes_to_the_filtered_scene() {
    let scene = build_scene();
    let json: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("scene json");
    let file_ids: Vec<i64> = json["files"]["id"].as_array().expect("file ids").iter().filter_map(|id| id.as_i64()).collect();
    assert!(!file_ids.is_empty());
    let selected = vec![file_ids[0] as i32];
    let encoded = dump_scene_snapshot_filtered_binary(&scene, false, &selected, &[]);
    let decoded = binary::decode(&encoded).expect("decodable filtered snapshot");
    let filtered: Value = serde_json::from_str(&dump_scene_snapshot_filtered(&scene, false, &selected, &[])).expect("filtered json");
    assert_eq!(decoded, filtered);
    assert_eq!(decoded["counts"]["files"].as_u64().unwrap(), 1);
}
