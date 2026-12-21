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

use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use std::path::Path;

fn build(enable_statistics: bool) -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/save");
    let mut config = SceneConfig::new(None);
    config.options.enable_statistics = enable_statistics;
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn statistics_report_is_available_when_enabled() {
    let mut scene = build(true);
    scene.infer_types(1);
    let report = scene.statistics_report().expect("statistics report");
    for section in ["builder", "builderSdk", "builderFiles", "infer"] {
        assert!(report.contains(section), "report is missing {section}:\n{report}");
    }
}

#[test]
fn statistics_report_is_none_when_disabled() {
    let scene = build(false);
    assert!(scene.statistics_report().is_none());
}
