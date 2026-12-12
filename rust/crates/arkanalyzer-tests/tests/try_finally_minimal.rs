use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/try_finally")
}

fn dump(project: &Path) -> String {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "t.ts").expect("fixture file");
    dump_file_to_ir(&mut scene, &file)
}

#[test]
#[ignore = "known gap: the outer finally is copied twice, so three throw copies are emitted instead of two"]
fn nested_finally_copies_are_not_duplicated() {
    let ir = dump(&fixture());
    let throws = ir.matches("throw %").count();
    assert_eq!(throws, 2, "each finally needs exactly one exception copy:\n{ir}");
}

#[test]
#[ignore = "known gap: the inner finally copy is emitted before the outer one and the outer finally is copied twice"]
fn nested_finally_copies_follow_the_typescript_order() {
    let ir = dump(&fixture());
    let inner = ir.find("r = 2").expect("inner finally copy");
    let outer = ir.find("r = 4").expect("outer finally copy");
    assert!(inner < outer, "the inner finally copy comes first in TypeScript:\n{ir}");
}
