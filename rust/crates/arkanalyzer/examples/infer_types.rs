use arkanalyzer::{Scene, SceneConfig};

fn main() {
    let project = std::env::args().nth(1).expect("usage: infer_types <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    println!("inferred {} project files", scene.get_files().len());
}
