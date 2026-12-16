mod cg;
mod cli;
mod pta;

use std::path::Path;
use std::process::ExitCode;

use arkanalyzer::{DumpFormat, Scene, SceneConfig, build_scene_config_from_project, dump_file};

#[global_allocator]
static GLOBAL_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    match cli::parse() {
        Ok(cli::Invocation::Dump(opts)) => run(opts),
        Ok(cli::Invocation::Cg(opts)) => cg::run(opts),
        Ok(cli::Invocation::Pta(opts)) => pta::run(opts),
        Err(error) => {
            let _ = error.print();
            ExitCode::from(2)
        }
    }
}

fn run(opts: cli::DumpOpts) -> ExitCode {
    let format = match opts.format.as_str() {
        "text" => DumpFormat::Text,
        "json" => DumpFormat::Json,
        "dot" => DumpFormat::Dot,
        other => {
            eprintln!("unsupported format: {other}");
            return ExitCode::from(2);
        }
    };
    let extension = match format {
        DumpFormat::Text => "ir",
        DumpFormat::Json => "json",
        DumpFormat::Dot => "dot",
    };
    let (mut config, input) = match &opts.config {
        Some(config_path) => {
            if !Path::new(config_path).exists() {
                eprintln!("config not found: {config_path}");
                return ExitCode::from(2);
            }
            let mut config = SceneConfig::new(None);
            config.build_from_json(config_path);
            (config, config_path.clone())
        }
        None => {
            let project = opts.project.clone().unwrap_or_default();
            if !Path::new(&project).exists() {
                eprintln!("project not found: {project}");
                return ExitCode::from(2);
            }
            (build_scene_config_from_project(&project, opts.ohos_sdk_home.as_deref(), None), project)
        }
    };
    if opts.statistics {
        config.options.enable_statistics = true;
    }
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    if opts.infer > 0 {
        scene.infer_types(opts.infer);
    }
    if let Some(report) = scene.statistics_report() {
        eprintln!("{report}");
    }
    if std::fs::create_dir_all(&opts.output).is_err() {
        eprintln!("cannot create output directory: {}", opts.output);
        return ExitCode::from(1);
    }
    let boundary = scene.registry.first_project_file_sig_id();
    let size = scene.registry.file_sig_canonicalizer.size();
    for id in boundary..(size as i32) {
        let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id as usize).cloned() else {
            continue;
        };
        let name = file.get_name(&scene.registry);
        let path = format!("{}/{}.{}", opts.output, name, extension);
        if let Some(parent) = Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let output = match dump_file(&mut scene, &file, format) {
            Ok(output) => output,
            Err(error) => {
                eprintln!("cannot dump {name}: {error}");
                return ExitCode::from(1);
            }
        };
        if std::fs::write(&path, output).is_err() {
            eprintln!("cannot write {path}");
            return ExitCode::from(1);
        }
    }
    println!(
        "{{\"input\":{},\"format\":{},\"outputDir\":{},\"fileCount\":{}}}",
        serde_json::to_string(&input).unwrap_or_default(),
        serde_json::to_string(&opts.format).unwrap_or_default(),
        serde_json::to_string(&opts.output).unwrap_or_default(),
        size
    );
    ExitCode::SUCCESS
}
