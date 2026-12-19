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
use arkanalyzer_core::dfx::statistics::{STAGE_BUILDER, STAGE_INFER_TYPES, StageStatistics};
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn records_named_stages_with_nesting() {
    let mut stats = StageStatistics::new(true);
    stats.start();
    stats.start_stage(STAGE_BUILDER);
    stats.start_stage(STAGE_INFER_TYPES);
    stats.end_stage();
    stats.end_stage();
    stats.count("files", 3);
    let stages = stats.get_stages();
    assert_eq!(stages.len(), 2);
    assert_eq!(stages[0].name, STAGE_INFER_TYPES);
    assert_eq!(stages[0].parent.as_deref(), Some(STAGE_BUILDER));
    assert_eq!(stages[1].name, STAGE_BUILDER);
    assert!(stages[1].duration_ms >= 0.0);
    assert_eq!(stats.get_custom_counters(), &[("files".to_string(), 3)]);
}

#[test]
fn repeated_stage_names_get_suffixes() {
    let mut stats = StageStatistics::new(true);
    stats.start();
    stats.start_stage(STAGE_INFER_TYPES);
    stats.end_stage();
    stats.start_stage(STAGE_INFER_TYPES);
    stats.end_stage();
    let names: Vec<&str> = stats.get_stages().iter().map(|stage| stage.name.as_str()).collect();
    assert_eq!(names, vec![STAGE_INFER_TYPES, "inferTypes#2"]);
}

#[test]
fn disabled_collector_records_nothing() {
    let mut stats = StageStatistics::new(false);
    stats.start();
    stats.start_stage(STAGE_BUILDER);
    stats.end_stage();
    stats.count("x", 1);
    assert!(stats.get_stages().is_empty());
    assert!(stats.get_custom_counters().is_empty());
    assert!(!stats.is_enabled());
}

#[test]
fn signature_snapshots_read_the_registry() {
    let scene = build();
    let mut stats = StageStatistics::new(true);
    stats.start();
    stats.record_signature_stats("post-build", &scene.registry);
    let snapshots = stats.get_signature_snapshots();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(snapshots[0].label, "post-build");
    assert!(snapshots[0].formal_file > 0);
    assert!(snapshots[0].formal_class > 0);
    assert!(stats.report_text().contains("signatures[post-build]"));
}
