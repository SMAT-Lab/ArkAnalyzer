//! Measured process for `cargo xtask profile`.
//!
//! Builds a Scene in this process. It does not load the napi addon.
//! The counting allocator covers Scene construction and type inference only.

use arkanalyzer::{Scene, build_scene_config_from_project};
use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

static ALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        tally(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        tally(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        tally(new_size.saturating_sub(layout.size()));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn tally(size: usize) {
    ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
    ALLOC_BYTES.fetch_add(size as u64, Ordering::Relaxed);
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct Args {
    project: String,
    infer: u32,
    retain_source: bool,
    quiet: bool,
    report: Option<String>,
    report_text: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        project: "tests/resources/scene".to_string(),
        infer: 1,
        retain_source: false,
        quiet: false,
        report: None,
        report_text: None,
    };
    let mut raw = std::env::args().skip(1);
    while let Some(flag) = raw.next() {
        match flag.as_str() {
            "--retain-source" => args.retain_source = true,
            "--quiet" => args.quiet = true,
            "--project" => args.project = raw.next().ok_or_else(|| "missing value for --project".to_string())?,
            "--infer" => {
                let value = raw.next().ok_or_else(|| "missing value for --infer".to_string())?;
                args.infer = value.parse::<u32>().map_err(|_| format!("invalid --infer value: {value}"))?;
            }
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

fn run() -> Result<(), String> {
    let args = parse_args()?;
    if !Path::new(&args.project).exists() {
        return Err(format!("project not found: {}", args.project));
    }

    let mut config = build_scene_config_from_project(&args.project, None, None);
    config.options.enable_statistics = true;
    config.options.save_source_code_by_default = args.retain_source;

    let calls_before = ALLOC_CALLS.load(Ordering::Relaxed);
    let bytes_before = ALLOC_BYTES.load(Ordering::Relaxed);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(args.infer);
    let alloc_calls = ALLOC_CALLS.load(Ordering::Relaxed).saturating_sub(calls_before);
    let alloc_bytes = ALLOC_BYTES.load(Ordering::Relaxed).saturating_sub(bytes_before);

    let text = scene.statistics_report().unwrap_or_default();
    if !args.quiet {
        println!("project: {}", args.project);
        println!("retain source: {}", args.retain_source);
        println!("files: {} (project {})", scene.registry.file_sig_canonicalizer.size(), scene.get_files().len());
        println!("classes: {}", scene.get_classes().len());
        println!("methods: {}", scene.get_methods().len());
        println!("fields: {}", scene.get_fields().len());
        println!("allocations: {alloc_calls} calls, {:.1} MiB requested", alloc_bytes as f64 / 1_048_576.0);
        println!();
        print!("{text}");
    }
    if let Some(path) = &args.report_text {
        write_file(path, &text)?;
    }
    if let Some(path) = &args.report {
        let statistics: serde_json::Value = serde_json::from_str(&scene.statistics.report_json()).unwrap_or_else(|_| serde_json::json!({}));
        let report = serde_json::json!({
            "project": args.project,
            "inferTimes": args.infer,
            "retainSource": args.retain_source,
            "files": scene.registry.file_sig_canonicalizer.size(),
            "projectFiles": scene.get_files().len(),
            "classes": scene.get_classes().len(),
            "methods": scene.get_methods().len(),
            "fields": scene.get_fields().len(),
            "allocCalls": alloc_calls,
            "allocBytes": alloc_bytes,
            "allocScope": "scene-build-and-infer",
            "statistics": statistics,
        });
        let body = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
        write_file(path, &body)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
