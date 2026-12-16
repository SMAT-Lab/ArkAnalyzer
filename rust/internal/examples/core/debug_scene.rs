use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let project = args.get(1).cloned().unwrap_or_else(|| "/home/redx/Projects/aa-rust-poc/tests/resources/scene/mainModule".to_string());
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    eprintln!("fileCount={}", scene.registry.file_sig_canonicalizer.size());
    eprintln!("built_file_order={:?}", scene.built_file_order);
    let boundary = scene.registry.first_project_file_sig_id();
    for id in boundary..scene.registry.file_sig_canonicalizer.size() as i32 {
        let file = match scene.registry.file_sig_canonicalizer.get_model(id as usize) {
            Some(f) => f.clone(),
            None => continue,
        };
        let ir = dump_file_to_ir(&mut scene, &file);
        println!("=== {} ===", file.get_name(&scene.registry));
        print!("{}", ir);
    }
}
