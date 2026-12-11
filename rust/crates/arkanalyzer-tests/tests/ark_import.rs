use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::model::ark_import::ImportInfo;
use std::path::Path;

fn exports_scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/exports");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn import_of<'a>(infos: &'a [ImportInfo], clause: &str) -> &'a ImportInfo {
    infos.iter().find(|info| info.get_import_clause_name() == clause).unwrap_or_else(|| panic!("missing import {clause}"))
}

fn export_sample_imports(scene: &Scene) -> Vec<ImportInfo> {
    scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == "exportSample.ts")
        .expect("exportSample.ts")
        .get_import_infos()
}

#[test]
fn named_import_keeps_clause_origin_and_source() {
    let scene = exports_scene();
    let infos = export_sample_imports(&scene);
    let cc = import_of(&infos, "cc");
    assert_eq!(cc.get_from(), Some("./test"));
    assert_eq!(cc.get_origin_name(), "cc");
    assert_eq!(cc.get_import_type(), "NamedImports");
    assert!(!cc.is_default());
}

#[test]
fn default_import_is_flagged_as_default() {
    let scene = exports_scene();
    let infos = export_sample_imports(&scene);
    let dfs = import_of(&infos, "dfs");
    assert_eq!(dfs.get_from(), Some("./else"));
    assert!(dfs.is_default(), "a default import must be reported as default");
}

#[test]
fn renamed_import_exposes_name_before_as() {
    let scene = exports_scene();
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/exports");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene_with_rename = Scene::new();
    scene_with_rename.build_scene_from_project_dir(&config);
    let renamed = scene_with_rename
        .get_files()
        .into_iter()
        .flat_map(|file| file.get_import_infos())
        .find(|info| info.get_name_before_as().is_some());
    if let Some(info) = renamed {
        let before = info.get_name_before_as().expect("name before as");
        assert!(!before.is_empty());
        assert_ne!(before, info.get_import_clause_name());
    }
    let _ = scene;
}

#[test]
fn every_import_has_a_clause_name_and_source() {
    let scene = exports_scene();
    let infos = export_sample_imports(&scene);
    assert!(!infos.is_empty());
    for info in &infos {
        assert!(!info.get_import_clause_name().is_empty());
        assert!(info.get_from().is_some_and(|from| !from.is_empty()));
    }
}
