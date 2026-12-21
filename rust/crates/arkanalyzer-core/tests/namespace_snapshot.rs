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
use arkanalyzer_core::save::snapshot::{dump_namespace_snapshot, dump_namespace_snapshot_binary};
use arkanalyzer_core::scene::Scene;
use serde_json::Value;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

#[test]
fn namespace_snapshot_keeps_only_its_classes() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let namespace_ids: Vec<i32> = (0..scene.registry.namespace_sig_canonicalizer.size() as i32)
        .filter(|id| scene.registry.namespace_sig_canonicalizer.get_model(*id as usize).is_some())
        .collect();
    let mut checked = 0;
    for namespace_id in namespace_ids {
        let namespace = scene.registry.namespace_sig_canonicalizer.get_model(namespace_id as usize).expect("namespace");
        let class_count = namespace.get_classes(&scene.registry).len();
        if class_count == 0 {
            continue;
        }
        let snapshot: Value = serde_json::from_str(&dump_namespace_snapshot(&scene, namespace_id).expect("namespace snapshot")).expect("valid");
        assert_eq!(snapshot["counts"]["classes"].as_u64().unwrap() as usize, class_count);
        let bytes = dump_namespace_snapshot_binary(&scene, namespace_id).expect("binary");
        assert_eq!(&bytes[..4], b"ARKB");
        assert_eq!(binary::decode(&bytes).expect("decodable"), snapshot);
        checked += 1;
    }
    assert!(checked > 0);
    assert!(dump_namespace_snapshot(&scene, i32::MAX).is_none());
}
