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

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../tests/resources/{name}"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arkanalyzer-cli-ir-sub-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn run_ir(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli")).arg("ir").args(args).output().expect("run the ir subcommand")
}

fn summary(output: &Output) -> serde_json::Value {
    assert!(output.status.success(), "ir must exit successfully: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim_end().lines().count(), 1, "ir must print one JSON summary line, got:\n{stdout}");
    serde_json::from_str(stdout.trim_end()).expect("ir summary must be valid json")
}

fn assert_mainline_summary_shape(value: &serde_json::Value) {
    let object = value.as_object().expect("summary object");
    let keys: Vec<&str> = object.keys().map(String::as_str).collect();
    assert_eq!(keys, ["input", "format", "outputDir", "fileCount"], "summary fields must match mainline ir output");
    assert!(value["fileCount"].as_u64().expect("fileCount") > 0);
}

#[test]
fn ir_text_defaults_match_the_mainline_summary_and_layout() {
    let project = fixture("callgraph/rta_interface");
    let project_arg = project.to_str().expect("project path");
    let out = temp_dir("text");
    let output_path = out.to_str().expect("output path");
    let output = run_ir(&[project_arg, "-o", output_path]);
    let value = summary(&output);
    assert_mainline_summary_shape(&value);
    assert_eq!(value["input"], project_arg);
    assert_eq!(value["format"], "text");
    assert_eq!(value["outputDir"], output_path);
    let content = std::fs::read_to_string(out.join("main.ts.ir")).expect("main.ts.ir");
    assert!(content.contains("label0:"), "text IR must contain basic blocks:\n{content}");
    assert!(content.contains("%dflt.makeSound"), "the default ir command must run type inference:\n{content}");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn ir_supports_json_and_dot_formats() {
    let project = fixture("callgraph/rta_interface");
    let project_arg = project.to_str().expect("project path");

    let json_out = temp_dir("json");
    let json_path = json_out.to_str().expect("output path");
    let json = run_ir(&[project_arg, "-f", "json", "-o", json_path]);
    let json_summary = summary(&json);
    assert_mainline_summary_shape(&json_summary);
    assert_eq!(json_summary["format"], "json");
    assert_eq!(json_summary["outputDir"], json_path);
    let json_content = std::fs::read_to_string(json_out.join("main.ts.json")).expect("main.ts.json");
    let parsed: serde_json::Value = serde_json::from_str(&json_content).expect("json dump must be valid json");
    assert!(parsed["classes"].is_array(), "json dump must carry class records");

    let dot_out = temp_dir("dot");
    let dot_path = dot_out.to_str().expect("output path");
    let dot = run_ir(&[project_arg, "--format", "dot", "--output", dot_path]);
    let dot_summary = summary(&dot);
    assert_mainline_summary_shape(&dot_summary);
    assert_eq!(dot_summary["format"], "dot");
    let dot_content = std::fs::read_to_string(dot_out.join("main.ts.dot")).expect("main.ts.dot");
    assert!(dot_content.starts_with("digraph \"main.ts\" {"), "dot dump:\n{dot_content}");
    assert!(dot_content.trim_end().ends_with('}'), "dot dump must close the graph");

    let upper_out = temp_dir("upper");
    let upper = run_ir(&[project_arg, "-f", "JSON", "-o", upper_out.to_str().expect("output path")]);
    let upper_summary = summary(&upper);
    assert_eq!(upper_summary["format"], "json", "mainline lowercases the ir format before dumping");
    assert!(upper_out.join("main.ts.json").is_file());

    let _ = std::fs::remove_dir_all(&json_out);
    let _ = std::fs::remove_dir_all(&dot_out);
    let _ = std::fs::remove_dir_all(&upper_out);
}

#[test]
fn ir_defaults_to_out_in_the_current_directory() {
    let project = fixture("callgraph/rta_interface");
    let cwd = temp_dir("cwd");
    std::fs::create_dir_all(&cwd).expect("create cwd");
    let output = Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli"))
        .arg("ir")
        .arg(&project)
        .current_dir(&cwd)
        .output()
        .expect("run the ir subcommand");
    let value = summary(&output);
    assert_mainline_summary_shape(&value);
    assert_eq!(value["format"], "text");
    assert_eq!(value["outputDir"], "out");
    assert!(cwd.join("out").join("main.ts.ir").is_file(), "the default output dir must be out/");
    let _ = std::fs::remove_dir_all(&cwd);
}

#[test]
fn ir_no_infer_types_skips_type_inference() {
    let project = fixture("callgraph/rta_interface");
    let project_arg = project.to_str().expect("project path");
    let inferred_out = temp_dir("infer");
    let inferred = run_ir(&[project_arg, "-o", inferred_out.to_str().expect("output path")]);
    summary(&inferred);
    let skipped_out = temp_dir("no-infer");
    let skipped = run_ir(&[project_arg, "--no-infer-types", "-o", skipped_out.to_str().expect("output path")]);
    let value = summary(&skipped);
    assert_eq!(value["format"], "text");
    let inferred_ir = std::fs::read_to_string(inferred_out.join("main.ts.ir")).expect("inferred ir");
    let skipped_ir = std::fs::read_to_string(skipped_out.join("main.ts.ir")).expect("non-inferred ir");
    assert!(inferred_ir.contains("%dflt.makeSound"), "inferred ir:\n{inferred_ir}");
    assert!(skipped_ir.contains("%unk.makeSound()"), "non-inferred ir:\n{skipped_ir}");
    assert_ne!(inferred_ir, skipped_ir, "skipping inference must change the dumped IR");
    let _ = std::fs::remove_dir_all(&inferred_out);
    let _ = std::fs::remove_dir_all(&skipped_out);
}

#[test]
fn ir_rejects_an_unsupported_format_before_dumping() {
    let project = fixture("callgraph/rta_interface");
    let project_arg = project.to_str().expect("project path");
    let out = temp_dir("invalid");
    let output = run_ir(&[project_arg, "-f", "xml", "-o", out.to_str().expect("output path")]);
    assert_eq!(output.status.code(), Some(2), "invalid format must fail with the CLI option error code");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unsupported ir format: xml. Expected one of: json, text, dot"), "{stderr}");
    assert!(output.stdout.is_empty(), "no summary may be printed on error");
    assert!(!out.exists(), "invalid format must not create the output directory");
}

#[test]
fn ir_stats_prints_the_stage_report_and_keeps_the_summary_parseable() {
    let project = fixture("cfg/increment");
    let project_arg = project.to_str().expect("project path");
    let out = temp_dir("stats");
    let output = run_ir(&[project_arg, "--stats", "-o", out.to_str().expect("output path")]);
    let value = summary(&output);
    assert_mainline_summary_shape(&value);
    assert_eq!(value["format"], "text");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("ArkAnalyzer Stage Statistics Report"), "missing stats report:\n{stderr}");
    assert!(stderr.contains("builderSdk"), "missing builderSdk stage:\n{stderr}");
    assert!(stderr.contains("infer:round"), "missing inference stage:\n{stderr}");
    assert!(out.join("IncrementSample.ts.ir").is_file(), "stats must not change the dumped files");

    let plain_out = temp_dir("stats-off");
    let plain = run_ir(&[project_arg, "-o", plain_out.to_str().expect("output path")]);
    summary(&plain);
    let plain_stderr = String::from_utf8_lossy(&plain.stderr);
    assert!(!plain_stderr.contains("ArkAnalyzer Stage Statistics Report"), "stats must be opt-in:\n{plain_stderr}");

    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&plain_out);
}
