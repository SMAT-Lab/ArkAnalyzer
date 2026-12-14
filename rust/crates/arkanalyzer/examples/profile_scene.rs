use arkanalyzer::{Scene, build_scene_config_from_project};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let project = args.get(1).cloned().unwrap_or_else(|| "tests/resources/scene".to_string());
    let infer_times: u32 = args.get(2).and_then(|value| value.parse().ok()).unwrap_or(1);

    let mut config = build_scene_config_from_project(&project, None, None);
    config.options.enable_statistics = true;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(infer_times);

    println!("project: {project}");
    println!("files: {} (project {})", scene.registry.file_sig_canonicalizer.size(), scene.get_files().len());
    println!("classes: {}", scene.get_classes().len());
    println!("methods: {}", scene.get_methods().len());
    println!("fields: {}", scene.get_fields().len());
    println!();
    print!("{}", scene.statistics_report().unwrap_or_default());
}
