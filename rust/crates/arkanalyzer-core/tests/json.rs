use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::json::dump_file_to_json;
use arkanalyzer_core::scene::Scene;

#[test]
fn json_printer_emits_file_model() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().next().expect("project file");
    let text = dump_file_to_json(&mut scene, &file);
    let value: serde_json::Value = serde_json::from_str(&text).expect("valid json");
    assert_eq!(value["signature"]["fileName"], "main.ts");
    assert!(value["classes"].as_array().is_some_and(|classes| !classes.is_empty()));
    assert!(value["classes"][0]["methods"].as_array().is_some());
}
