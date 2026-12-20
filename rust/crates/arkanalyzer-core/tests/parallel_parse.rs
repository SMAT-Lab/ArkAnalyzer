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
use arkanalyzer_core::error::ArkError;
use arkanalyzer_core::save::snapshot::dump_scene_snapshot;
use arkanalyzer_core::scene::Scene;

const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/modules/project");
const REGRESSIONS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");

fn scene_snapshot(project: &str, parse_threads: usize) -> String {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    config.options.parse_threads = parse_threads;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    dump_scene_snapshot(&scene, false)
}

#[test]
fn parallel_parse_matches_sequential_scene_snapshot() {
    for project in [MODULES, REGRESSIONS] {
        let sequential = scene_snapshot(project, 1);
        let parallel = scene_snapshot(project, 4);
        assert_eq!(sequential, parallel, "parallel parse must not change the scene snapshot for {project}");
    }
}

#[test]
fn parallel_inference_matches_sequential_scene_snapshot() {
    for project in [MODULES, REGRESSIONS] {
        let mut snapshots = Vec::new();
        for threads in [1usize, 4] {
            let mut config = SceneConfig::new(None);
            config.build_from_project_dir(project, &[]);
            config.options.parse_threads = threads;
            let mut scene = Scene::new();
            scene.build_scene_from_project_dir(&config);
            scene.infer_types(1);
            snapshots.push(dump_scene_snapshot(&scene, false));
        }
        assert_eq!(snapshots[0], snapshots[1], "parallel inference must not change the scene snapshot for {project}");
    }
}

#[test]
fn parse_threads_option_is_configurable() {
    let options = serde_json::json!({"parseThreads": 6});
    let config = SceneConfig::new(Some(&options));
    assert_eq!(config.options.parse_threads, 6);
    assert_eq!(config.options.resolved_parse_threads(), 6);
    let defaults = SceneConfig::new(None);
    assert_eq!(defaults.options.parse_threads, 0);
    assert!(defaults.options.resolved_parse_threads() >= 1);
}

#[test]
fn parallel_parse_preserves_tolerant_diagnostics() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_parallel_tolerant_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("good.ts"), "export function ok(): number { return 1; }\n").unwrap();
    std::fs::write(root.join("bad.ts"), "const x = ;\n").unwrap();
    std::fs::write(root.join("more.ts"), "export function more(): void {}\n").unwrap();
    let path = root.to_str().unwrap().to_string();
    let mut tolerant = Vec::new();
    for threads in [1usize, 4] {
        let mut config = SceneConfig::new(None);
        config.build_from_project_dir(&path, &[]);
        config.options.parse_threads = threads;
        let mut scene = Scene::new();
        scene.build_scene_from_project_dir(&config);
        assert!(!scene.syntax_error_file_paths.is_empty(), "threads {threads}: syntax error must be recorded");
        tolerant.push(dump_scene_snapshot(&scene, false));
    }
    assert_eq!(tolerant[0], tolerant[1], "tolerant parse result must not depend on thread count");

    let mut strict = Vec::new();
    for threads in [1usize, 4] {
        let mut config = SceneConfig::new(None);
        config.build_from_project_dir(&path, &[]);
        config.options.parse_threads = threads;
        let mut scene = Scene::new();
        let error = scene.try_build_scene_from_project_dir(&config).expect_err("strict build must reject syntax errors");
        strict.push(matches!(error, ArkError::Parse(_)));
    }
    assert_eq!(strict, vec![true, true]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn parallel_parse_preserves_missing_file_handling() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_parallel_missing_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "export const value = 1;\n").unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    let path = root.to_str().unwrap().to_string();
    let missing = root.join("missing.ts").to_string_lossy().to_string();
    let mut unhandled = Vec::new();
    for threads in [1usize, 4] {
        let mut config = SceneConfig::new(None);
        config.build_from_project_dir(&path, &[]);
        config.options.parse_threads = threads;
        config.project_files.push(missing.clone());
        let mut scene = Scene::new();
        scene.build_scene_from_project_dir(&config);
        assert!(scene.unhandled_file_paths.iter().any(|file| file == &missing), "threads {threads}: missing path must be recorded");
        unhandled.push(dump_scene_snapshot(&scene, false));
    }
    assert_eq!(unhandled[0], unhandled[1], "missing file handling must not depend on thread count");

    for threads in [1usize, 4] {
        let mut config = SceneConfig::new(None);
        config.build_from_project_dir(&path, &[]);
        config.options.parse_threads = threads;
        config.project_files.push(missing.clone());
        let mut scene = Scene::new();
        let error = scene.try_build_scene_from_project_dir(&config).expect_err("strict build must reject missing files");
        assert!(matches!(error, ArkError::Io(_)), "threads {threads}: expected an IO error");
    }
    let _ = std::fs::remove_dir_all(&root);
}
