#[test]
fn facade_exposes_scene_and_config() {
    let config = arkanalyzer::SceneConfig::new(None);
    assert!(config.get_target_project_name().is_empty());
    let _scene = arkanalyzer::Scene::new();
}
