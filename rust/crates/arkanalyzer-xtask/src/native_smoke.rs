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
