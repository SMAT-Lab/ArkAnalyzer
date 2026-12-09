use arkanalyzer::{Scene, SceneConfig};

fn main() {
    let project = std::env::args().nth(1).expect("usage: build_scene <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    println!("{}", scene.registry.file_sig_canonicalizer.size());
}
