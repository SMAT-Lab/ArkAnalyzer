use std::path::Path;
use std::process::{Command, ExitCode};

fn run_cargo(args: &[&str]) -> bool {
    println!("+ cargo {}", args.join(" "));
    Command::new("cargo").args(args).status().map(|status| status.success()).unwrap_or(false)
}

fn run_command(program: &str, args: &[&str], cwd: &Path) -> bool {
    println!("+ {} {} (cwd: {})", program, args.join(" "), cwd.display());
    Command::new(program).args(args).current_dir(cwd).status().map(|status| status.success()).unwrap_or(false)
}

fn native_smoke() -> ExitCode {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..");
    let ok = run_cargo(&["build", "-p", "arkanalyzer-napi"]);
    if !ok {
        return ExitCode::FAILURE;
    }
    let script = workspace_root.join("script").join("native").join("smoke.js");
    let node = std::env::var("ARKANALYZER_NODE").unwrap_or_else(|_| "node".to_string());
    let passed = run_command(&node, &[script.to_string_lossy().as_ref()], &workspace_root);
    if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn doc_args(workspace: bool, open: bool) -> Vec<&'static str> {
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

fn doc_dir() -> std::path::PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from("target"));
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

fn doc(flags: &[String]) -> ExitCode {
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
    if !run_cargo(&doc_args(workspace, open)) {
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
    ExitCode::SUCCESS
}

fn check(include_tests: bool) -> ExitCode {
    let mut ok = run_cargo(&["fmt", "--all", "--", "--check"]);
    ok &= run_cargo(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]);
    if include_tests {
        ok &= run_cargo(&["test", "--workspace", "--locked"]);
        ok &= run_cargo(&doc_args(true, false));
    }
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn fix() -> ExitCode {
    let mut ok = run_cargo(&["fmt", "--all"]);
    ok &= run_cargo(&["clippy", "--fix", "--workspace", "--all-targets", "--allow-dirty", "--allow-staged"]);
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".to_string());
    let flags: Vec<String> = args.collect();
    match command.as_str() {
        "check" => check(false),
        "check-all" => check(true),
        "fix" => fix(),
        "doc" => doc(&flags),
        "native-smoke" => native_smoke(),
        "version" => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            println!("usage: cargo xtask <command>");
            println!("  check       cargo fmt --check + cargo clippy -D warnings");
            println!("  check-all   check + cargo test + cargo doc");
            println!("  fix         cargo fmt + cargo clippy --fix");
            println!("  doc         public API docs for arkanalyzer (flags: --workspace, --open)");
            println!("  native-smoke  build the napi addon and run script/native/smoke.js");
            println!("  version     print the workspace version");
            ExitCode::SUCCESS
        }
    }
}
