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

//! Flags for `cargo xtask profile`: a registered repository and measure options.

use super::repo::{self, Repo};

const DEFAULT_PROJECT: &str = "tests/resources/scene";
const DEFAULT_HOT_TOP: usize = 20;
const DEFAULT_SAMPLE_INTERVAL_MS: u32 = 20;
const DEFAULT_SAMPLE_SECONDS: u32 = 10;
pub(super) const MEASUREMENT_PROFILE: &str = "perf";

pub(super) struct Invocation {
    pub(super) repo: Option<&'static Repo>,
    pub(super) scene_args: Vec<String>,
}

pub(super) struct MeasureArgs {
    pub(super) project: String,
    pub(super) retain_source: bool,
    pub(super) page_allocator: bool,
    pub(super) streaming: bool,
    pub(super) dispose_modules: bool,
    pub(super) memory_budget_bytes: Option<u64>,
    pub(super) evict_at: f32,
    pub(super) hot_top: usize,
    pub(super) sample_interval_ms: u32,
    pub(super) sample_seconds: u32,
    pub(super) alloc_count: bool,
    pub(super) out: Option<String>,
    pub(super) json: Option<String>,
    pub(super) build: &'static str,
    pub(super) parse_threads: Option<usize>,
}

pub(super) fn parse_invocation(flags: &[String]) -> Result<Invocation, String> {
    let mut repo = None;
    let mut scene_args = Vec::new();
    let mut index = 0;
    let mut positionals = 0usize;
    while index < flags.len() {
        let flag = flags[index].as_str();
        if flag.starts_with("--") {
            scene_args.push(flag.to_string());
            index += 1;
            continue;
        }
        if positionals == 0 {
            if let Some(found) = repo::find(flag) {
                repo = Some(found);
                positionals += 1;
                index += 1;
                continue;
            }
        }
        scene_args.push(flag.to_string());
        positionals += 1;
        index += 1;
    }
    Ok(Invocation { repo, scene_args })
}

pub(super) fn parse_measure_args(flags: &[String]) -> Result<MeasureArgs, String> {
    let mut project = None;
    let mut retain_source = false;
    let mut page_allocator = false;
    let mut streaming = false;
    let mut dispose_modules = false;
    let mut memory_budget_bytes = None;
    let mut evict_at = 0.8f32;
    let mut hot_top = 0usize;
    let mut sample_interval_ms = DEFAULT_SAMPLE_INTERVAL_MS;
    let mut sample_seconds = DEFAULT_SAMPLE_SECONDS;
    let mut alloc_count = false;
    let mut out = None;
    let mut json = None;
    let mut parse_threads = None;
    let mut positionals = Vec::new();
    let mut index = 0;
    while index < flags.len() {
        let flag = flags[index].as_str();
        match flag {
            "--retain-source" => retain_source = true,
            "--page-allocator" => page_allocator = true,
            "--streaming" => streaming = true,
            "--dispose-modules" => dispose_modules = true,
            "--memory-budget-bytes" => {
                let value = take_value(flags, &mut index, flag)?;
                memory_budget_bytes = Some(value.parse::<u64>().map_err(|_| format!("invalid --memory-budget-bytes value: {value}"))?);
            }
            "--evict-at" => {
                let value = take_value(flags, &mut index, flag)?;
                evict_at = value.parse::<f32>().map_err(|_| format!("invalid --evict-at value: {value}"))?;
                if !evict_at.is_finite() || evict_at <= 0.0 {
                    return Err(format!("--evict-at must be a positive finite ratio: {value}"));
                }
            }
            "--project" => project = Some(take_value(flags, &mut index, flag)?),
            "--hot" => hot_top = DEFAULT_HOT_TOP,
            "--hot-top" => {
                let value = take_value(flags, &mut index, flag)?;
                hot_top = value.parse::<usize>().map_err(|_| format!("invalid --hot-top value: {value}"))?;
            }
            "--sample-interval-ms" => {
                let value = take_value(flags, &mut index, flag)?;
                sample_interval_ms = value.parse::<u32>().map_err(|_| format!("invalid --sample-interval-ms value: {value}"))?;
            }
            "--sample-seconds" => {
                let value = take_value(flags, &mut index, flag)?;
                sample_seconds = value.parse::<u32>().map_err(|_| format!("invalid --sample-seconds value: {value}"))?;
            }
            "--alloc-count" => alloc_count = true,
            "--threads" => {
                let value = take_value(flags, &mut index, flag)?;
                parse_threads = Some(value.parse::<usize>().map_err(|_| format!("invalid --threads value: {value}"))?);
            }
            "--out" => out = Some(take_value(flags, &mut index, flag)?),
            "--json" => json = Some(take_value(flags, &mut index, flag)?),
            other if other.starts_with("--") => return Err(format!("unknown flag: {other}")),
            other => positionals.push(other.to_string()),
        }
        index += 1;
    }
    if project.is_some() && !positionals.is_empty() {
        return Err("pass the project either as --project or as a positional argument".to_string());
    }
    if positionals.len() > 1 {
        return Err("usage: cargo xtask profile [project]".to_string());
    }
    // `sample` suspends every thread at the interval, so it stays opt-in in both builds.
    Ok(MeasureArgs {
        project: project.or_else(|| positionals.first().cloned()).unwrap_or_else(|| DEFAULT_PROJECT.to_string()),
        retain_source,
        page_allocator,
        streaming,
        dispose_modules,
        memory_budget_bytes,
        evict_at,
        hot_top,
        sample_interval_ms,
        sample_seconds,
        alloc_count,
        out,
        json,
        build: "release",
        parse_threads,
    })
}

fn take_value(flags: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    flags.get(*index).cloned().ok_or_else(|| format!("missing value for {flag}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_token_selects_the_baseline_project() {
        let invocation = parse_invocation(&["photos".to_string(), "1".to_string(), "--retain-source".to_string()]).unwrap();
        assert_eq!(invocation.repo.map(|repo| repo.name), Some("photos"));
        assert_eq!(invocation.scene_args, vec!["1".to_string(), "--retain-source".to_string()]);

        let invocation = parse_invocation(&["tests/resources/scene".to_string(), "1".to_string()]).unwrap();
        assert!(invocation.repo.is_none());
        assert_eq!(invocation.scene_args, vec!["tests/resources/scene".to_string(), "1".to_string()]);
    }

    #[test]
    fn parses_defaults_and_positionals() {
        let args = parse_measure_args(&[]).unwrap();
        assert_eq!(args.project, "tests/resources/scene");
        assert_eq!(args.hot_top, 0);
        assert_eq!(args.build, "release");
        assert_eq!(args.sample_interval_ms, 20);
        assert_eq!(args.sample_seconds, 10);
        assert!(!args.alloc_count);
        assert!(!args.page_allocator);
        assert!(!args.streaming);
        assert!(!args.dispose_modules);
        assert_eq!(args.memory_budget_bytes, None);
        assert_eq!(args.evict_at, 0.8);
        assert_eq!(parse_measure_args(&["--hot-top".to_string(), "5".to_string()]).unwrap().hot_top, 5);
        assert_eq!(parse_measure_args(&["--hot".to_string()]).unwrap().hot_top, 20);

        let args = parse_measure_args(&["tests/resources/viewtree".to_string()]).unwrap();
        assert_eq!(args.project, "tests/resources/viewtree");
        assert_eq!(args.hot_top, 0, "sampling is opt-in in release too");
        assert_eq!(args.build, "release");

        let args = parse_measure_args(&[
            "--hot".to_string(),
            "--sample-interval-ms".to_string(),
            "50".to_string(),
            "--sample-seconds".to_string(),
            "5".to_string(),
            "--alloc-count".to_string(),
        ])
        .unwrap();
        assert_eq!(args.hot_top, 20);
        assert_eq!(args.sample_interval_ms, 50);
        assert_eq!(args.sample_seconds, 5);
        assert!(args.alloc_count);
    }

    #[test]
    fn rejects_unknown_flags_and_mixed_project_forms() {
        assert!(parse_measure_args(&["--nope".to_string()]).is_err());
        assert!(parse_measure_args(&["--release".to_string()]).is_err());
        assert!(parse_measure_args(&["--infer".to_string(), "2".to_string()]).is_err());
        assert!(parse_measure_args(&["tests/resources/viewtree".to_string(), "2".to_string()]).is_err());
        assert!(parse_measure_args(&["--project".to_string(), "a".to_string(), "b".to_string()]).is_err());
    }

    #[test]
    fn parses_threads_flag() {
        assert_eq!(parse_measure_args(&[]).unwrap().parse_threads, None);
        assert_eq!(parse_measure_args(&["--threads".to_string(), "6".to_string()]).unwrap().parse_threads, Some(6));
        assert_eq!(parse_measure_args(&["--threads".to_string(), "0".to_string()]).unwrap().parse_threads, Some(0));
        assert!(parse_measure_args(&["--threads".to_string(), "many".to_string()]).is_err());
        assert!(parse_measure_args(&["--threads".to_string()]).is_err());
    }

    #[test]
    fn parses_streaming_budget_and_evict_flags() {
        let args = parse_measure_args(&[
            "photos".to_string(),
            "--page-allocator".to_string(),
            "--streaming".to_string(),
            "--dispose-modules".to_string(),
            "--memory-budget-bytes".to_string(),
            "1048576".to_string(),
            "--evict-at".to_string(),
            "0.5".to_string(),
        ])
        .unwrap();
        assert_eq!(args.project, "photos");
        assert!(args.page_allocator);
        assert!(args.streaming);
        assert!(args.dispose_modules);
        assert_eq!(args.memory_budget_bytes, Some(1_048_576));
        assert_eq!(args.evict_at, 0.5);
        assert_eq!(args.build, "release");
        assert!(parse_measure_args(&["--memory-budget-bytes".to_string(), "lots".to_string()]).is_err());
        assert!(parse_measure_args(&["--evict-at".to_string(), "0".to_string()]).is_err());
        assert!(parse_measure_args(&["--evict-at".to_string(), "nan".to_string()]).is_err());
    }
}
