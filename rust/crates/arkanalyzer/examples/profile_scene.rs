use arkanalyzer::{Scene, build_scene_config_from_project};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let retain_source = args.iter().any(|arg| arg == "--retain-source");
    let json_path = args.iter().position(|arg| arg == "--json").and_then(|index| args.get(index + 1)).cloned();
    let json_index = args.iter().position(|arg| arg == "--json");
    let positional: Vec<&String> = args
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(index, arg)| !arg.starts_with("--") && json_index.map(|json| *index != json + 1).unwrap_or(true))
        .map(|(_, arg)| arg)
        .collect();
    let project = positional.first().map(|value| (*value).clone()).unwrap_or_else(|| "tests/resources/scene".to_string());
    let infer_times: u32 = positional.get(1).and_then(|value| value.parse().ok()).unwrap_or(1);

    let mut config = build_scene_config_from_project(&project, None, None);
    config.options.enable_statistics = true;
    config.options.save_source_code_by_default = retain_source;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(infer_times);

    println!("project: {project}");
    println!("retain source: {retain_source}");
    println!("files: {} (project {})", scene.registry.file_sig_canonicalizer.size(), scene.get_files().len());
    println!("classes: {}", scene.get_classes().len());
    println!("methods: {}", scene.get_methods().len());
    println!("fields: {}", scene.get_fields().len());
    let dynamic_field_refs = scene
        .ir_arena
        .values
        .iter()
        .filter(|value| matches!(value, arkanalyzer::base::ir::ValueData::InstanceFieldRef { dynamic: true, .. }))
        .count();
    println!("dynamic field refs: {dynamic_field_refs} (values {})", scene.ir_arena.values.len());
    println!();
    print!("{}", scene.statistics_report().unwrap_or_default());
    if let Some(path) = json_path {
        let report = scene.statistics.report_json();
        if let Err(error) = std::fs::write(&path, report) {
            eprintln!("cannot write {path}: {error}");
        } else {
            println!("json: {path}");
        }
    }
}
