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

//! `cargo xtask parity`: compare TypeScript and Rust IR for `tests/resources`.

use crate::workspace;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

struct Options {
    filter: Option<String>,
    fail_on_diff: bool,
    baseline_path: Option<String>,
    max_diff: Option<usize>,
    json_path: Option<String>,
}

struct ResourceDiff {
    name: String,
    passed: bool,
    added: usize,
    deleted: usize,
}

pub(crate) fn run(flags: &[String]) -> ExitCode {
    let options = Options::parse(flags);
    crate::oracle::preflight();
    let records = match compare_resources(&options) {
        Ok(records) => records,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    print_summary(&records);
    if let Err(error) = write_report(&options, &records) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = compare_baseline(&options, &records) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    let diff_count = records.iter().filter(|record| !record.passed).count();
    let over_budget = options.max_diff.is_some_and(|budget| diff_count > budget);
    if over_budget {
        eprintln!("diff budget exceeded: {diff_count} > {}", options.max_diff.unwrap_or(0));
    }
    if options.fail_on_diff && diff_count > 0 || over_budget {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

impl Options {
    fn parse(flags: &[String]) -> Self {
        let option_value_indexes: Vec<usize> = ["--json", "--max-diff", "--baseline"]
            .iter()
            .filter_map(|option| flags.iter().position(|flag| flag == option))
            .map(|index| index + 1)
            .collect();
        let filter = flags
            .iter()
            .enumerate()
            .find_map(|(index, flag)| (!flag.starts_with("--") && !option_value_indexes.contains(&index)).then(|| flag.clone()));
        Self {
            filter,
            fail_on_diff: flags.iter().any(|flag| flag == "--fail-on-diff"),
            baseline_path: value_after(flags, "--baseline"),
            max_diff: value_after(flags, "--max-diff").and_then(|value| value.parse().ok()),
            json_path: value_after(flags, "--json"),
        }
    }
}

fn value_after(flags: &[String], name: &str) -> Option<String> {
    flags.iter().position(|flag| flag == name).and_then(|index| flags.get(index + 1).cloned())
}

fn compare_resources(options: &Options) -> Result<Vec<ResourceDiff>, String> {
    let root = workspace::root();
    let resources = root.join("tests").join("resources");
    let mut directories = read_resource_dirs(&resources)?;
    directories.sort();
    let corpus = crate::oracle::corpus();
    let mut outside: Vec<String> = Vec::new();
    let mut records = Vec::new();
    for directory in directories {
        let name = directory.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(corpus) = &corpus {
            if !corpus.iter().any(|entry| entry == &name) {
                outside.push(name);
                continue;
            }
        }
        if options.filter.as_ref().is_some_and(|filter| !name.contains(filter.as_str())) {
            continue;
        }
        records.push(compare_one(&root, &directory, name)?);
    }
    if !outside.is_empty() && options.filter.is_none() {
        println!("note: {} fixtures are not in the pinned corpus and were skipped: {}", outside.len(), outside.join(", "));
    }
    Ok(records)
}

fn read_resource_dirs(resources: &std::path::Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(resources).map_err(|error| format!("cannot read {}: {error}", resources.display()))?;
    Ok(entries.filter_map(|entry| entry.ok()).map(|entry| entry.path()).filter(|path| path.is_dir()).collect())
}

fn compare_one(root: &std::path::Path, directory: &std::path::Path, name: String) -> Result<ResourceDiff, String> {
    let script = root.join("rust").join("scripts").join("compare-ts-ir.sh");
    let node = std::env::var("NODE_BIN").unwrap_or_else(|_| "node".to_string());
    let output = Command::new("bash")
        .arg(&script)
        .arg(directory)
        .arg("1")
        .env("NODE_BIN", &node)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run {}: {error}", script.display()))?;
    if output.status.success() {
        println!("pass  {name}");
        return Ok(ResourceDiff {
            name,
            passed: true,
            added: 0,
            deleted: 0,
        });
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let added = text.lines().filter(|line| line.starts_with('+') && !line.starts_with("+++")).count();
    let deleted = text.lines().filter(|line| line.starts_with('-') && !line.starts_with("---")).count();
    println!("diff  {name} (-{deleted} +{added})");
    Ok(ResourceDiff { name, passed: false, added, deleted })
}

fn print_summary(records: &[ResourceDiff]) {
    let passed = records.iter().filter(|record| record.passed).count();
    let failed: Vec<&str> = records.iter().filter(|record| !record.passed).map(|record| record.name.as_str()).collect();
    let added: usize = records.iter().map(|record| record.added).sum();
    let deleted: usize = records.iter().map(|record| record.deleted).sum();
    println!();
    println!("IR parity: {passed}/{} exact, {} with diff, +{added}/-{deleted} changed lines", records.len(), failed.len());
    if !failed.is_empty() {
        println!("diff: {}", failed.join(", "));
    }
}

fn write_report(options: &Options, records: &[ResourceDiff]) -> Result<(), String> {
    let Some(path) = &options.json_path else {
        return Ok(());
    };
    let passed = records.iter().filter(|record| record.passed).count();
    let diff = records.len() - passed;
    let entries: Vec<String> = records
        .iter()
        .map(|record| {
            format!(
                "{{\"name\":\"{}\",\"passed\":{},\"added\":{},\"deleted\":{}}}",
                record.name, record.passed, record.added, record.deleted
            )
        })
        .collect();
    let report = format!("{{\"total\":{},\"passed\":{passed},\"diff\":{diff},\"entries\":[{}]}}", records.len(), entries.join(","));
    std::fs::write(path, report).map_err(|error| format!("cannot write {path}: {error}"))?;
    println!("json: {path}");
    Ok(())
}

fn compare_baseline(options: &Options, records: &[ResourceDiff]) -> Result<(), String> {
    let Some(path) = &options.baseline_path else {
        return Ok(());
    };
    let regressions = regressions_against(records, path).map_err(|error| format!("cannot compare with {path}: {error}"))?;
    for (name, previous, current) in &regressions {
        eprintln!("regression {name}: {previous} -> {current} changed lines");
    }
    if !regressions.is_empty() {
        return Err(format!("parity regressed in {} resource(s)", regressions.len()));
    }
    println!("baseline: no regression");
    Ok(())
}

fn regressions_against(records: &[ResourceDiff], path: &str) -> Result<Vec<(String, usize, usize)>, String> {
    let raw = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let entries = value.get("entries").and_then(|entries| entries.as_array()).ok_or_else(|| "baseline has no entries".to_string())?;
    let mut baseline: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for entry in entries {
        let Some(name) = entry.get("name").and_then(|name| name.as_str()) else {
            continue;
        };
        let added = entry.get("added").and_then(|value| value.as_u64()).unwrap_or(0) as usize;
        let deleted = entry.get("deleted").and_then(|value| value.as_u64()).unwrap_or(0) as usize;
        baseline.insert(name, added + deleted);
    }
    let mut regressions = Vec::new();
    for record in records {
        if record.passed {
            continue;
        }
        let current = record.added + record.deleted;
        match baseline.get(record.name.as_str()) {
            Some(previous) if current > *previous => regressions.push((record.name.clone(), *previous, current)),
            None => regressions.push((record.name.clone(), 0, current)),
            _ => {}
        }
    }
    Ok(regressions)
}
