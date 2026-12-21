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
use arkanalyzer::{DumpFormat, dump_file, dump_project};
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::graph_printer::{dump_file_dep_graph_dot, dump_module_dep_graph_dot};
use std::path::Path;

fn scene(relative: &str) -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(relative);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn first_file(scene: &Scene) -> arkanalyzer::ArkFile {
    scene.get_files().into_iter().next().expect("a project file")
}

#[test]
fn dumps_one_file_in_every_format() {
    let mut scene = scene("tests/resources/cfg/increment");
    let file = first_file(&scene);
    let text = dump_file(&mut scene, &file, DumpFormat::Text).expect("text dump");
    let json = dump_file(&mut scene, &file, DumpFormat::Json).expect("json dump");
    let dot = dump_file(&mut scene, &file, DumpFormat::Dot).expect("dot dump");
    assert!(text.contains("label0:"), "text dump must contain block labels");
    assert!(json.starts_with('{') && json.trim_end().ends_with('}'), "json dump must be an object");
    assert!(dot.starts_with("digraph"), "dot dump must be a digraph");
}

#[test]
fn dumps_the_whole_project_and_the_graphs() {
    let mut scene = scene("tests/resources/cfg/increment");
    let project_text = dump_project(&mut scene, DumpFormat::Text).expect("project text dump");
    assert!(!project_text.is_empty());
    assert!(project_text.contains("IncrementSample.ts"), "the project dump must name every file");
    let file_graph = dump_file_dep_graph_dot(&scene);
    let module_graph = dump_module_dep_graph_dot(&scene);
    assert!(file_graph.starts_with("digraph \"fileDepGraph\""), "{file_graph}");
    assert!(module_graph.starts_with("digraph \"moduleDepGraph\""), "{module_graph}");
}

#[test]
fn dumping_twice_yields_the_same_output() {
    let mut scene = scene("tests/resources/cfg/increment");
    let file = first_file(&scene);
    let first = dump_file(&mut scene, &file, DumpFormat::Text).expect("first dump");
    let second = dump_file(&mut scene, &file, DumpFormat::Text).expect("second dump");
    assert_eq!(first, second, "the printer must be deterministic");
}
