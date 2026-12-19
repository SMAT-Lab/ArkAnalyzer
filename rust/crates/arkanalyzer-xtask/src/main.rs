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

mod check;
mod doc;
mod native_on;
mod native_smoke;
mod oracle;
mod parity;
mod profile;
mod workspace;

use std::process::ExitCode;

fn enable_default_backtrace() {
    if std::env::var_os("RUST_BACKTRACE").is_some() {
        return;
    }
    // `set_var` is unsafe as of Rust 1.87. This runs once, before any other thread starts.
    unsafe {
        std::env::set_var("RUST_BACKTRACE", "1");
    }
}

fn main() -> ExitCode {
    enable_default_backtrace();
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".to_string());
    let flags: Vec<String> = args.collect();
    match command.as_str() {
        "native-on" => native_on::run(&flags),
        "check" => check::run(false),
        "check-all" => check::run(true),
        "fix" => check::fix(),
        "doc" => doc::run(&flags),
        "native-smoke" => native_smoke::run(),
        "profile" => profile::run(&flags),
        "oracle" => oracle::run(&flags),
        "parity" => parity::run(&flags),
        "version" => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            print_usage();
            ExitCode::SUCCESS
        }
    }
}

fn print_usage() {
    println!("usage: cargo xtask <command>");
    println!("  check       cargo fmt --check + cargo clippy -D warnings");
    println!("  check-all   check + cargo test + cargo doc");
    println!("  fix         cargo fmt + cargo clippy --fix");
    println!("  doc         public API docs for arkanalyzer (flags: --workspace, --open)");
    println!("  native-smoke  build the napi addon and run script/native/smoke.js");
    println!("  profile     measure a Rust Scene build (release, Cargo profile perf)");
    println!("              args: [project|repo] [--retain-source] [--hot-top <n>] [--out <dir>] [--json <path>]");
    println!("              streaming: --streaming [--memory-budget-bytes <n>] [--evict-at <ratio>] [--dispose-modules]");
    println!("              allocator: --page-allocator runs perf_streaming with the page-returning measurement allocator");
    println!("  native-on   run the TypeScript suite with ARKANALYZER_NATIVE_MODE=on (flags: --json <path>, --baseline <json>)");
    println!("  oracle      build or verify the pinned TypeScript oracle (flags: --check, --write-lock, --force, --commit <rev>, --repo <path>)");
    println!("  parity      run the TypeScript/Rust IR parity check for tests/resources (flags: <filter>, --fail-on-diff, --json <path>, --max-diff <n>, --baseline <json>)");
    println!("  version     print the workspace version");
}
