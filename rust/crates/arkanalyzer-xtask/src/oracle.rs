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

//! `cargo xtask oracle`: build, verify, or (re)pin the TypeScript oracle.
//!
//! The oracle is the TS side of every IR parity check. It is produced from a pinned
//! mainline commit by `rust/scripts/build-oracle.sh` and recorded in `rust/oracle.lock.json`
//! so a drifting checkout or toolchain fails loudly instead of skewing the diff counts.

use crate::workspace;
use std::process::{Command, ExitCode};

pub(crate) fn script_path() -> std::path::PathBuf {
    workspace::root().join("rust").join("scripts").join("build-oracle.sh")
}

pub(crate) fn run(flags: &[String]) -> ExitCode {
    let root = workspace::root();
    let script = script_path();
    if !script.exists() {
        eprintln!("missing {}", script.display());
        return ExitCode::FAILURE;
    }
    let mut command = Command::new("bash");
    command.arg(&script).current_dir(&root);
    for flag in ["--check", "--write-lock", "--force", "--quiet"] {
        if flags.iter().any(|value| value == flag) {
            command.arg(flag);
        }
    }
    if let Some(commit) = value_after(flags, "--commit") {
        command.arg("--commit").arg(commit);
    }
    if let Some(repo) = value_after(flags, "--repo") {
        command.arg("--repo").arg(repo);
    }
    let status = command.status();
    match status {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("cannot run {}: {error}", script.display());
            ExitCode::FAILURE
        }
    }
}

/// Warms the oracle cache before a parity run. A stale lock only warns: the harness still
/// measures against the pinned commit, it just records that the lock was not updated.
pub(crate) fn preflight() {
    let root = workspace::root();
    let script = script_path();
    if !script.exists() {
        eprintln!("warning: {} is missing; parity will fail", script.display());
        return;
    }
    let output = Command::new("bash").arg(&script).arg("--check").current_dir(&root).output();
    match output {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(line) = stdout.lines().last() {
                println!("{line}");
            }
        }
        Ok(output) => {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
            eprintln!("warning: oracle does not match rust/oracle.lock.json: {detail}");
            eprintln!("warning: run `cargo xtask oracle --write-lock` after reviewing the diff");
        }
        Err(error) => eprintln!("warning: cannot run {}: {error}", script.display()),
    }
}

/// Directory names of `tests/resources` at the pinned commit. `None` means the corpus
/// cannot be resolved (no mainline checkout); parity then falls back to the working tree.
pub(crate) fn corpus() -> Option<Vec<String>> {
    let root = workspace::root();
    let script = script_path();
    if !script.exists() {
        return None;
    }
    let output = Command::new("bash").arg(&script).arg("--print-resources").current_dir(&root).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let names: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    (!names.is_empty()).then_some(names)
}

fn value_after(flags: &[String], name: &str) -> Option<String> {
    flags.iter().position(|flag| flag == name).and_then(|index| flags.get(index + 1).cloned())
}
