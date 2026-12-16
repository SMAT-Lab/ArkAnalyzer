//! Build `perf_scene`, run it, and attach `sample(1)` on macOS.

use super::cli::{BuildMode, MeasureArgs};
use super::hot;
use super::report::{self, PrintedRun};
use crate::workspace;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// `sample` suspends every thread this often. Its default of 1 ms dominates a long build.
const SAMPLE_INTERVAL_MS: &str = "10";
/// Stop sampling after this many seconds so the rest of the build runs uninterrupted.
const SAMPLE_SECONDS: &str = "20";

pub(super) struct MeasureResult {
    pub(super) ok: bool,
    pub(super) scene_json: Option<PathBuf>,
}

pub(super) fn run(flags: &[String], mode: BuildMode) -> MeasureResult {
    let args = match super::cli::parse_measure_args(flags, mode) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            return failed();
        }
    };
    let root = workspace::canonical_root();
    if !build_example(&root, mode) {
        return failed();
    }
    let binary = example_binary(&root, mode);
    if !binary.exists() {
        eprintln!("scene binary not found: {}", binary.display());
        return failed();
    }
    let out = match prepare_out(&root, &args) {
        Ok(out) => out,
        Err(error) => {
            eprintln!("{error}");
            return failed();
        }
    };
    let started = Instant::now();
    let mut child = match spawn_scene(&root, &binary, &args, &out) {
        Ok(child) => child,
        Err(error) => {
            eprintln!("{error}");
            return failed();
        }
    };
    let pid = child.id();
    let sample_file = out.join("rust-hot.txt");
    let sample = if args.hot_top == 0 { None } else { start_sample(pid, &sample_file, &out) };
    let status = match child.wait() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("cannot wait for the scene process: {error}");
            return failed();
        }
    };
    let wall = started.elapsed();
    finish_sample(sample);
    finish_report(&root, &args, &out, pid, wall, status.code().unwrap_or(1), status.success())
}

fn failed() -> MeasureResult {
    MeasureResult { ok: false, scene_json: None }
}

fn prepare_out(root: &Path, args: &MeasureArgs) -> Result<PathBuf, String> {
    let out = match &args.out {
        Some(path) => workspace::resolve_under(root, path),
        None => root.join("output").join("rust-perf").join(utc_stamp_now()),
    };
    std::fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;
    Ok(out)
}

fn spawn_scene(root: &Path, binary: &Path, args: &MeasureArgs, out: &Path) -> Result<std::process::Child, String> {
    let scene_json = out.join("scene.json");
    let stage_text = out.join("stage-report.txt");
    println!("running {} --project {} --infer {}", binary.display(), args.project, args.infer);
    Command::new(binary)
        .arg("--project")
        .arg(&args.project)
        .arg("--infer")
        .arg(args.infer.to_string())
        .args(args.retain_source.then_some("--retain-source"))
        .arg("--quiet")
        .arg("--report")
        .arg(&scene_json)
        .arg("--report-text")
        .arg(&stage_text)
        .current_dir(root)
        .spawn()
        .map_err(|error| format!("cannot run {}: {error}", binary.display()))
}

fn finish_sample(sample: Option<std::process::Child>) {
    let Some(mut sample) = sample else {
        return;
    };
    if !wait_timeout(&mut sample, Duration::from_secs(120)) {
        eprintln!("sample(1) did not exit after the scene process; stopped it");
    }
}

fn finish_report(root: &Path, args: &MeasureArgs, out: &Path, pid: u32, wall: Duration, exit_code: i32, process_ok: bool) -> MeasureResult {
    let scene_json = out.join("scene.json");
    let stage_text = out.join("stage-report.txt");
    let sample_file = out.join("rust-hot.txt");
    let scene = std::fs::read_to_string(&scene_json).ok().and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let stages_text = std::fs::read_to_string(&stage_text).unwrap_or_default();
    let hot = hot::parse_file(&sample_file);
    let printed = PrintedRun {
        args,
        pid,
        wall,
        exit_code,
        scene: scene.as_ref(),
        stages_text: &stages_text,
        hot: &hot,
        out,
    };
    report::print_analysis(&printed);
    if let Err(error) = report::write_summary(&printed) {
        eprintln!("{error}");
        return failed();
    }
    if let Some(path) = &args.json {
        if let Err(error) = report::copy_summary(&out.join("summary.json"), &workspace::resolve_under(root, path)) {
            eprintln!("{error}");
            return failed();
        }
    }
    MeasureResult {
        ok: process_ok && scene.is_some(),
        scene_json: scene_json.exists().then_some(scene_json),
    }
}

fn build_example(root: &Path, mode: BuildMode) -> bool {
    let manifest = root.join("rust").join("Cargo.toml");
    let profile = mode.cargo_profile();
    println!("+ cargo build --profile {profile} --manifest-path {} -p arkanalyzer --example perf_scene", manifest.display());
    Command::new("cargo")
        .arg("build")
        .arg("--profile")
        .arg(profile)
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("-p")
        .arg("arkanalyzer")
        .arg("--example")
        .arg("perf_scene")
        .current_dir(root)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn example_binary(root: &Path, mode: BuildMode) -> PathBuf {
    let mut path = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("rust").join("target"));
    path.push(mode.target_dir());
    path.push("examples");
    path.push("perf_scene");
    #[cfg(windows)]
    path.set_extension("exe");
    path
}

fn start_sample(pid: u32, file: &Path, out: &Path) -> Option<std::process::Child> {
    if !cfg!(target_os = "macos") || !Path::new("/usr/bin/sample").exists() {
        return None;
    }
    let log_path = out.join("sample.log");
    let log = match std::fs::File::create(&log_path) {
        Ok(log) => log,
        Err(error) => {
            eprintln!("cannot write {}: {error}", log_path.display());
            return None;
        }
    };
    println!("sampling pid {pid} for {SAMPLE_SECONDS}s every {SAMPLE_INTERVAL_MS} ms with sample(1) -> {}", file.display());
    match Command::new("/usr/bin/sample")
        .arg(pid.to_string())
        .arg(SAMPLE_SECONDS)
        .arg(SAMPLE_INTERVAL_MS)
        .arg("-mayDie")
        .arg("-file")
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log))
        .spawn()
    {
        Ok(child) => Some(child),
        Err(error) => {
            eprintln!("cannot start sample: {error}");
            None
        }
    }
}

fn wait_timeout(child: &mut std::process::Child, timeout: Duration) -> bool {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
}

fn utc_stamp_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_secs()).unwrap_or(0);
    utc_stamp(secs)
}

fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3600;
    let minute = (tod % 3600) / 60;
    let second = tod % 60;
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

fn civil_from_days(days: i64) -> (i64, u64, u64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let mut year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_epoch_as_utc() {
        assert_eq!(utc_stamp(0), "19700101-000000");
        assert_eq!(utc_stamp(86_400), "19700102-000000");
    }
}
