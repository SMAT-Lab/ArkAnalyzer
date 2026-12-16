use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;
use std::path::Path;

#[test]
fn typeof_class_and_function_queries_are_qualified() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/type");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).contains("test.ts"))
        .expect("fixture file");
    let text = dump_file_to_ir(&mut scene, &file);
    assert!(text.contains("typeof @type/test.ts: %dflt.functionWithGeneric<number>(number)"), "missing qualified function typeof:\n{text}");
    assert!(text.contains("typeof @type/test.ts: %dflt.aliasTypeWithLiteralType()"), "missing qualified function typeof:\n{text}");
}
