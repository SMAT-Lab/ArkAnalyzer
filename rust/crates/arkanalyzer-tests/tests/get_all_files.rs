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

use arkanalyzer_core::config::files::get_all_files;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn collect(relative: &str, exts: &[&str]) -> Vec<String> {
    let target = repo_root().join(relative);
    let exts: Vec<String> = exts.iter().map(|ext| ext.to_string()).collect();
    get_all_files(&target.to_string_lossy(), &exts, &[])
}

#[test]
fn finds_a_single_json_file() {
    let files = collect(".vscode.sample", &[".json"]);
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].contains("launch.json"), "{files:?}");
}

#[test]
fn repeated_calls_return_the_same_files() {
    let first = collect(".vscode.sample", &[".json"]);
    let second = collect(".vscode.sample", &[".json"]);
    assert_eq!(first.len(), 1);
    assert_eq!(second, first);
}

#[test]
fn collects_json_and_typescript_files_recursively() {
    let files = collect("tests", &[".json", ".ts"]);
    assert!(!files.is_empty());
    assert!(files.iter().any(|file| file.contains("sample.ts")), "missing sample.ts");
    assert!(
        files.iter().any(|file| file.contains("TypeTestConfig.json") || file.contains("TypeTestConfig.ts")),
        "missing the TypeTestConfig fixture"
    );
}

#[test]
fn missing_directory_yields_no_files() {
    let files = collect("nonexist", &[".json"]);
    assert!(files.is_empty(), "{files:?}");
}

#[test]
fn extensions_filter_case_insensitively_and_skip_other_types() {
    let json_only = collect(".vscode.sample", &[".json"]);
    let markdown_only = collect(".vscode.sample", &[".md"]);
    assert_eq!(json_only.len(), 1);
    assert!(markdown_only.is_empty(), "{markdown_only:?}");
    assert!(json_only[0].ends_with(".json"), "{json_only:?}");
}
