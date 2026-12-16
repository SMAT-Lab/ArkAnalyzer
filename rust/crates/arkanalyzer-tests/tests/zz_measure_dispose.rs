use arkanalyzer::{ModuleBuildOptions, Scene};
use arkanalyzer_core::config::SceneConfig;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

#[test]
fn measure_dispose_rss() {
    let project = match std::env::var("ARK_DISPOSE_PROJECT") {
        Ok(path) => PathBuf::from(path),
        Err(_) => repo_root().join("tests/resources/dependency/exampleProject/MyApplication4Files"),
    };
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    let stats = scene.build_scene_by_module(&config, &ModuleBuildOptions { dispose_modules: false });
    let before = scene.memory_usage();
    println!("before dispose: {before:?}");
    let mut released = 0usize;
    for entry in &stats {
        released += scene.dispose_module(entry.module_id);
    }
    let after = scene.memory_usage();
    println!("released files: {released}");
    println!("after dispose: {after:?}");
    println!("rss drop: {:.1} MB -> {:.1} MB", before.rss_mb(), after.rss_mb());
}
