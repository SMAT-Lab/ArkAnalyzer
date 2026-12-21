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

//! Shared measured process for the `perf_scene` and `perf_streaming` examples.
//!
//! Builds a Scene in this process. It does not load the napi addon.
//! The examples install the global allocator; this module reads the allocation counters.
//! After inference it prints a live object breakdown of process RSS: each row is one
//! object family, and `rss peak` is the high-water mark (`resident_size_max` / `VmHWM`).

use crate::counting::{ALLOC_BYTES, ALLOC_CALLS, ALLOC_COUNTING};
use arkanalyzer::{BudgetOutcome, ModuleBuildOptions, ModuleBuildReport, Scene, SceneBuildReport, build_scene_config_from_project};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::Ordering;
use std::time::Instant;

const DEFAULT_MEMORY_BUDGET_BYTES: u64 = 1 << 30;
const DEFAULT_EVICT_AT: f32 = 0.8;

struct Args {
    project: String,
    retain_source: bool,
    alloc_count: bool,
    streaming: bool,
    streaming_progress: bool,
    dispose_modules: bool,
    memory_budget_bytes: Option<u64>,
    evict_at: f32,
    quiet: bool,
    report: Option<String>,
    report_text: Option<String>,
    allocator: &'static str,
    counting: bool,
    parse_threads: Option<usize>,
}

fn parse_args(allocator: &'static str, counting: bool) -> Result<Args, String> {
    let mut args = Args {
        project: "tests/resources/scene".to_string(),
        retain_source: false,
        alloc_count: false,
        streaming: false,
        streaming_progress: false,
        dispose_modules: false,
        memory_budget_bytes: None,
        evict_at: DEFAULT_EVICT_AT,
        quiet: false,
        report: None,
        report_text: None,
        allocator,
        counting,
        parse_threads: None,
    };
    let mut raw = std::env::args().skip(1);
    while let Some(flag) = raw.next() {
        match flag.as_str() {
            "--retain-source" => args.retain_source = true,
            "--alloc-count" => args.alloc_count = true,
            "--streaming" => args.streaming = true,
            "--streaming-progress" => args.streaming_progress = true,
            "--dispose-modules" => args.dispose_modules = true,
            "--memory-budget-bytes" => {
                let value = raw.next().ok_or_else(|| "missing value for --memory-budget-bytes".to_string())?;
                args.memory_budget_bytes = Some(value.parse::<u64>().map_err(|_| format!("invalid --memory-budget-bytes value: {value}"))?);
            }
            "--evict-at" => {
                let value = raw.next().ok_or_else(|| "missing value for --evict-at".to_string())?;
                args.evict_at = value.parse::<f32>().map_err(|_| format!("invalid --evict-at value: {value}"))?;
            }
            "--quiet" => args.quiet = true,
            "--threads" => {
                let value = raw.next().ok_or_else(|| "missing value for --threads".to_string())?;
                args.parse_threads = Some(value.parse::<usize>().map_err(|_| format!("invalid --threads value: {value}"))?);
            }
            "--project" => args.project = raw.next().ok_or_else(|| "missing value for --project".to_string())?,
            "--report" => args.report = Some(raw.next().ok_or_else(|| "missing value for --report".to_string())?),
            "--report-text" => args.report_text = Some(raw.next().ok_or_else(|| "missing value for --report-text".to_string())?),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(args)
}

fn write_file(path: &str, contents: &str) -> Result<(), String> {
    let path = Path::new(path);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    std::fs::write(path, contents).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn budget_label(outcome: BudgetOutcome) -> String {
    match outcome {
        BudgetOutcome::Within => "Within".to_string(),
        BudgetOutcome::Evicted(count) => format!("Evicted({count})"),
        BudgetOutcome::Exceeded => "Exceeded".to_string(),
    }
}

fn print_streaming(report: &SceneBuildReport, rows: &[ModuleBuildReport], evict_at: f32) {
    println!(
        "streaming build: {} modules, budget {} bytes, evict_at {:.2}, outcome {}, elapsed {:.1} ms",
        report.modules,
        report.budget_bytes.map(|bytes| bytes.to_string()).unwrap_or_else(|| "none".to_string()),
        evict_at,
        budget_label(report.budget_outcome),
        report.elapsed_ms
    );
    println!(
        "  files: {} built, {} disposed; ir released: {}; skipped modules: {}",
        report.files_built, report.files_disposed, report.ir_released, report.skipped_modules
    );
    println!(
        "  rss: baseline {:.1} MB, peak {:.1} MB (increment {:.1} MB), final {:.1} MB",
        report.baseline_rss_bytes as f64 / 1_048_576.0,
        report.peak_rss_bytes as f64 / 1_048_576.0,
        report.peak_rss_bytes.saturating_sub(report.baseline_rss_bytes) as f64 / 1_048_576.0,
        report.live.rss_bytes as f64 / 1_048_576.0
    );
    println!(
        "  live: {} values, {} stmts, {} cfgs, {} models, {} strings",
        report.live.values, report.live.stmts, report.live.cfgs, report.live.models, report.live.strings
    );
    println!(
        "  {:<28} {:>5} {:>11} {:>10} {:>8} {:>9} {:>9} {:>8}  outcome",
        "module", "files", "elapsed ms", "peak MB", "models", "values", "stmts", "cfgs"
    );
    for module in rows {
        println!(
            "  {:<28} {:>5} {:>11.1} {:>10.1} {:>8} {:>9} {:>9} {:>8}  {}",
            module.module_name,
            module.files_built,
            module.elapsed_ms,
            module.peak_rss_bytes as f64 / 1_048_576.0,
            module.models,
            module.values,
            module.stmts,
            module.cfgs,
            budget_label(module.budget_outcome)
        );
    }
}

fn run(allocator: &'static str, counting: bool) -> Result<(), String> {
    let args = parse_args(allocator, counting)?;
    if args.alloc_count && !args.counting {
        return Err("--alloc-count is only available with the counting allocator used by perf_scene".to_string());
    }
    if !Path::new(&args.project).exists() {
        return Err(format!("project not found: {}", args.project));
    }

    ALLOC_COUNTING.store(args.alloc_count && args.counting, Ordering::Relaxed);
    let mut config = build_scene_config_from_project(&args.project, None, None);
    config.options.enable_statistics = true;
    config.options.save_source_code_by_default = args.retain_source;
    if let Some(threads) = args.parse_threads {
        config.options.parse_threads = threads;
    }

    let calls_before = ALLOC_CALLS.load(Ordering::Relaxed);
    let bytes_before = ALLOC_BYTES.load(Ordering::Relaxed);
    let mut scene = Scene::new();
    let build_started = Instant::now();
    let mut streaming_report: Option<SceneBuildReport> = None;
    let mut streaming_rows: Vec<ModuleBuildReport> = Vec::new();
    if args.streaming {
        let options = ModuleBuildOptions {
            dispose_modules: args.dispose_modules,
            memory_budget_bytes: Some(args.memory_budget_bytes.unwrap_or(DEFAULT_MEMORY_BUDGET_BYTES)),
            evict_at: args.evict_at,
        };
        let mut rows = Vec::new();
        let progress = args.streaming_progress;
        streaming_report = Some(scene.build_scene_streaming(&config, &options, |_, module| {
            if progress {
                eprintln!(
                    "[stream] {} files={} elapsed={:.1}ms peak={:.1}MB models={} values={} outcome={}",
                    module.module_name,
                    module.files_built,
                    module.elapsed_ms,
                    module.peak_rss_bytes as f64 / 1_048_576.0,
                    module.models,
                    module.values,
                    budget_label(module.budget_outcome)
                );
            }
            rows.push(module.clone());
        }));
        streaming_rows = rows;
    } else {
        scene.build_scene_from_project_dir(&config);
    }
    let build_ms = build_started.elapsed().as_secs_f64() * 1000.0;
    scene.infer_types(1);
    let alloc_calls = ALLOC_CALLS.load(Ordering::Relaxed).saturating_sub(calls_before);
    let alloc_bytes = ALLOC_BYTES.load(Ordering::Relaxed).saturating_sub(bytes_before);
    let allocator_mapped_bytes = allocator_mapped_bytes(args.counting);

    let mut text = scene.statistics_report().unwrap_or_default();
    let objects = scene.memory_objects();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&objects.report_text());
    if !args.quiet {
        println!("project: {}", args.project);
        println!("allocator: {}", args.allocator);
        println!("retain source: {}", args.retain_source);
        println!("files: {} (project {})", scene.registry.file_sig_canonicalizer.size(), scene.get_files().len());
        println!("classes: {}", scene.get_classes().len());
        println!("methods: {}", scene.get_methods().len());
        println!("fields: {}", scene.get_fields().len());
        if let Some(streaming) = &streaming_report {
            print_streaming(streaming, &streaming_rows, args.evict_at);
        }
        if args.alloc_count {
            println!("allocations: {alloc_calls} calls, {:.1} MiB requested", alloc_bytes as f64 / 1_048_576.0);
        } else if args.counting {
            println!("allocations: off (pass --alloc-count)");
        } else {
            println!("allocations: off (the page allocator has no call counter)");
        }
        if let Some(mapped) = allocator_mapped_bytes {
            println!("allocator mapped: {:.1} MiB", mapped as f64 / 1_048_576.0);
        }
        println!();
        print!("{text}");
    }
    if let Some(path) = &args.report_text {
        write_file(path, &text)?;
    }
    if let Some(path) = &args.report {
        let statistics: serde_json::Value = serde_json::from_str(&scene.statistics.report_json()).unwrap_or_else(|_| serde_json::json!({}));
        let streaming = streaming_report.as_ref().map(|report| {
            let evicted_modules = report.per_module.iter().filter(|module| module.ir_released > 0 || module.files_disposed > 0).count();
            let per_module: Vec<serde_json::Value> = report
                .per_module
                .iter()
                .map(|module| {
                    serde_json::json!({
                        "moduleId": module.module_id,
                        "moduleName": module.module_name,
                        "filesBuilt": module.files_built,
                        "filesDisposed": module.files_disposed,
                        "irReleased": module.ir_released,
                        "elapsedMs": module.elapsed_ms,
                        "rssBytes": module.rss_bytes,
                        "peakRssBytes": module.peak_rss_bytes,
                        "models": module.models,
                        "values": module.values,
                        "stmts": module.stmts,
                        "cfgs": module.cfgs,
                        "budgetOutcome": budget_label(module.budget_outcome),
                    })
                })
                .collect();
            serde_json::json!({
                "memoryBudgetBytes": report.budget_bytes,
                "evictAt": args.evict_at,
                "disposeModules": args.dispose_modules,
                "budgetOutcome": budget_label(report.budget_outcome),
                "evictedModules": evicted_modules,
                "modules": report.modules,
                "skippedModules": report.skipped_modules,
                "filesBuilt": report.files_built,
                "filesDisposed": report.files_disposed,
                "irReleased": report.ir_released,
                "baselineRssBytes": report.baseline_rss_bytes,
                "peakRssBytes": report.peak_rss_bytes,
                "incrementRssBytes": report.peak_rss_bytes.saturating_sub(report.baseline_rss_bytes),
                "finalRssBytes": report.live.rss_bytes,
                "elapsedMs": report.elapsed_ms,
                "buildElapsedMs": build_ms,
                "live": {
                    "values": report.live.values,
                    "stmts": report.live.stmts,
                    "cfgs": report.live.cfgs,
                    "models": report.live.models,
                    "strings": report.live.strings,
                },
                "perModule": per_module,
            })
        });
        let report = serde_json::json!({
            "project": args.project,
            "allocator": args.allocator,
            "retainSource": args.retain_source,
            "parseThreads": args.parse_threads,
            "files": scene.registry.file_sig_canonicalizer.size(),
            "projectFiles": scene.get_files().len(),
            "classes": scene.get_classes().len(),
            "methods": scene.get_methods().len(),
            "fields": scene.get_fields().len(),
            "allocCountEnabled": args.alloc_count && args.counting,
            "allocCalls": alloc_calls,
            "allocBytes": alloc_bytes,
            "allocScope": "scene-build-and-infer",
            "allocatorMappedBytes": allocator_mapped_bytes,
            "streaming": streaming,
            "statistics": statistics,
            "memoryObjects": objects.json(),
        });
        let body = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
        write_file(path, &body)?;
    }
    Ok(())
}

#[cfg(unix)]
fn allocator_mapped_bytes(counting: bool) -> Option<u64> {
    (!counting).then(|| crate::page_alloc::mapped_bytes() as u64)
}

#[cfg(not(unix))]
fn allocator_mapped_bytes(_counting: bool) -> Option<u64> {
    None
}

pub fn main(allocator: &'static str, counting: bool) -> ExitCode {
    match run(allocator, counting) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
