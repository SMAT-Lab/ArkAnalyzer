use arkanalyzer_core::graph::view_tree_builder::build_view_tree;
use arkanalyzer_core::save::view_tree_printer::dump_view_tree_to_dot;
use arkanalyzer_core::scene::Scene;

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
fn dot_output_matches_the_typescript_printer() {
    let scene = resources_scene("normal");
    let class = scene.get_classes().into_iter().find(|class| class.get_name(&scene.registry) == "CommonTest").expect("CommonTest");
    let tree = build_view_tree(&scene, &class);
    assert_eq!(dump_view_tree_to_dot(&tree), TYPESCRIPT_COMMON_TEST_DOT);
}
