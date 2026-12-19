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

use arkanalyzer_core::graph::view_tree_builder::build_view_tree;
use arkanalyzer_core::save::view_tree_printer::dump_view_tree_to_dot;
use arkanalyzer_core::scene::Scene;

fn resources_scene(dir: &str) -> Scene {
    let project = format!("{}/../../../tests/resources/viewtree/{dir}", env!("CARGO_MANIFEST_DIR"));
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn builds_a_method_level_view_tree_for_a_builder_method() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree_for_method;
    let scene = resources_scene("bindContentCover");
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).ends_with("bindContentCoverTest.ets"))
        .expect("file");
    let class = file
        .get_classes(&scene.registry)
        .into_iter()
        .find(|class| class.get_name(&scene.registry) == "bindContentCoverTest")
        .expect("class");
    let method = class.get_method_with_name(&scene.registry, "myBuilder").expect("myBuilder");
    let tree = build_view_tree_for_method(&scene, &method);
    let root = tree.get_root().expect("root");
    assert_eq!(root.borrow().name, "Builder", "method level trees of @Builder methods are rooted at a Builder node");
    assert!(root.borrow().signature_text.as_deref().unwrap_or_default().contains("myBuilder"));
    let children: Vec<String> = root.borrow().children.iter().map(|child| child.borrow().name.clone()).collect();
    assert_eq!(children, vec!["Column"]);
}

#[test]
fn recursion_guard_cuts_self_referencing_builders() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree;
    let scene = resources_scene("recursion");
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry).ends_with("SelfRefBuilder.ets")).expect("file");
    let class = file
        .get_classes(&scene.registry)
        .into_iter()
        .find(|class| class.get_name(&scene.registry) == "SelfRefBuilder")
        .expect("class");
    let tree = build_view_tree(&scene, &class);
    let root = tree.get_root().expect("root");
    assert_eq!(root.borrow().name, "Column");
    let builders: Vec<String> = root
        .borrow()
        .children
        .iter()
        .filter(|child| child.borrow().is_builder())
        .map(|child| child.borrow().name.clone())
        .collect();
    assert_eq!(builders, vec!["Builder"], "the self reference is replaced by an empty Builder node");
}

#[test]
fn recursion_guard_cuts_mutually_recursive_components() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree;
    let scene = resources_scene("recursion");
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).ends_with("MutualRecursion.ets"))
        .expect("file");
    for name in ["CompA", "CompB"] {
        let class = file.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name).expect("class");
        let tree = build_view_tree(&scene, &class);
        let root = tree.get_root().expect("root");
        assert_eq!(root.borrow().name, "Column");
        assert!(
            root.borrow().children.iter().any(|child| child.borrow().is_custom_component()),
            "{name} keeps the foreign component node"
        );
    }
}

const TYPESCRIPT_COMMON_TEST_DOT: &str = r#"digraph G {
    graph [nodesep=0.1]
    node [shape=box]
    edge [arrowhead=vee]
    Node0 [label="View"]
    Node0attributes [shape=ellipse label="property|Event
create|width|height" fontsize=10 height=.1 style=filled color=".7 .3 1.0" ]
    Node0 -> Node0attributes
    Node0signature [shape=ellipse label="signature
@normal/CommonTest.ets: SubComponent" fontsize=10 height=.1 style=filled color=".7 .3 1.0" ]
    Node0 -> Node0signature
    Node2 [label="Column"]
    Node0 -> Node2
    Node2attributes [shape=ellipse label="property|Event
create" fontsize=10 height=.1 style=filled color=".7 .3 1.0" ]
    Node2 -> Node2attributes
    Node3 [label="Text"]
    Node2 -> Node3
    Node3attributes [shape=ellipse label="property|Event
create" fontsize=10 height=.1 style=filled color=".7 .3 1.0" ]
    Node3 -> Node3attributes
}"#;

#[test]
fn dot_output_matches_the_typescript_printer() {
    let scene = resources_scene("normal");
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "CommonTest").expect("CommonTest");
    let tree = build_view_tree(&scene, &class);
    assert_eq!(dump_view_tree_to_dot(&tree), TYPESCRIPT_COMMON_TEST_DOT);
}
