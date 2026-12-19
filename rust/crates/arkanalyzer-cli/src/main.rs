// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

mod cg;
mod cli;
mod pta;

use std::path::Path;
use std::process::ExitCode;

use arkanalyzer::{DumpFormat, Scene, SceneConfig, build_scene_config_from_project, dump_file_with};

#[global_allocator]
static GLOBAL_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    match cli::parse() {
        Ok(cli::Invocation::Dump(opts)) => run_dump(opts),
        Ok(cli::Invocation::Ir(opts)) => run_ir(opts),
        Ok(cli::Invocation::Cg(opts)) => cg::run(opts),
        Ok(cli::Invocation::Pta(opts)) => pta::run(opts),
        Err(error) => {
            let _ = error.print();
            ExitCode::from(2)
        }
    }
}

fn parse_format(format: &str) -> Option<DumpFormat> {
    match format {
        "text" => Some(DumpFormat::Text),
        "json" => Some(DumpFormat::Json),
        "dot" => Some(DumpFormat::Dot),
        _ => None,
    }
}

fn run_dump(opts: cli::DumpOpts) -> ExitCode {
    let Some(format) = parse_format(&opts.format) else {
        eprintln!("unsupported format: {}", opts.format);
        return ExitCode::from(2);
    };
    run_dump_with_format(opts, format)
}

fn run_ir(opts: cli::IrOpts) -> ExitCode {
    let normalized = opts.format.to_lowercase();
    let Some(format) = parse_format(&normalized) else {
        eprintln!("Unsupported ir format: {}. Expected one of: json, text, dot", opts.format);
        return ExitCode::from(2);
    };
    let dump = cli::DumpOpts {
        project: Some(opts.input),
        config: None,
        format: normalized,
        output: opts.output,
        infer: if opts.infer { 1 } else { 0 },
        statistics: opts.statistics,
        ohos_sdk_home: opts.ohos_sdk_home,
        threads: opts.threads,
    };
    run_dump_with_format(dump, format)
}

fn run_dump_with_format(opts: cli::DumpOpts, format: DumpFormat) -> ExitCode {
    let extension = match format {
        DumpFormat::Text => "ir",
        DumpFormat::Json => "json",
        DumpFormat::Dot => "dot",
        _ => "dump",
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
    if let Some(threads) = opts.threads {
        config.options.parse_threads = threads;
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
    let file_ids: Vec<i32> = (boundary..(size as i32)).collect();
    let string_type_id = scene.registry.string_type_id();
    let parallelism = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8);
    let chunk_size = file_ids.len().div_ceil(parallelism).max(1);
    let first_error = if file_ids.is_empty() {
        None
    } else {
        dump_file_chunks(&file_ids, &scene, &opts.output, format, extension, string_type_id, chunk_size)
    };
    if let Some(error) = first_error {
        eprintln!("{error}");
        return ExitCode::from(1);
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

fn dump_file_chunks(file_ids: &[i32], scene: &Scene, output_dir: &str, format: DumpFormat, extension: &str, string_type_id: u32, chunk_size: usize) -> Option<String> {
    let mut first_error: Option<String> = None;
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for chunk in file_ids.chunks(chunk_size) {
            handles.push(scope.spawn(move || dump_chunk(chunk, scene, output_dir, format, extension, string_type_id)));
        }
        for handle in handles {
            let errors = handle.join().unwrap_or_else(|_| vec!["dump worker panicked".to_string()]);
            if first_error.is_none() {
                first_error = errors.into_iter().next();
            }
        }
    });
    first_error
}

fn dump_chunk(chunk: &[i32], scene: &Scene, output_dir: &str, format: DumpFormat, extension: &str, string_type_id: u32) -> Vec<String> {
    let mut errors = Vec::new();
    for &id in chunk {
        if let Some(error) = dump_one_file(scene, id, output_dir, format, extension, string_type_id) {
            errors.push(error);
        }
    }
    errors
}

fn dump_one_file(scene: &Scene, id: i32, output_dir: &str, format: DumpFormat, extension: &str, string_type_id: u32) -> Option<String> {
    let file = scene.registry.file_sig_canonicalizer.get_model(id as usize)?;
    let name = file.get_name(&scene.registry);
    let path = format!("{}/{}.{}", output_dir, name, extension);
    if let Some(parent) = Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let output = match dump_file_with(scene, file, format, string_type_id) {
        Ok(output) => output,
        Err(error) => return Some(format!("cannot dump {name}: {error}")),
    };
    if std::fs::write(&path, output).is_err() {
        return Some(format!("cannot write {path}"));
    }
    None
}
