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

//! Named external repositories that `profile` can clone and compare.
//!
//! Add a row to `REPOS` for another project. The first positional argument
//! matching `name` clones `fixture` and compares the Scene report with `baseline`.

use super::json::{f64_field, u64_field};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) struct Repo {
    pub(super) name: &'static str,
    url: &'static str,
    fixture: &'static str,
    baseline: &'static str,
}

const REPOS: &[Repo] = &[
    Repo {
        name: "photos",
        url: "https://gitcode.com/openharmony/applications_photos.git",
        fixture: "tests/samples/perf/fixtures/photos",
        baseline: "tests/samples/perf/baseline/photos.json",
    },
    Repo {
        name: "scene_board",
        url: "https://gitcode.com/ProgramAnalysis/scene_board_ext.git",
        fixture: "tests/samples/perf/fixtures/scene_board",
        baseline: "tests/samples/perf/baseline/scene_board.json",
    },
];

pub(super) fn find(name: &str) -> Option<&'static Repo> {
    REPOS.iter().find(|repo| repo.name.eq_ignore_ascii_case(name))
}

pub(super) fn ensure_fixture(root: &Path, repo: &Repo) -> Result<PathBuf, String> {
    let dest = root.join(repo.fixture);
    if dest.join(".git").is_dir() {
        println!("{} fixture: {}", repo.name, dest.display());
        return Ok(dest);
    }
    if dest.exists() {
        return Err(format!("{} fixture exists but is not a git checkout: {}", repo.name, dest.display()));
    }
    let parent = dest.parent().ok_or_else(|| format!("{} fixture has no parent", repo.name))?;
    std::fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    let (ssh_url, https_url) = clone_urls(repo.url);
    if git_clone(&ssh_url, &dest, true).is_ok() {
        return Ok(dest);
    }
    remove_partial_clone(&dest)?;
    if ssh_url == https_url {
        return Err(format!("git clone failed for {ssh_url}"));
    }
    println!("ssh clone failed, retrying with https");
    if let Err(error) = git_clone(&https_url, &dest, false) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(error);
    }
    Ok(dest)
}

/// `https://host/path.git` becomes `git@host:path.git`. SSH is tried first.
fn clone_urls(url: &str) -> (String, String) {
    if let Some(rest) = url.strip_prefix("https://") {
        if let Some((host, path)) = rest.split_once('/') {
            if !host.is_empty() && !path.is_empty() {
                return (format!("git@{host}:{path}"), url.to_string());
            }
        }
    }
    if let Some(rest) = url.strip_prefix("git@") {
        if let Some((host, path)) = rest.split_once(':') {
            if !host.is_empty() && !path.is_empty() {
                return (url.to_string(), format!("https://{host}/{path}"));
            }
        }
    }
    (url.to_string(), url.to_string())
}

fn git_clone(url: &str, dest: &Path, ssh: bool) -> Result<(), String> {
    println!("+ git clone --depth 1 {url} {}", dest.display());
    let mut command = Command::new("git");
    if ssh {
        // Fail instead of prompting, so a missing key can fall through to https.
        command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o StrictHostKeyChecking=accept-new");
    }
    let status = command
        .arg("clone")
        .arg("--depth")
        .arg("1")
        .arg(url)
        .arg(dest)
        .status()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("git clone failed for {url}")) }
}

fn remove_partial_clone(dest: &Path) -> Result<(), String> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|error| format!("cannot remove {}: {error}", dest.display()))?;
    }
    Ok(())
}

pub(super) fn compare(root: &Path, repo: &Repo, current_path: &Path) -> Result<(), String> {
    let baseline_path = root.join(repo.baseline);
    let baseline = load_ts_baseline(&baseline_path)?;
    let current = load_rust_profile(current_path)?;
    print_comparison(repo, &baseline_path, current_path, &baseline, &current);
    Ok(())
}

struct TsStage {
    duration_ms: f64,
    rss_peak_mb: f64,
}

struct TsBaseline {
    total_ms: f64,
    files: Option<u64>,
    classes: Option<u64>,
    methods: Option<u64>,
    rss_peak_mb: f64,
    stages: HashMap<String, TsStage>,
}

struct RustStage {
    duration_ms: f64,
    rss_peak_mb: f64,
}

struct RustProfile {
    total_ms: f64,
    peak_rss_mb: f64,
    project_files: Option<u64>,
    classes: Option<u64>,
    methods: Option<u64>,
    stages: HashMap<String, RustStage>,
}

fn load_ts_baseline(path: &Path) -> Result<TsBaseline, String> {
    let value = read_json(path)?;
    let stages_value = value.get("stages").and_then(Value::as_array).ok_or_else(|| format!("{} has no stages", path.display()))?;
    let mut stages = HashMap::new();
    let mut rss_peak_mb = 0.0f64;
    for stage in stages_value {
        let Some(name) = stage.get("stageName").and_then(Value::as_str) else {
            continue;
        };
        let duration_ms = f64_field(stage, "durationMs").unwrap_or(0.0);
        let rss_peak_mb_stage = f64_field(stage, "rssPeakBytes").unwrap_or(0.0) / (1024.0 * 1024.0);
        rss_peak_mb = rss_peak_mb.max(rss_peak_mb_stage);
        stages.insert(
            name.to_string(),
            TsStage {
                duration_ms,
                rss_peak_mb: rss_peak_mb_stage,
            },
        );
    }
    Ok(TsBaseline {
        total_ms: f64_field(&value, "totalDurationMs").unwrap_or(0.0),
        files: u64_field(&value, "arkFileCount"),
        classes: u64_field(&value, "arkClassCount"),
        methods: u64_field(&value, "arkMethodCount"),
        rss_peak_mb,
        stages,
    })
}

fn load_rust_profile(path: &Path) -> Result<RustProfile, String> {
    let value = read_json(path)?;
    let stats = value.get("statistics").unwrap_or(&value);
    let mut stages = HashMap::new();
    if let Some(entries) = stats.get("stages").and_then(Value::as_array) {
        for stage in entries {
            if stage.get("parent").is_some_and(|parent| !parent.is_null()) {
                continue;
            }
            let Some(name) = stage.get("name").and_then(Value::as_str) else {
                continue;
            };
            let duration_ms = f64_field(stage, "durationMs").unwrap_or(0.0);
            let rss_peak_mb = f64_field(stage, "rssPeakMb").unwrap_or_else(|| f64_field(stage, "rssAfterMb").unwrap_or(0.0).max(f64_field(stage, "rssBeforeMb").unwrap_or(0.0)));
            stages.insert(name.to_string(), RustStage { duration_ms, rss_peak_mb });
        }
    }
    Ok(RustProfile {
        total_ms: f64_field(stats, "totalMs").unwrap_or(0.0),
        peak_rss_mb: f64_field(stats, "peakRssMb").unwrap_or(0.0),
        project_files: u64_field(&value, "projectFiles"),
        classes: u64_field(&value, "classes"),
        methods: u64_field(&value, "methods"),
        stages,
    })
}

fn print_comparison(repo: &Repo, baseline_path: &Path, current_path: &Path, baseline: &TsBaseline, current: &RustProfile) {
    let heading = format!("======== baseline {} ========", repo.name);
    println!();
    println!("{heading}");
    println!("  baseline : {}", baseline_path.display());
    println!("  current  : {}", current_path.display());
    println!("  total    : {}", format_delta(baseline.total_ms, current.total_ms, "ms"));
    println!("  rss peak : {}", format_delta(baseline.rss_peak_mb, current.peak_rss_mb, "MB"));
    print_count("files", baseline.files, current.project_files);
    print_count("classes", baseline.classes, current.classes);
    print_count("methods", baseline.methods, current.methods);
    println!("stages:");
    for (ts_name, rust_name) in [("buildScene", "builder"), ("inferTypes", "inferTypes")] {
        match (baseline.stages.get(ts_name), current.stages.get(rust_name)) {
            (Some(base), Some(curr)) => {
                println!("  {ts_name} -> {rust_name}");
                println!("    duration : {}", format_delta(base.duration_ms, curr.duration_ms, "ms"));
                println!("    rss peak : {}", format_delta(base.rss_peak_mb, curr.rss_peak_mb, "MB"));
            }
            (Some(_), None) => println!("  {ts_name} -> {rust_name}: missing in the Rust report"),
            (None, _) => println!("  {ts_name}: missing in the baseline"),
        }
    }
    if baseline.stages.contains_key("buildConfig") {
        println!("  buildConfig: no Rust stage");
    }
    println!("{}", "=".repeat(heading.len()));
}

fn print_count(label: &str, baseline: Option<u64>, current: Option<u64>) {
    match (baseline, current) {
        (Some(baseline), Some(current)) => println!("  {label:<8}: {}", format_delta(baseline as f64, current as f64, "")),
        (Some(baseline), None) => println!("  {label:<8}: baseline {baseline}, current missing"),
        _ => {}
    }
}

fn format_delta(baseline: f64, current: f64, unit: &str) -> String {
    let delta = current - baseline;
    let unit_suffix = if unit.is_empty() { String::new() } else { format!(" {unit}") };
    format!(
        "{baseline:.1}{unit_suffix} -> {current:.1}{unit_suffix} ({delta:+.1}{unit_suffix}, {:+.1}%)",
        percent_change(baseline, current)
    )
}

fn percent_change(baseline: f64, current: f64) -> f64 {
    if baseline == 0.0 {
        return if current == 0.0 { 0.0 } else { 100.0 };
    }
    (current - baseline) / baseline * 100.0
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("cannot parse {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace;

    #[test]
    fn compares_registered_repo_baseline_with_rust_report() {
        let repo = find("photos").unwrap();
        assert!(find("opencv").is_none());
        let scene_board = find("scene_board").unwrap();
        let scene_board_baseline = load_ts_baseline(&workspace::root().join(scene_board.baseline)).unwrap();
        assert_eq!(scene_board_baseline.files, Some(10152));
        assert!(scene_board_baseline.total_ms > 80_000.0);
        let baseline = load_ts_baseline(&workspace::root().join(repo.baseline)).unwrap();
        assert!(baseline.total_ms > 8_000.0);
        assert_eq!(baseline.files, Some(1779));
        assert!(baseline.stages.contains_key("buildScene"));
        assert!(baseline.stages.contains_key("inferTypes"));
        assert!(baseline.stages.contains_key("buildConfig"));

        let current = load_rust_profile_from_str(
            r#"{"projectFiles":1500,"classes":10000,"methods":40000,"statistics":{"totalMs":1000.0,"peakRssMb":900.0,"stages":[
                {"name":"builder","parent":null,"durationMs":700.0,"rssBeforeMb":10.0,"rssAfterMb":800.0,"rssPeakMb":850.0},
                {"name":"builderSdk","parent":"builder","durationMs":500.0,"rssBeforeMb":10.0,"rssAfterMb":700.0,"rssPeakMb":700.0},
                {"name":"inferTypes","parent":null,"durationMs":300.0,"rssBeforeMb":800.0,"rssAfterMb":880.0,"rssPeakMb":900.0}
            ]}}"#,
        );
        assert!((current.total_ms - 1000.0).abs() < 0.01);
        assert!(current.stages.contains_key("builder"));
        assert!(!current.stages.contains_key("builderSdk"));
        let build = baseline.stages.get("buildScene").unwrap();
        let rust_build = current.stages.get("builder").unwrap();
        assert!(build.duration_ms > rust_build.duration_ms);
        assert!((percent_change(100.0, 80.0) - -20.0).abs() < 0.01);
        let (ssh, https) = clone_urls("https://gitcode.com/ProgramAnalysis/scene_board_ext.git");
        assert_eq!(ssh, "git@gitcode.com:ProgramAnalysis/scene_board_ext.git");
        assert_eq!(https, "https://gitcode.com/ProgramAnalysis/scene_board_ext.git");
        let (ssh, https) = clone_urls("git@gitcode.com:openharmony/applications_photos.git");
        assert_eq!(ssh, "git@gitcode.com:openharmony/applications_photos.git");
        assert_eq!(https, "https://gitcode.com/openharmony/applications_photos.git");
    }

    fn load_rust_profile_from_str(text: &str) -> RustProfile {
        let path = std::env::temp_dir().join(format!("arkanalyzer-profile-test-{}.json", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let profile = load_rust_profile(&path).unwrap();
        let _ = std::fs::remove_file(path);
        profile
    }
}
