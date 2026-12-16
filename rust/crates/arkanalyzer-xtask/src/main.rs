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
    println!("  profile     measure a Rust Scene build. --debug (default) or --release");
    println!("              args: [project|repo] [infer_times] [--retain-source] [--hot-top <n>] [--out <dir>] [--json <path>]");
    println!("  native-on   run the TypeScript suite with ARKANALYZER_NATIVE_MODE=on (flags: --json <path>, --baseline <json>)");
    println!("  oracle      build or verify the pinned TypeScript oracle (flags: --check, --write-lock, --force, --commit <rev>, --repo <path>)");
    println!("  parity      run the TypeScript/Rust IR parity check for tests/resources (flags: <filter>, --fail-on-diff, --json <path>, --max-diff <n>, --baseline <json>)");
    println!("  version     print the workspace version");
}
