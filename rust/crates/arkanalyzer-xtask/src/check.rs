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

//! `check`, `check-all`, and `fix`.

use crate::doc;
use crate::workspace::{self, exit_code};
use std::process::ExitCode;

pub(crate) fn run(include_tests: bool) -> ExitCode {
    let mut ok = workspace::run_cargo(&["fmt", "--all", "--", "--check"]);
    ok &= workspace::run_cargo(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]);
    if include_tests {
        ok &= workspace::run_cargo(&["test", "--workspace", "--locked"]);
        ok &= workspace::run_cargo(&doc::cargo_args(true, false));
    }
    exit_code(ok)
}

pub(crate) fn fix() -> ExitCode {
    let mut ok = workspace::run_cargo(&["fmt", "--all"]);
    ok &= workspace::run_cargo(&["clippy", "--fix", "--workspace", "--all-targets", "--allow-dirty", "--allow-staged"]);
    exit_code(ok)
}
