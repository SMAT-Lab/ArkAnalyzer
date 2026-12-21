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
use std::path::{Path, PathBuf};

fn project_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/circularImport")
}

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project_dir().to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn file_names(scene: &Scene) -> Vec<String> {
    scene.get_files().into_iter().map(|file| file.get_name(&scene.registry)).collect()
}

fn has_class(scene: &Scene, file_name: &str, class_name: &str) -> bool {
    scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == file_name)
        .map(|file| file.get_classes(&scene.registry).iter().any(|class| class.get_name(&scene.registry) == class_name))
        .unwrap_or(false)
}

#[test]
fn builds_and_infers_without_panicking_when_imports_are_circular() {
    let scene = build_scene();
    let names = file_names(&scene);
    for expected in [
        "ExtendA.ts",
        "ExtendB.ts",
        "LazyA.ts",
        "LazyB.ts",
        "LazyConsumer.ts",
        "VisitedA.ts",
        "VisitedB.ts",
        "VisitedConsumer.ts",
    ] {
        assert!(names.iter().any(|name| name == expected), "{expected} should be loaded: {names:?}");
    }
}

#[test]
fn circular_inheritance_keeps_both_classes() {
    let scene = build_scene();
    assert!(has_class(&scene, "ExtendA.ts", "ExtendA"));
    assert!(has_class(&scene, "ExtendB.ts", "ExtendB"));
}

#[test]
fn export_star_cycles_keep_the_exported_local() {
    let scene = build_scene();
    let visited_a = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "VisitedA.ts").expect("VisitedA.ts");
    assert!(!visited_a.get_export_infos().is_empty(), "VisitedA must keep its export information");
    assert!(has_class(&scene, "VisitedA.ts", "%dflt"));
}

#[test]
fn lazy_cycle_files_are_all_loaded() {
    let scene = build_scene();
    for name in ["LazyA.ts", "LazyB.ts", "LazyConsumer.ts"] {
        assert!(file_names(&scene).iter().any(|file| file == name), "{name} should be loaded");
    }
}
