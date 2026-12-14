use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

#[test]
fn scene_query_helpers_expose_project_models() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);

    let files = scene.get_files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].get_name(&scene.registry), "main.ts");
    assert_eq!(scene.get_file(files[0].get_file_sig_id()).expect("file by id").get_file_sig_id(), files[0].get_file_sig_id());

    assert_eq!(scene.get_sdk_files().len(), 45);

    let classes = scene.get_classes();
    assert!(!classes.is_empty());
    assert!(scene.get_class(classes[0].get_class_sig_id()).is_some());

    let methods = scene.get_methods();
    assert!(methods.iter().any(|method| method.get_name(&scene.registry) == "main"));
    let method_id = methods[0].get_method_sig_id().expect("method signature");
    assert!(scene.get_method(method_id).is_some());

    let fields = scene.get_fields();
    assert!(fields.is_empty());

    scene.clear();
    assert!(scene.get_files().is_empty());
    assert!(scene.get_classes().is_empty());
}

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
