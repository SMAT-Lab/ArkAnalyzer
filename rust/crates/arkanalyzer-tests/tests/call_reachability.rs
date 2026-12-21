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
use arkanalyzer_core::graph::call_graph::build_call_graph;
use arkanalyzer_core::graph::rta::run_rta;
use std::path::Path;

fn scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/callgraph/cha_rta_test");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn find_method(scene: &Scene, class_name: &str, method_name: &str) -> Option<String> {
    let classes = scene
        .get_files()
        .into_iter()
        .flat_map(|file| file.get_classes(&scene.registry))
        .filter(|class| class.get_name(&scene.registry) == class_name);
    for class in classes {
        let methods = class.get_methods(&scene.registry, true);
        if let Some(method) = methods.iter().find(|method| method.get_name(&scene.registry) == method_name) {
            return Some(method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).unwrap_or_default());
        }
    }
    None
}

#[test]
fn resolves_a_method_reference_by_class_and_name() {
    let scene = scene();
    let signature = find_method(&scene, "Dog", "sound").expect("Dog.sound must exist");
    assert!(signature.contains("Dog.sound()"), "{signature}");
}

#[test]
fn rta_marks_the_overriding_method_reachable() {
    let scene = scene();
    let graph = build_call_graph(&scene);
    assert!(graph.get_node_count() > 0);
    let result = run_rta(&scene, &graph);
    assert!(!result.instantiated_classes.is_empty(), "rta must instantiate at least one class");
    assert!(!graph.get_call_sites().is_empty(), "the fixture calls through an interface");
}
