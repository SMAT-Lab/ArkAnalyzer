use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::snapshot::dump_module_snapshot;
use arkanalyzer_core::scene::{ModuleBuildOptions, Scene};
use serde_json::Value;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/modules/project");

#[test]
fn module_snapshot_contains_only_the_module_files() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let module_ids: Vec<i32> = (0..scene.get_module_count() as i32).collect();
    assert!(!module_ids.is_empty());
    let mut checked = 0usize;
    for module_id in module_ids {
        let module = scene.get_module(module_id).expect("module");
        let module_file_ids: Vec<i64> = module.get_file_sig_ids().iter().map(|id| *id as i64).collect();
        let raw = dump_module_snapshot(&scene, module_id, false).expect("module snapshot");
        let value: Value = serde_json::from_str(&raw).expect("valid json");
        let snapshot_file_ids: Vec<i64> = value["files"]["id"].as_array().unwrap().iter().filter_map(|id| id.as_i64()).collect();
        assert_eq!(snapshot_file_ids, module_file_ids, "module {module_id} files must match");
        let expected_classes: usize = module_file_ids
            .iter()
            .map(|file_id| scene.get_classes().into_iter().filter(|class| class.declaring_file_id as i64 == *file_id).count())
            .sum();
        assert_eq!(value["counts"]["classes"].as_u64().unwrap() as usize, expected_classes);
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn unknown_module_yields_none() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_by_module(&config, &ModuleBuildOptions::default());
    assert!(dump_module_snapshot(&scene, i32::MAX, false).is_none());
    assert!(dump_module_snapshot(&scene, -1, false).is_none());
}
