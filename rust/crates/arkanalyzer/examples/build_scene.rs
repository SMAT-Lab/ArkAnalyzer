use arkanalyzer::{Scene, SceneConfig, project_file_names};

fn main() {
    let project = std::env::args().nth(1).expect("usage: build_scene <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let names = project_file_names(&scene);
    println!("project files: {}", names.len());
    for name in names {
        println!("{name}");
    }
}
