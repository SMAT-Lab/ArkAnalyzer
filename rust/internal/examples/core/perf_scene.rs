use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cfg_path = args.get(1).cloned().unwrap_or_else(|| "tests/resources/AppTestConfig.local.json".to_string());
    let mut config = SceneConfig::new(None);
    config.build_from_json(&cfg_path);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    eprintln!("fileCount={}", scene.registry.file_sig_canonicalizer.size());
}