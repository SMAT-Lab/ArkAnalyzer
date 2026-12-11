use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::call_graph::build_call_graph;
use arkanalyzer_core::graph::rta::{collect_instantiated_classes, run_rta};
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rta/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn collects_instantiated_classes_from_new_expressions() {
    let scene = build();
    let names = collect_instantiated_classes(&scene);
    assert_eq!(names, vec!["Circle".to_string()]);
}

#[test]
fn rta_adds_virtual_edges_towards_instantiated_overrides() {
    let scene = build();
    let call_graph = build_call_graph(&scene);
    let result = run_rta(&scene, &call_graph);
    assert!(!result.instantiated_classes.is_empty());
    assert!(!result.virtual_edges.is_empty(), "expected virtual dispatch edges");
    for (caller, callee) in &result.virtual_edges {
        assert!(call_graph.get_nodes().contains_key(caller));
        assert!(call_graph.get_nodes().contains_key(callee));
        assert!(result.has_virtual_edge(*caller, *callee));
    }
}

#[test]
fn rta_on_empty_scene_is_empty() {
    let scene = Scene::new();
    let call_graph = build_call_graph(&scene);
    let result = run_rta(&scene, &call_graph);
    assert!(result.instantiated_classes.is_empty());
    assert!(result.virtual_edges.is_empty());
}
