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
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/cfg/increment")
}

fn output_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arkanalyzer-cli-ir-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn ir_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
                .filter(|name| name.ends_with(".ir"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn writes_a_text_ir_file_per_source_file() {
    let out = output_dir("text");
    let status = Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli"))
        .args([
            "--project",
            fixture().to_str().expect("fixture path"),
            "--format",
            "text",
            "--output",
            out.to_str().expect("output path"),
        ])
        .status()
        .expect("run the cli");
    assert!(status.success(), "the cli must exit successfully");
    let files = ir_files(&out);
    assert!(files.contains(&"IncrementSample.ts.ir".to_string()), "the source file must be dumped: {files:?}");
    assert!(files.iter().all(|name| name.ends_with(".ir")), "{files:?}");
    let content = std::fs::read_to_string(out.join("IncrementSample.ts.ir")).expect("ir file");
    assert!(content.contains("label0:"), "the dump must contain blocks");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn writes_a_json_ir_file_per_source_file() {
    let out = output_dir("json");
    let status = Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli"))
        .args([
            "--project",
            fixture().to_str().expect("fixture path"),
            "--format",
            "json",
            "--output",
            out.to_str().expect("output path"),
        ])
        .status()
        .expect("run the cli");
    assert!(status.success(), "the cli must exit successfully");
    let entries: Vec<String> = std::fs::read_dir(&out)
        .map(|entries| entries.filter_map(|entry| entry.ok()).filter_map(|entry| entry.file_name().to_str().map(str::to_string)).collect())
        .unwrap_or_default();
    assert!(!entries.is_empty(), "the json dump must write at least one file");
    let json_file = entries.iter().find(|name| name.ends_with(".json")).expect("a json file");
    let content = std::fs::read_to_string(out.join(json_file)).expect("json file");
    assert!(content.trim_start().starts_with('{'), "the json dump must be an object");
    let _ = std::fs::remove_dir_all(&out);
}
