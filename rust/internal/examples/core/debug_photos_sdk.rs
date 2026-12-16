fn main() {
    let args: Vec<String> = std::env::args().collect();
    let config_path = args.get(1).cloned().unwrap_or_else(|| "/home/redx/Projects/aa-rust-poc/tests/resources/AppTestConfig.local.json".to_string());
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_json(&config_path);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_sdk_only(&config);
    println!("fileCount={}", scene.registry.file_sig_canonicalizer.size());
    println!("boundary={}", scene.registry.first_project_file_sig_id());
    println!("modules={}", scene.module_path2name_map.len());
    println!("es_version={}", scene.es_version);
    println!("project_files={}", config.get_project_files().len());
}
