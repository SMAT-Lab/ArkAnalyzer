use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn baseline_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines")
}

fn baseline_fixtures() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(baseline_root())
        .expect("baseline directory")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .collect();
    names.sort();
    names
}

#[test]
fn rust_text_ir_matches_every_typescript_baseline() {
    let fixtures = baseline_fixtures();
    assert!(!fixtures.is_empty(), "no baseline fixtures found");
    let mut compared_files = 0;
    let mut compared_fixtures = 0;
    for fixture in fixtures {
        let project = repo_root().join("tests/resources").join(&fixture);
        assert!(project.is_dir(), "missing resource directory for baseline {fixture}");
        let mut config = SceneConfig::new(None);
        config.build_from_project_dir(&project.to_string_lossy(), &[]);
        let mut scene = Scene::new();
        scene.build_scene_from_project_dir(&config);
        scene.infer_types(1);
        let baseline_dir = baseline_root().join(&fixture);
        let has_nested = std::fs::read_dir(&baseline_dir)
            .expect("baseline fixture directory")
            .filter_map(|entry| entry.ok())
            .any(|entry| entry.path().is_dir());
        if has_nested {
            continue;
        }
        let baseline_files: Vec<String> = std::fs::read_dir(&baseline_dir)
            .expect("baseline fixture directory")
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
            .filter(|name| name.ends_with(".ir"))
            .collect();
        assert!(!baseline_files.is_empty(), "baseline fixture {fixture} has no .ir files");
        let mut fixture_compared = 0;
        for file in scene.get_files() {
            let name = file.get_name(&scene.registry);
            let baseline_path = baseline_dir.join(format!("{name}.ir"));
            if !baseline_path.exists() {
                continue;
            }
            let expected = std::fs::read_to_string(&baseline_path).expect("baseline file");
            let actual = dump_file_to_ir(&mut scene, &file);
            assert_eq!(actual, expected, "text IR drifted from the TypeScript baseline: {fixture}/{name}");
            fixture_compared += 1;
        }
        assert_eq!(
            fixture_compared,
            baseline_files.len(),
            "every pinned baseline of {fixture} must be exercised (compared {fixture_compared} of {})",
            baseline_files.len()
        );
        compared_fixtures += 1;
        compared_files += fixture_compared;
    }
    assert!(compared_fixtures > 5, "expected several fixtures to compare, got {compared_fixtures}");
    assert!(compared_files > 10, "expected several files to compare, got {compared_files}");
}
