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

use arkanalyzer::{MemoryUsage, Scene, memory_usage};
use arkanalyzer_core::config::SceneConfig;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn build_scene(fixture: &str) -> (Scene, MemoryUsage) {
    let project = repo_root().join("tests/resources").join(fixture);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let usage = memory_usage(&scene);
    (scene, usage)
}

#[test]
fn memory_usage_reports_arena_and_model_counts() {
    let (scene, usage) = build_scene("model");
    assert!(usage.values > 0, "values should be counted: {usage:?}");
    assert!(usage.stmts > 0, "statements should be counted: {usage:?}");
    assert!(usage.cfgs > 0, "cfgs should be counted: {usage:?}");
    assert!(usage.models > 0, "models should be counted: {usage:?}");
    assert!(usage.strings > 0, "name estimate should be counted: {usage:?}");
    assert!(usage.rss_bytes > 0, "rss should be sampled: {usage:?}");
    assert!(usage.rss_mb() > 1.0, "rss should be at least a megabyte: {usage:?}");
    assert_eq!(usage.values, scene.ir_arena.values.len());
    assert_eq!(usage.stmts, scene.ir_arena.stmts.len());
    assert_eq!(usage.cfgs, scene.cfgs.len());
}

#[test]
fn memory_usage_is_stable_across_calls() {
    let (_, first) = build_scene("cfg");
    let (scene, second) = build_scene("cfg");
    let third = scene.memory_usage();
    assert_eq!(first.values, third.values);
    assert_eq!(first.stmts, third.stmts);
    assert_eq!(first.cfgs, third.cfgs);
    assert_eq!(first.models, third.models);
    assert_eq!(first.strings, third.strings);
    assert_eq!(second.models, third.models);
}

#[test]
fn statistics_report_includes_memory_line() {
    let project = repo_root().join("tests/resources/save");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    config.options.enable_statistics = true;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let report = scene.statistics_report().expect("statistics enabled");
    assert!(report.contains("memory: rss "), "missing memory line:\n{report}");
    assert!(report.contains("values "), "missing arena counts:\n{report}");
}
