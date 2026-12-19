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

//! Terminal report and `summary.json` for one Scene measurement.

use super::cli::MeasureArgs;
use super::hot::{self, HotFunction};
use super::json::{f64_field, u64_field};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub(super) struct PrintedRun<'a> {
    pub(super) args: &'a MeasureArgs,
    pub(super) pid: u32,
    pub(super) wall: Duration,
    pub(super) build: Duration,
    pub(super) exit_code: i32,
    pub(super) scene: Option<&'a Value>,
    pub(super) stages_text: &'a str,
    pub(super) hot: &'a [HotFunction],
    pub(super) out: &'a Path,
}

#[derive(Deserialize)]
struct StageRow {
    name: String,
    parent: Option<String>,
    #[serde(rename = "rssBeforeMb")]
    rss_before_mb: f64,
    #[serde(rename = "rssAfterMb")]
    rss_after_mb: f64,
    #[serde(default, rename = "rssPeakMb")]
    rss_peak_mb: f64,
}

pub(super) fn print_analysis(report: &PrintedRun<'_>) {
    let stats = report.scene.and_then(|value| value.get("statistics"));
    let scene_ms = stats.and_then(|value| f64_field(value, "totalMs")).unwrap_or(0.0);
    let peak_rss = stats.and_then(|value| f64_field(value, "peakRssMb")).unwrap_or(0.0);
    let alloc_calls = report.scene.and_then(|value| u64_field(value, "allocCalls")).unwrap_or(0);
    let alloc_bytes = report.scene.and_then(|value| u64_field(value, "allocBytes")).unwrap_or(0);
    println!();
    println!("======== scene profile ========");
    println!("  build        : {}", report.args.build);
    println!("  project      : {}", report.args.project);
    if let Some(allocator) = report.scene.and_then(|value| value.get("allocator")).and_then(Value::as_str) {
        println!("  allocator    : {allocator}");
    }
    if let Some(mapped) = report.scene.and_then(|value| u64_field(value, "allocatorMappedBytes")) {
        println!("  alloc mapped : {:.1} MB", mapped as f64 / 1_048_576.0);
    }
    println!("  exit         : {}", report.exit_code);
    println!("  build        : {:.1} s", report.build.as_secs_f64());
    println!("  run          : {:.1} s", report.wall.as_secs_f64());
    println!("  scene        : {scene_ms:.1} ms");
    println!("  peak rss     : {peak_rss:.1} MB");
    if report.args.alloc_count {
        println!("  allocations  : {} calls, {:.1} MiB requested", grouped(alloc_calls), alloc_bytes as f64 / 1_048_576.0);
    } else {
        println!("  allocations  : off (pass --alloc-count)");
    }
    if let Some(scene) = report.scene {
        println!(
            "  model        : {} files ({} project), {} classes, {} methods, {} fields",
            u64_field(scene, "files").unwrap_or(0),
            u64_field(scene, "projectFiles").unwrap_or(0),
            u64_field(scene, "classes").unwrap_or(0),
            u64_field(scene, "methods").unwrap_or(0),
            u64_field(scene, "fields").unwrap_or(0)
        );
    }
    println!("  out          : {}", report.out.display());
    println!("============================");
    print_streaming(report.scene);
    if report.stages_text.trim().is_empty() {
        println!("stages: no report");
    } else {
        println!();
        print!("{}", report.stages_text);
        if !report.stages_text.ends_with('\n') {
            println!();
        }
    }
    print_memory(stats);
    print_hot(report);
}

pub(super) fn write_summary(report: &PrintedRun<'_>) -> Result<(), String> {
    let stats = report.scene.and_then(|value| value.get("statistics"));
    let hot_json: Vec<Value> = report
        .hot
        .iter()
        .map(|entry| {
            serde_json::json!({
                "symbol": entry.symbol,
                "image": entry.image,
                "label": entry.label,
                "samples": entry.samples,
                "idle": entry.idle,
                "runtime": entry.runtime,
            })
        })
        .collect();
    let summary = serde_json::json!({
        "build": report.args.build,
        "project": report.args.project,
        "allocator": report.scene.and_then(|value| value.get("allocator")).cloned().unwrap_or(Value::Null),
        "allocatorMappedBytes": report.scene.and_then(|value| u64_field(value, "allocatorMappedBytes")),
        "retainSource": report.args.retain_source,
        "exitCode": report.exit_code,
        "pid": report.pid,
        "buildMs": report.build.as_secs_f64() * 1000.0,
        "wallMs": report.wall.as_secs_f64() * 1000.0,
        "hotTop": report.args.hot_top,
        "sampleIntervalMs": report.args.sample_interval_ms,
        "sampleSeconds": report.args.sample_seconds,
        "allocCountEnabled": report.args.alloc_count,
        "streamingEnabled": report.args.streaming,
        "streaming": report.scene.and_then(|value| value.get("streaming")).cloned().unwrap_or(Value::Null),
        "sceneMs": stats.and_then(|value| f64_field(value, "totalMs")),
        "peakRssMb": stats.and_then(|value| f64_field(value, "peakRssMb")),
        "allocCalls": report.scene.and_then(|value| u64_field(value, "allocCalls")),
        "allocBytes": report.scene.and_then(|value| u64_field(value, "allocBytes")),
        "files": report.scene.and_then(|value| u64_field(value, "files")),
        "projectFiles": report.scene.and_then(|value| u64_field(value, "projectFiles")),
        "classes": report.scene.and_then(|value| u64_field(value, "classes")),
        "methods": report.scene.and_then(|value| u64_field(value, "methods")),
        "fields": report.scene.and_then(|value| u64_field(value, "fields")),
        "stages": stats.and_then(|value| value.get("stages")).cloned().unwrap_or(Value::Null),
        "hot": hot_json,
        "sampler": if cfg!(target_os = "macos") { "sample" } else { "none" },
    });
    let body = serde_json::to_string_pretty(&summary).map_err(|error| error.to_string())?;
    std::fs::write(report.out.join("summary.json"), body).map_err(|error| format!("cannot write summary.json: {error}"))
}

pub(super) fn copy_summary(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|error| format!("cannot write {}: {error}", to.display()))
}

fn print_memory(stats: Option<&Value>) {
    let Some(stats) = stats else {
        return;
    };
    let Ok(stages) = serde_json::from_value::<Vec<StageRow>>(stats.get("stages").cloned().unwrap_or(Value::Null)) else {
        return;
    };
    if stages.is_empty() {
        return;
    }
    println!("memory (rss change, after - before):");
    for stage in largest_rss_change(&stages).into_iter().take(8) {
        let delta = stage.rss_after_mb - stage.rss_before_mb;
        println!("  {delta:+8.1} MB  {}", stage_label(stage));
    }
    let spikes: Vec<&StageRow> = stages.iter().filter(|stage| stage.rss_peak_mb > stage.rss_after_mb + 5.0).collect();
    if !spikes.is_empty() {
        println!("memory (stage peak above its end rss):");
        for stage in spikes {
            println!("  {:+8.1} MB  {}", stage.rss_peak_mb - stage.rss_after_mb, stage_label(stage));
        }
    }
    println!();
}

fn print_streaming(scene: Option<&Value>) {
    let Some(streaming) = scene.and_then(|value| value.get("streaming")).filter(|value| !value.is_null()) else {
        return;
    };
    let budget = streaming.get("memoryBudgetBytes").and_then(Value::as_u64);
    let evict_at = f64_field(streaming, "evictAt").unwrap_or(0.8);
    let outcome = streaming.get("budgetOutcome").and_then(Value::as_str).unwrap_or("unknown");
    let baseline = u64_field(streaming, "baselineRssBytes").unwrap_or(0);
    let peak = u64_field(streaming, "peakRssBytes").unwrap_or(0);
    let increment = u64_field(streaming, "incrementRssBytes").unwrap_or(0);
    let final_rss = u64_field(streaming, "finalRssBytes").unwrap_or(0);
    let live = streaming.get("live");
    println!();
    println!("======== streaming build ========");
    println!("  project      : {}", scene.and_then(|value| value.get("project")).and_then(Value::as_str).unwrap_or("?"));
    match budget {
        Some(bytes) => println!("  budget       : {:.1} MB ({} bytes), evict_at {:.2}", bytes as f64 / 1_048_576.0, bytes, evict_at),
        None => println!("  budget       : none, evict_at {evict_at:.2}"),
    }
    println!("  outcome      : {outcome}");
    println!(
        "  dispose      : {}",
        if streaming.get("disposeModules").and_then(Value::as_bool).unwrap_or(false) {
            "after each module"
        } else {
            "off (IR eviction only)"
        }
    );
    println!(
        "  modules      : {} (skipped {})",
        u64_field(streaming, "modules").unwrap_or(0),
        u64_field(streaming, "skippedModules").unwrap_or(0)
    );
    println!(
        "  files        : {} built, {} disposed; ir released {}",
        u64_field(streaming, "filesBuilt").unwrap_or(0),
        u64_field(streaming, "filesDisposed").unwrap_or(0),
        u64_field(streaming, "irReleased").unwrap_or(0)
    );
    println!("  elapsed      : {:.1} ms", f64_field(streaming, "elapsedMs").unwrap_or(0.0));
    println!(
        "  rss          : baseline {:.1} MB, peak {:.1} MB (+{:.1} MB), final {:.1} MB",
        baseline as f64 / 1_048_576.0,
        peak as f64 / 1_048_576.0,
        increment as f64 / 1_048_576.0,
        final_rss as f64 / 1_048_576.0
    );
    println!("  evicted      : {} modules", u64_field(streaming, "evictedModules").unwrap_or(0));
    if let Some(live) = live {
        println!(
            "  live         : {} values, {} stmts, {} cfgs, {} models, {} strings",
            u64_field(live, "values").unwrap_or(0),
            u64_field(live, "stmts").unwrap_or(0),
            u64_field(live, "cfgs").unwrap_or(0),
            u64_field(live, "models").unwrap_or(0),
            u64_field(live, "strings").unwrap_or(0)
        );
    }
    if let Some(rows) = streaming.get("perModule").and_then(Value::as_array) {
        if !rows.is_empty() {
            println!("  per module:");
            println!(
                "    {:<28} {:>5} {:>10} {:>9} {:>8} {:>9} {:>9} {:>7}  outcome",
                "module", "files", "elapsed ms", "peak MB", "models", "values", "stmts", "cfgs"
            );
            for row in rows {
                println!(
                    "    {:<28} {:>5} {:>10.1} {:>9.1} {:>8} {:>9} {:>9} {:>7}  {}",
                    row.get("moduleName").and_then(Value::as_str).unwrap_or("?"),
                    u64_field(row, "filesBuilt").unwrap_or(0),
                    f64_field(row, "elapsedMs").unwrap_or(0.0),
                    u64_field(row, "peakRssBytes").unwrap_or(0) as f64 / 1_048_576.0,
                    u64_field(row, "models").unwrap_or(0),
                    u64_field(row, "values").unwrap_or(0),
                    u64_field(row, "stmts").unwrap_or(0),
                    u64_field(row, "cfgs").unwrap_or(0),
                    row.get("budgetOutcome").and_then(Value::as_str).unwrap_or("?")
                );
            }
        }
    }
    println!("================================");
}

fn print_hot(report: &PrintedRun<'_>) {
    let hot_top = report.args.hot_top;
    if hot_top == 0 {
        println!("hot functions: off (pass --hot or --hot-top N to enable sample(1))");
        return;
    }
    let scene: Vec<&HotFunction> = report.hot.iter().filter(|entry| !entry.idle && !entry.runtime).collect();
    let idle_samples: u64 = report.hot.iter().filter(|entry| entry.idle).map(|entry| entry.samples).sum();
    let alloc_samples: u64 = report.hot.iter().filter(|entry| entry.runtime).map(|entry| entry.samples).sum();
    let scene_samples: u64 = scene.iter().map(|entry| entry.samples).sum();
    let counted = scene_samples + alloc_samples + idle_samples;
    println!("hot functions:");
    if scene.is_empty() && alloc_samples == 0 {
        if idle_samples > 0 {
            println!("  no scene samples ({idle_samples} samples were thread waits)");
            return;
        }
        let fallback = if report.wall < Duration::from_secs(2) {
            "run finished before the sampler attached"
        } else {
            "no samples"
        };
        println!("  {}", hot::explain_empty(report.out, report.hot).unwrap_or_else(|| fallback.to_string()));
        return;
    }
    let scene_share = (100 * scene_samples).checked_div(counted).unwrap_or(0);
    println!(
        "  pid {}, {scene_share}% of samples in scene code, {alloc_samples} in allocator leaves, {idle_samples} waiting",
        report.pid
    );
    println!("  top {hot_top} scene frames (sample omits stacks seen fewer than 5 times)");
    if scene.is_empty() {
        println!("  no scene frame reached the sample threshold");
        return;
    }
    for entry in scene.into_iter().take(hot_top) {
        let percent = (100.0 * entry.samples as f64) / counted as f64;
        println!("  {:>8}  {percent:5.1}%  {}", entry.samples, entry.label);
    }
}

fn stage_label(stage: &StageRow) -> String {
    match &stage.parent {
        Some(parent) => format!("{parent} / {}", stage.name),
        None => stage.name.clone(),
    }
}

fn largest_rss_change(stages: &[StageRow]) -> Vec<&StageRow> {
    let mut ranked: Vec<&StageRow> = stages.iter().collect();
    ranked.sort_by(|left, right| {
        let left_delta = left.rss_after_mb - left.rss_before_mb;
        let right_delta = right.rss_after_mb - right.rss_before_mb;
        right_delta.partial_cmp(&left_delta).unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked
}

fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_rss_growth_and_groups_counts() {
        let stages = vec![
            StageRow {
                name: "builderFiles".to_string(),
                parent: Some("builder".to_string()),
                rss_before_mb: 100.0,
                rss_after_mb: 180.0,
                rss_peak_mb: 200.0,
            },
            StageRow {
                name: "inferTypes".to_string(),
                parent: None,
                rss_before_mb: 180.0,
                rss_after_mb: 150.0,
                rss_peak_mb: 180.0,
            },
        ];
        let ranked = largest_rss_change(&stages);
        assert_eq!(ranked[0].name, "builderFiles");
        assert_eq!(stage_label(ranked[0]), "builder / builderFiles");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(grouped(0), "0");
    }
}
