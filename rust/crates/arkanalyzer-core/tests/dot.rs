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
use arkanalyzer_core::save::dump_file_to_dot;
use arkanalyzer_core::scene::Scene;

#[test]
fn dot_printer_emits_file_and_method_subgraphs() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().next().expect("project file");
    let dot = dump_file_to_dot(&mut scene, &file);
    assert!(dot.starts_with("digraph \"main.ts\""));
    assert!(dot.contains("subgraph \"cluster_"));
    assert!(dot.contains("[label=\"id:0"));
    assert!(dot.contains("->") || dot.contains("label="));
}
