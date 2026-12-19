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

//! `cargo xtask native-on`: run the TypeScript suite with the native addon forced on.

use crate::workspace;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

struct Options {
    json_path: Option<String>,
    baseline_path: Option<String>,
    filter: Option<String>,
}

pub(crate) fn run(flags: &[String]) -> ExitCode {
    let options = Options::parse(flags);
    let output = match run_vitest(&options) {
        Ok(output) => output,
        Err(error) => {
            eprintln!("cannot run vitest: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let Some((failed, passed)) = parse_counts(&text, "Tests") else {
        eprintln!("cannot parse the vitest summary");
        for line in text.lines().rev().take(20) {
            eprintln!("| {line}");
        }
        return ExitCode::FAILURE;
    };
    let files = parse_counts(&text, "Test Files").unwrap_or((0, 0));
    println!("native-on: {failed} failed / {passed} passed tests, {} failed / {} passed files", files.0, files.1);
    if let Err(error) = write_report(&options, failed, passed, files, &text) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = compare_baseline(&options, failed) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

impl Options {
    fn parse(flags: &[String]) -> Self {
        let value_after = |name: &str| flags.iter().position(|flag| flag == name).and_then(|index| flags.get(index + 1).cloned());
        Self {
            json_path: value_after("--json"),
            baseline_path: value_after("--baseline"),
            filter: value_after("--filter"),
        }
    }
}

fn run_vitest(options: &Options) -> std::io::Result<std::process::Output> {
    let node = std::env::var("NODE_BIN").unwrap_or_else(|_| "node".to_string());
    let addon = std::env::var("ARKANALYZER_NATIVE_PATH").unwrap_or_else(|_| "/tmp/ark-native-test.node".to_string());
    let mut command = Command::new(npx_path(&node));
    command.arg("vitest").arg("run").arg("--exclude").arg("tests/unit/cppCore");
    if let Some(pattern) = &options.filter {
        command.arg(pattern);
    }
    command
        .current_dir(workspace::root())
        .env("ARKANALYZER_NATIVE_MODE", "on")
        .env("ARKANALYZER_NATIVE_PATH", &addon)
        .env("NODE_BIN", &node)
        .env("PATH", path_with_node(&node))
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .output()
}

fn npx_path(node: &str) -> PathBuf {
    Path::new(node).parent().map(|dir| dir.join("npx")).filter(|path| path.exists()).unwrap_or_else(|| PathBuf::from("npx"))
}

fn path_with_node(node: &str) -> String {
    let node_dir = Path::new(node).parent().map(|dir| dir.to_string_lossy().to_string()).unwrap_or_default();
    match std::env::var("PATH") {
        Ok(existing) if !node_dir.is_empty() => format!("{node_dir}:{existing}"),
        Ok(existing) => existing,
        Err(_) => node_dir,
    }
}

fn write_report(options: &Options, failed: usize, passed: usize, files: (usize, usize), text: &str) -> Result<(), String> {
    let Some(path) = &options.json_path else {
        return Ok(());
    };
    let failures: Vec<String> = text.lines().filter_map(|line| line.trim().strip_prefix("FAIL ")).map(|line| line.trim().replace('"', "\\\"")).collect();
    let failures_json: Vec<String> = failures.iter().map(|name| format!("\"{name}\"")).collect();
    let report = format!(
        "{{\"testsFailed\":{failed},\"testsPassed\":{passed},\"filesFailed\":{},\"filesPassed\":{},\"failures\":[{}]}}",
        files.0,
        files.1,
        failures_json.join(",")
    );
    std::fs::write(path, &report).map_err(|error| format!("cannot write {path}: {error}"))?;
    println!("json: {path}");
    Ok(())
}

fn compare_baseline(options: &Options, failed: usize) -> Result<(), String> {
    let Some(path) = &options.baseline_path else {
        return Ok(());
    };
    let raw = std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let previous = parse_json_number(&raw, "testsFailed").unwrap_or(0);
    if failed > previous {
        return Err(format!("native-on regressed: {failed} > {previous} failing tests"));
    }
    println!("baseline: {failed} <= {previous} failing tests");
    Ok(())
}

fn parse_counts(text: &str, prefix: &str) -> Option<(usize, usize)> {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with(prefix) {
            continue;
        }
        let rest = trimmed[prefix.len()..].trim();
        let mut failed = 0usize;
        let mut passed = 0usize;
        for part in rest.split('|') {
            let part = part.trim();
            let number = part.split_whitespace().next().and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
            if part.contains("failed") {
                failed = number;
            } else if part.contains("passed") {
                passed = number;
            }
        }
        return Some((failed, passed));
    }
    None
}

fn parse_json_number(text: &str, key: &str) -> Option<usize> {
    let marker = format!("\"{key}\"");
    let start = text.find(&marker)? + marker.len();
    let rest = &text[start..];
    let colon = rest.find(':')? + 1;
    let digits: String = rest[colon..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}
