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

//! Workspace root and the process helpers shared by xtask commands.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..")
}

pub(crate) fn canonical_root() -> PathBuf {
    let root = root();
    std::fs::canonicalize(&root).unwrap_or(root)
}

pub(crate) fn resolve_under(root: &Path, path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    if path.is_absolute() { path } else { root.join(path) }
}

pub(crate) fn run_cargo(args: &[&str]) -> bool {
    println!("+ cargo {}", args.join(" "));
    Command::new("cargo").args(args).status().map(|status| status.success()).unwrap_or(false)
}

pub(crate) fn run_command(program: &str, args: &[&str], cwd: &Path) -> bool {
    println!("+ {} {} (cwd: {})", program, args.join(" "), cwd.display());
    Command::new(program).args(args).current_dir(cwd).status().map(|status| status.success()).unwrap_or(false)
}

pub(crate) fn exit_code(ok: bool) -> ExitCode {
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
