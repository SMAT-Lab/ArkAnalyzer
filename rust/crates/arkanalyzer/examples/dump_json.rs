use arkanalyzer::{DumpFormat, Scene, SceneConfig, dump_project};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = std::env::args().nth(1).expect("usage: dump_json <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let json = dump_project(&mut scene, DumpFormat::Json)?;
    std::io::stdout().write_all(json.as_bytes())?;
    Ok(())
}
