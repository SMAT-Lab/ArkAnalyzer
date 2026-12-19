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

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/pta/Assign")
}

fn run_pta(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli")).arg("pta").args(args).output().expect("run the pta subcommand")
}

fn assert_failure(args: &[&str], needle: &str) {
    let output = run_pta(args);
    assert_eq!(output.status.code(), Some(2), "pta must exit with the CLI option error code");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(needle), "expected {needle:?} in stderr:\n{stderr}");
    assert!(output.stdout.is_empty(), "no report may be printed on error");
}

#[test]
fn pta_reports_whole_project_json() {
    let project = fixture();
    let output = run_pta(&[project.to_str().expect("path"), "-f", "json"]);
    assert!(output.status.success(), "pta failed: {}", String::from_utf8_lossy(&output.stderr));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("pta json");
    assert_eq!(value["mode"], "whole-project");
    assert!(value["nodes"].as_u64().expect("nodes") > 0);
    assert!(value["edges"].as_u64().expect("edges") > 0);
    assert!(value["stats"]["processedCopy"].as_u64().is_some());
    let locals = value["locals"].as_array().expect("locals");
    assert!(locals.iter().any(|row| row["func"] == "main"));
}

#[test]
fn pta_supports_method_mode_and_text_format() {
    let project = fixture();
    let output = run_pta(&[project.to_str().expect("path"), "-m", "main", "-f", "text"]);
    assert!(output.status.success(), "pta failed: {}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("mode: method:"), "{text}");
    assert!(text.contains("\nmain:\n"), "{text}");
    assert!(text.contains("a1 -> 2"), "{text}");
}

#[test]
fn pta_stats_prints_the_stage_report() {
    let project = fixture();
    let output = run_pta(&[project.to_str().expect("path"), "--stats"]);
    assert!(output.status.success(), "pta failed: {}", String::from_utf8_lossy(&output.stderr));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("pta json");
    assert_eq!(value["mode"], "whole-project");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("ArkAnalyzer Stage Statistics Report"), "missing stats report:\n{stderr}");
    assert!(stderr.contains("builderSdk"), "missing builderSdk stage:\n{stderr}");
}

#[test]
fn pta_rejects_invalid_options() {
    let project = fixture();
    let path = project.to_str().expect("path");
    assert_failure(&[path, "-f", "xml"], "Invalid --format: xml (expected json | text)");
    assert_failure(&[path, "--context", "nope"], "unsupported context type: nope");
    assert_failure(&[path, "--k", "nope"], "invalid value 'nope' for '--k <k>'");
    assert_failure(&[path, "-m", "NoSuchMethod"], "method not found: NoSuchMethod");
    assert_failure(&["/nonexistent/pta/project"], "project not found: /nonexistent/pta/project");
}
