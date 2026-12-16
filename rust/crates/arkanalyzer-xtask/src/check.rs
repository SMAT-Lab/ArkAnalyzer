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
