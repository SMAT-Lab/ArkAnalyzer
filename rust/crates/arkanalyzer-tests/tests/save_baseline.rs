use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn baseline_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines/cfg-conditionalOperator")
}

#[test]
fn rust_text_ir_matches_the_typescript_baseline() {
    let project = repo_root().join("tests/resources/cfg/conditionalOperator");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let files = scene.get_files();
    assert!(!files.is_empty());
    let mut compared = 0;
    let mut checked_names: Vec<String> = Vec::new();
    for file in files {
        let name = file.get_name(&scene.registry);
        let baseline_path = baseline_dir().join(format!("{name}.ir"));
        if !baseline_path.exists() {
            continue;
        }
        let expected = std::fs::read_to_string(&baseline_path).expect("baseline");
        let actual = dump_file_to_ir(&mut scene, &file);
        assert_eq!(actual, expected, "text IR drifted from the TypeScript baseline for {name}");
        checked_names.push(name);
        compared += 1;
    }
    assert!(compared > 0, "no baseline was compared: {checked_names:?}");
}
