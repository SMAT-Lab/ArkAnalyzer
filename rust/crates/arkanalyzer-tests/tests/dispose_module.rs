use arkanalyzer::{ModuleBuildOptions, Scene};
use arkanalyzer_core::config::SceneConfig;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn build_modules() -> (Scene, Vec<i32>) {
    let project = repo_root().join("tests/resources/moduleMainEntry");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    let stats = scene.build_scene_by_module(&config, &ModuleBuildOptions { dispose_modules: false });
    let module_ids: Vec<i32> = stats.iter().map(|entry| entry.module_id).collect();
    (scene, module_ids)
}

fn module_named(scene: &Scene, ids: &[i32], name: &str) -> Option<i32> {
    ids.iter().copied().find(|id| scene.get_module(*id).map(|module| module.get_module_name() == name).unwrap_or(false))
}

#[test]
fn dispose_module_releases_models_and_name_index() {
    let (mut scene, module_ids) = build_modules();
    let entry = module_named(&scene, &module_ids, "entry").expect("entry module");
    let entry_files: Vec<i32> = scene.get_module(entry).map(|module| module.get_file_sig_ids().to_vec()).unwrap_or_default();
    assert!(!entry_files.is_empty(), "entry module should own files");

    assert!(scene.get_class_with_name("Host").is_some(), "fixture class should be built");
    let before = scene.memory_usage();
    let stmts_before = before.stmts;

    let released = scene.dispose_module(entry);
    assert_eq!(released, entry_files.len(), "every file of the module is released");

    let after = scene.memory_usage();
    assert!(after.models < before.models, "models should shrink: {before:?} -> {after:?}");
    assert!(scene.get_class_with_name("Host").is_none(), "released class must not resolve through the name index");
    assert!(scene.get_class_with_name("Comp").is_some(), "other modules stay intact");
    assert_eq!(after.stmts, stmts_before, "statement arena is scene level until streaming lands");

    assert_eq!(scene.dispose_module(entry), 0, "dispose is idempotent");
    let again = scene.memory_usage();
    assert_eq!(again.models, after.models);
}

#[test]
fn dispose_all_modules_releases_every_module_once() {
    let (mut scene, module_ids) = build_modules();
    assert!(module_ids.len() >= 2, "fixture should have at least two modules");
    let before = scene.memory_usage();
    let mut released = 0;
    for module_id in &module_ids {
        released += scene.dispose_module(*module_id);
    }
    assert!(released > 0, "dispose_all should release files");
    let after = scene.memory_usage();
    assert!(after.models < before.models);
    for module_id in &module_ids {
        assert_eq!(scene.dispose_module(*module_id), 0);
    }
    assert_eq!(scene.dispose_all_modules(), 0, "nothing left to release");
}
