use arkanalyzer::{dump_file_to_ir, Scene, SceneConfig};

fn main() {
    let project = std::env::args().nth(1).expect("usage: dump_ir <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let boundary = scene.registry.first_project_file_sig_id();
    let size = scene.registry.file_sig_canonicalizer.size();
    for id in boundary..(size as i32) {
        if let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id as usize).cloned() {
            print!("{}", dump_file_to_ir(&mut scene, &file));
        }
    }
}
