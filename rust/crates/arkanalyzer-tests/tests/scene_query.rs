use arkanalyzer_core::config::SceneConfig;

use arkanalyzer_core::scene::Scene;

#[test]
fn get_classes_includes_namespace_nested_classes() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_namespace");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);

    let classes = scene.get_classes();
    let names: Vec<String> = classes.iter().map(|class| class.get_name(&scene.registry)).collect();
    assert_eq!(names.iter().filter(|name| **name == "Base").count(), 2, "{names:?}");
    assert_eq!(names.iter().filter(|name| **name == "Impl").count(), 2, "{names:?}");
    assert_eq!(scene.get_all_classes().len(), classes.len());

    let methods = scene.get_methods();
    assert!(methods.iter().any(|method| method.get_name(&scene.registry) == "useA"));
    assert_eq!(scene.get_all_methods().len(), methods.len());
}
