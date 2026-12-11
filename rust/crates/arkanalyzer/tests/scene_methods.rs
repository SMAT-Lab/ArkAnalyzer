use arkanalyzer::{Scene, SceneConfig};

#[test]
fn scene_get_methods_includes_generated_methods() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../arkanalyzer-core/tests/fixtures/emptyForLoop/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);

    let all = scene.get_methods();
    assert!(all.iter().any(|method| method.is_generated()), "Scene::get_methods must include compiler-generated methods");

    let classes = scene.get_classes();
    let expected: Vec<u32> = classes
        .iter()
        .flat_map(|class| class.get_methods(&scene.registry, true))
        .filter_map(|method| method.get_method_sig_id())
        .collect();
    let actual: Vec<u32> = all.iter().filter_map(|method| method.get_method_sig_id()).collect();
    assert_eq!(actual, expected);

    let filtered: usize = classes.iter().map(|class| class.get_methods(&scene.registry, false).len()).sum();
    assert!(all.len() > filtered, "only ArkClass::get_methods(_, false) may drop generated methods");
}
