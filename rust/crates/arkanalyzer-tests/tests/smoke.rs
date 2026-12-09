use arkanalyzer::{Scene, SceneConfig};

#[test]
fn builds_a_minimal_project() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_smoke_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "class A {\n  m(): void {\n  }\n}\n").unwrap();
    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    assert!(scene.registry.file_sig_canonicalizer.size() >= 1);
    let _ = std::fs::remove_dir_all(&root);
}
