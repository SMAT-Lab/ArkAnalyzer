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
