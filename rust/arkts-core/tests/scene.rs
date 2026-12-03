use arkts_core::config::SceneConfig;
use arkts_core::save::dump_file_to_ir;
use arkts_core::scene::Scene;

#[test]
fn scene_main_module_ir() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/resources/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let boundary = scene.registry.first_project_file_sig_id();
    let file = scene.registry.file_sig_canonicalizer.get_model(boundary as usize).unwrap().clone();
    let ir = dump_file_to_ir(&mut scene, &file);
    let expected = "class %dflt {\n  %dflt(): void {\n    label0:\n      this = this: @mainModule/main.ts: %dflt\n      return\n  }\n\n  main(): void {\n    label0:\n      this = this: @mainModule/main.ts: %dflt\n      i = 0\n      return\n  }\n}\n";
    assert_eq!(ir, expected);
}
