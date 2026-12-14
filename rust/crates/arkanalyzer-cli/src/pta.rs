use std::path::Path;
use std::process::ExitCode;

use arkanalyzer::graph::call_graph::build_call_graph;
use arkanalyzer::graph::pta::config::{ContextType, PointerAnalysisConfig, PtaAnalysisScale};
use arkanalyzer::graph::pta::glue::{pointer_analysis_for_method, pointer_analysis_for_whole_project};
use arkanalyzer::graph::pta::report::{pta_report_json, pta_report_text};
use arkanalyzer::{Scene, build_scene_config_from_project};

use crate::cli::PtaOpts;

fn context_type(name: &str) -> Option<ContextType> {
    match name {
        "callsite" => Some(ContextType::CallSite),
        "obj" => Some(ContextType::Obj),
        "func" => Some(ContextType::Func),
        _ => None,
    }
}

pub fn run(opts: PtaOpts) -> ExitCode {
    let context = match context_type(&opts.context) {
        Some(context) => context,
        None => {
            eprintln!("unsupported context type: {}", opts.context);
            return ExitCode::from(2);
        }
    };
    let config = build_scene_config_from_project(&opts.input, opts.ohos_sdk_home.as_deref(), None);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let cg = build_call_graph(&scene);
    let pta_config = match PointerAnalysisConfig::new(
        opts.k,
        context,
        &opts.output_directory,
        false,
        false,
        false,
        PtaAnalysisScale::WholeProgram,
        arkanalyzer::graph::pta::pts_ds::PtsCollectionType::Set,
    ) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };

    let (analysis, mode) = match &opts.method {
        Some(spec) => {
            let found = scene.get_all_methods().into_iter().find(|method| {
                method
                    .get_signature(&scene.registry)
                    .map(|signature| signature.to_string_repr(&scene.registry).contains(spec.as_str()) || method.get_name(&scene.registry) == *spec)
                    .unwrap_or(false)
            });
            let Some(method) = found else {
                eprintln!("method not found: {spec}");
                return ExitCode::from(2);
            };
            let Some(sig_id) = method.get_method_sig_id() else {
                eprintln!("method has no signature: {spec}");
                return ExitCode::from(2);
            };
            match pointer_analysis_for_method(&scene, &cg, sig_id as i32, &pta_config) {
                Some(outcome) => (outcome.analysis, format!("method:{}", sig_id)),
                None => {
                    eprintln!("pointer analysis failed for {spec}");
                    return ExitCode::from(1);
                }
            }
        }
        None => match pointer_analysis_for_whole_project(&scene, &cg, &pta_config) {
            Some(outcome) => (outcome.analysis, "whole-project".to_string()),
            None => {
                eprintln!("no analysis entries");
                return ExitCode::from(1);
            }
        },
    };

    let content = if opts.format == "text" {
        pta_report_text(&scene, &analysis, &mode)
    } else {
        pta_report_json(&scene, &analysis, &mode)
    };

    if opts.output == "stdout" {
        println!("{content}");
        return ExitCode::SUCCESS;
    }
    if let Some(parent) = Path::new(&opts.output).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&opts.output, format!("{content}\n")).is_err() {
        eprintln!("cannot write {}", opts.output);
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
