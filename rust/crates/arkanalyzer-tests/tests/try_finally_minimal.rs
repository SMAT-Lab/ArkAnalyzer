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
fn nested_finally_copies_are_not_duplicated() {
    let ir = dump(&fixture());
    let throws = ir.matches("throw %").count();
    assert_eq!(throws, 2, "each finally needs exactly one exception copy:\n{ir}");
}

#[test]
fn nested_finally_copies_follow_the_typescript_order() {
    let ir = dump(&fixture());
    let inner = ir.find("r = 2").expect("inner finally copy");
    let outer = ir.find("r = 4").expect("outer finally copy");
    assert!(inner < outer, "the inner finally copy comes first in TypeScript:\n{ir}");
}

#[test]
fn a_catch_block_keeps_a_single_successor() {
    let ir = dump(&fixture());
    let guarded = ir.lines().filter(|line| line.trim().starts_with("if ")).count();
    assert_eq!(guarded, 0, "the fixture has no conditional, so nothing may branch:\n{ir}");
}
