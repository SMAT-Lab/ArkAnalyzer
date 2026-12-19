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

//! `cargo xtask native-smoke`: build the napi addon and run the smoke script.

use crate::workspace::{self, exit_code};
use std::process::ExitCode;

pub(crate) fn run() -> ExitCode {
    let root = workspace::root();
    if !workspace::run_cargo(&["build", "-p", "arkanalyzer-napi"]) {
        return ExitCode::FAILURE;
    }
    let script = root.join("script").join("native").join("smoke.js");
    let node = std::env::var("ARKANALYZER_NODE").unwrap_or_else(|_| "node".to_string());
    let passed = workspace::run_command(&node, &[script.to_string_lossy().as_ref()], &root);
    exit_code(passed)
}
