use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let project = args.get(1).cloned().unwrap_or_else(|| "/tmp/opencode/fi".to_string());
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let boundary = scene.registry.first_project_file_sig_id();
    let filter = args.get(2).cloned();
    let file = match filter {
        Some(f) => {
            let mut found = None;
            let size = scene.registry.file_sig_canonicalizer.size();
            for id in (boundary as usize)..size {
                if let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id) {
                    if file.is_project_file() && file.get_name(&scene.registry).ends_with(&f) {
                        found = Some(file.clone());
                        break;
                    }
                }
            }
            found.unwrap_or_else(|| scene.registry.file_sig_canonicalizer.get_model(boundary as usize).unwrap().clone())
        }
        None => scene.registry.file_sig_canonicalizer.get_model(boundary as usize).unwrap().clone(),
    };
    let ir = dump_file_to_ir(&mut scene, &file);
    print!("{}", ir);
}
