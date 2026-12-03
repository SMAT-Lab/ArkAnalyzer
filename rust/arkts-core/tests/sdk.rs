use arkts_core::config::SceneConfig;
use arkts_core::scene::Scene;

#[test]
fn sdk_built_in_closure() {
    let files = arkts_core::sdk::fetch_built_in_files();
    assert_eq!(files.len(), 45);
    assert_eq!(files[0].0, "lib.es5.d.ts");
    assert_eq!(files[1].0, "lib.es2015.core.d.ts");
    assert_eq!(files[10].0, "lib.es2015.d.ts");
    assert_eq!(files[44].0, "lib.es2021.d.ts");
}

#[test]
fn scene_main_module_file_count() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/resources/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    assert_eq!(scene.registry.file_sig_canonicalizer.size(), 47);
    assert_eq!(scene.registry.first_project_file_sig_id(), 46);
    assert_eq!(scene.built_file_order, vec![46]);
}
