use arkanalyzer::{Scene, SceneConfig, dump_project_text};
use std::io::Write;

fn main() -> std::io::Result<()> {
    let project = std::env::args().nth(1).expect("usage: dump_ir <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    std::io::stdout().write_all(dump_project_text(&mut scene).as_bytes())
}
