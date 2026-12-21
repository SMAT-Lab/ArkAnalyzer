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

//! `cargo xtask doc`: generate API docs and check the crate index links.

use crate::workspace::{self, exit_code};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub(crate) fn cargo_args(workspace: bool, open: bool) -> Vec<&'static str> {
    let mut args = vec!["doc"];
    if workspace {
        args.push("--workspace");
    } else {
        args.extend(["-p", "arkanalyzer"]);
    }
    args.push("--no-deps");
    if open {
        args.push("--open");
    }
    args
}

pub(crate) fn run(flags: &[String]) -> ExitCode {
    let mut workspace = false;
    let mut open = false;
    for flag in flags {
        match flag.as_str() {
            "--workspace" => workspace = true,
            "--open" => open = true,
            other => {
                eprintln!("unknown flag: {other}");
                return ExitCode::FAILURE;
            }
        }
    }
    let dir = doc_dir();
    let _ = std::fs::remove_dir_all(&dir);
    if !workspace::run_cargo(&cargo_args(workspace, open)) {
        return ExitCode::FAILURE;
    }
    let entry = doc_dir().join("arkanalyzer/index.html");
    if !entry.exists() {
        eprintln!("doc entry not found: {}", entry.display());
        return ExitCode::FAILURE;
    }
    let missing = missing_index_links(&entry);
    if !missing.is_empty() {
        eprintln!("crate index lists {} page(s) that were not generated:", missing.len());
        for href in missing.iter().take(10) {
            eprintln!("  {href}");
        }
        return ExitCode::FAILURE;
    }
    if !open {
        println!("API docs: {}", entry.display());
    }
    exit_code(true)
}

fn doc_dir() -> PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("target"));
    target.join("doc")
}

fn missing_index_links(index: &Path) -> Vec<String> {
    let Ok(html) = std::fs::read_to_string(index) else {
        return Vec::new();
    };
    let dir = index.parent().unwrap_or_else(|| Path::new("."));
    let mut missing = Vec::new();
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("href=\"") {
        rest = &rest[pos + 6..];
        let Some(end) = rest.find('"') else { break };
        let href = &rest[..end];
        if href.ends_with(".html") && !href.contains("://") && !href.starts_with('#') && !dir.join(href).exists() {
            missing.push(href.to_string());
        }
    }
    missing
}
