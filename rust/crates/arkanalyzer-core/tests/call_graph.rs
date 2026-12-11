use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::call_graph::build_call_graph;
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn call_graph_records_calls_and_edges() {
    let scene = build();
    let graph = build_call_graph(&scene);
    assert!(graph.get_node_count() > 0);
    assert!(!graph.get_call_sites().is_empty());
    for site in graph.get_call_sites() {
        assert!(graph.get_nodes().contains_key(&site.caller));
        assert!(graph.get_nodes().contains_key(&site.callee));
    }
}

#[test]
fn call_graph_answers_callees_and_callers() {
    let scene = build();
    let graph = build_call_graph(&scene);
    let site = graph.get_call_sites().first().expect("at least one call").clone();
    let callees = graph.get_callees(site.caller);
    assert!(callees.iter().any(|candidate| candidate.callee == site.callee));
    let callers = graph.get_callers(site.callee);
    assert!(callers.iter().any(|candidate| candidate.caller == site.caller));
    assert!(graph.has_edge(site.caller, site.callee));
    assert!(!graph.has_edge(site.callee, i32::MAX));
}

#[test]
fn call_graph_dumps_dot() {
    let scene = build();
    let graph = build_call_graph(&scene);
    let dot = graph.dump_dot();
    assert!(dot.starts_with("digraph \"CallGraph\" {"), "{dot}");
    assert!(dot.contains("->"), "{dot}");
    assert!(dot.trim_end().ends_with('}'));
}

#[test]
fn empty_scene_has_empty_call_graph() {
    let scene = Scene::new();
    let graph = build_call_graph(&scene);
    assert_eq!(graph.get_node_count(), 0);
    assert!(graph.get_call_sites().is_empty());
}
