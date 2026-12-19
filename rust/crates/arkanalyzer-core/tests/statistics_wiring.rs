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
use arkanalyzer_core::dfx::statistics::capture_memory;
use arkanalyzer_core::scene::Scene;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

fn build(enable_statistics: bool) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    config.options.enable_statistics = enable_statistics;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn statistics_are_off_by_default() {
    let scene = build(false);
    assert!(scene.statistics_report().is_none());
}

#[test]
fn build_records_the_stage_breakdown() {
    let mut scene = build(true);
    let report = scene.statistics_report().expect("report");
    assert!(report.starts_with("ArkAnalyzer Stage Statistics Report"), "{report}");
    for stage in ["builder:", "builderSdk:", "builderFiles:", "builderBodies:"] {
        assert!(report.contains(stage), "missing {stage} in {report}");
    }
    assert!(report.contains("signatures[post-build]"), "{report}");

    scene.infer_types(1);
    let report = scene.statistics_report().expect("report after infer");
    assert!(report.contains("inferTypes:"), "{report}");
    assert!(report.contains("signatures[post-infer]"), "{report}");
}

#[test]
fn statistics_can_be_rebuilt_from_scratch() {
    let mut scene = build(true);
    let first = scene.statistics_report().expect("report");
    assert!(first.contains("builder:"));

    scene.clear();
    assert!(scene.statistics_report().is_none());
}

#[test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rss_snapshots_are_available_on_this_platform() {
    let snapshot = capture_memory();
    assert!(snapshot.rss_mb > 0.0, "rss must be readable: {snapshot:?}");
}
