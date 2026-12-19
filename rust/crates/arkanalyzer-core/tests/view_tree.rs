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

use arkanalyzer_core::graph::view_tree::{ViewTree, append_child, new_node, walk_node};
use arkanalyzer_core::save::view_tree_printer::{dump_view_tree_to_dot, dump_view_tree_to_json};

fn sample_tree() -> ViewTree {
    let root = new_node("Column");
    let text = new_node("Text");
    let button = new_node("Button");
    append_child(&root, text.clone());
    append_child(&root, button.clone());
    let child = new_node("Span");
    append_child(&text, child);
    let mut tree = ViewTree::new();
    tree.set_root(root);
    tree
}

#[test]
fn view_tree_walks_depth_first() {
    let tree = sample_tree();
    let root = tree.get_root().expect("root");
    let mut names: Vec<String> = Vec::new();
    let mut depths: Vec<usize> = Vec::new();
    walk_node(&root, 0, &mut |node, depth| {
        names.push(node.name.clone());
        depths.push(depth);
    });
    assert_eq!(names, vec!["Column", "Text", "Span", "Button"]);
    assert_eq!(depths, vec![0, 1, 2, 1]);
}

#[test]
fn view_tree_prints_dot_nodes_and_edges() {
    let tree = sample_tree();
    let dot = dump_view_tree_to_dot(&tree);
    assert!(dot.starts_with("digraph G {"), "{dot}");
    assert!(dot.contains("Node0 [label=\"Column\"]"), "{dot}");
    assert!(dot.contains("Node0 -> Node1"), "{dot}");
    assert!(dot.contains("Node1 -> Node2"), "{dot}");
    assert!(dot.contains("Node0 -> Node3"), "{dot}");
    assert!(dot.trim_end().ends_with('}'), "{dot}");
}

#[test]
fn view_tree_prints_state_values_and_attributes() {
    let mut tree = sample_tree();
    let root = tree.get_root().expect("root");
    {
        let child = root.borrow().children[0].clone();
        let mut node = child.borrow_mut();
        node.attributes.push(("fontSize".to_string(), Vec::new()));
        node.state_value_names.push("count".to_string());
    }
    tree.add_state_value("count", "Text");
    assert!(tree.get_state_values().contains_key("count"));
    let dot = dump_view_tree_to_dot(&tree);
    assert!(dot.contains("StateValues"), "{dot}");
    assert!(dot.contains("property|Event"), "{dot}");
    assert!(dot.contains("count"), "{dot}");
}

#[test]
fn empty_view_tree_prints_nothing() {
    let tree = ViewTree::new();
    assert_eq!(dump_view_tree_to_dot(&tree), "");
}

fn arkui_scene() -> arkanalyzer_core::scene::Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModuleEts");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn builds_a_view_tree_from_arkui_builder_calls() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree_for_class;
    let scene = arkui_scene();
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "Parent").expect("Parent struct");
    let tree = build_view_tree_for_class(&scene, &class);
    let root = tree.get_root().expect("root component");
    let root_name = root.borrow().name.clone();
    assert_eq!(root_name, "WaterFlow");
    let children: Vec<String> = root.borrow().children.iter().map(|child| child.borrow().name.clone()).collect();
    assert_eq!(children, vec!["LazyForEach"]);
    let attributes: Vec<String> = root.borrow().attributes.iter().map(|(name, _)| name.clone()).collect();
    assert!(attributes.contains(&"columnsTemplate".to_string()), "{attributes:?}");
}

#[test]
fn view_tree_builder_returns_empty_for_plain_classes() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree_for_class;
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "Box").expect("Box class");
    let tree = build_view_tree_for_class(&scene, &class);
    assert!(tree.get_root().is_none());
}

#[test]
fn view_tree_expands_nested_builders() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree;
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/viewtree/project");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "Page").expect("Page struct");
    let tree = build_view_tree(&scene, &class);
    let root = tree.get_root().expect("root");
    assert_eq!(root.borrow().name, "Column");
    let children: Vec<String> = root.borrow().children.iter().map(|child| child.borrow().name.clone()).collect();
    assert_eq!(children, vec!["Text", "ForEach"]);
    let foreach = root.borrow().children[1].clone();
    let nested: Vec<String> = foreach.borrow().children.iter().map(|child| child.borrow().name.clone()).collect();
    assert_eq!(nested, vec!["Row"], "nested %AM*$build components must be expanded");
    assert!(tree.get_state_values().contains_key("count"), "{:?}", tree.get_state_values());
    let states = tree.get_state_values();
    assert!(states.get("count").is_some(), "{states:?}");
}

#[test]
fn view_tree_expands_builder_methods() {
    use arkanalyzer_core::graph::view_tree_builder::build_view_tree;
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/viewtree/project");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "Card").expect("Card struct");
    let tree = build_view_tree(&scene, &class);
    let root = tree.get_root().expect("root");
    assert_eq!(root.borrow().name, "Column");
    let children: Vec<String> = root.borrow().children.iter().map(|child| child.borrow().name.clone()).collect();
    assert!(children.iter().any(|name| name == "Builder"), "@Builder calls must produce a Builder node: {children:?}");
    let builder = root.borrow().children.iter().find(|child| child.borrow().name == "Builder").cloned().expect("Builder node");
    let nested: Vec<String> = builder.borrow().children.iter().map(|child| child.borrow().name.clone()).collect();
    assert_eq!(nested, vec!["Text"], "@Builder components must hang under the Builder node");
}

#[test]
fn view_tree_prints_a_json_snapshot_for_out_of_process_consumers() {
    let mut tree = sample_tree();
    tree.add_state_value("count", "Text");
    {
        let root = tree.get_root().expect("root");
        root.borrow_mut().attributes.push(("columnsTemplate".to_string(), vec![7]));
    }
    let json: serde_json::Value = serde_json::from_str(&dump_view_tree_to_json(&tree)).expect("json");
    assert_eq!(json["root"]["name"], "Column");
    assert_eq!(json["root"]["type"], "SystemComponent");
    assert_eq!(json["root"]["attributes"][0]["name"], "columnsTemplate");
    assert_eq!(json["root"]["attributes"][0]["values"][0], 7);
    assert_eq!(json["root"]["children"][0]["name"], "Text");
    assert_eq!(json["root"]["children"][1]["name"], "Button");
    assert_eq!(json["stateValues"]["count"][0], "Text");
    assert_eq!(json["containsBuilderParam"], false);
}
