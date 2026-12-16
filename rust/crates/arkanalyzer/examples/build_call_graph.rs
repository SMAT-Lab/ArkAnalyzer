use arkanalyzer::{Scene, SceneConfig, call_graph_json, rta_call_graph};

fn main() {
    let project = std::env::args().nth(1).expect("usage: build_call_graph <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let graph = rta_call_graph(&scene);
    println!("{}", call_graph_json(&graph));
}
