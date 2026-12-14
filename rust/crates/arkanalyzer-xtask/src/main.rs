use std::path::{Path, PathBuf};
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

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..")
}

fn profile(flags: &[String]) -> ExitCode {
    let root = workspace_root();
    let manifest = root.join("rust").join("Cargo.toml");
    let mut command = Command::new("cargo");
    command
        .arg("run")
        .arg("-q")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("-p")
        .arg("arkanalyzer")
        .arg("--example")
        .arg("profile_scene")
        .arg("--")
        .args(flags)
        .current_dir(&root);
    match command.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("cannot run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}

fn native_on(flags: &[String]) -> ExitCode {
    let root = workspace_root();
    let option_index = |name: &str| flags.iter().position(|flag| flag == name);
    let value_after = |index: usize| flags.get(index + 1).cloned();
    let json_path = option_index("--json").and_then(value_after);
    let baseline_path = option_index("--baseline").and_then(value_after);
    let filter = option_index("--filter").and_then(value_after);
    let node = std::env::var("NODE_BIN").unwrap_or_else(|_| "node".to_string());
    let addon = std::env::var("ARKANALYZER_NATIVE_PATH").unwrap_or_else(|_| "/tmp/ark-native-test.node".to_string());
    let node_dir = Path::new(&node).parent().map(|dir| dir.to_string_lossy().to_string()).unwrap_or_default();
    let path_env = match std::env::var("PATH") {
        Ok(existing) if !node_dir.is_empty() => format!("{node_dir}:{existing}"),
        Ok(existing) => existing,
        Err(_) => node_dir.clone(),
    };
    let npx = Path::new(&node)
        .parent()
        .map(|dir| dir.join("npx"))
        .filter(|path| path.exists())
        .unwrap_or_else(|| PathBuf::from("npx"));
    let mut command = Command::new(npx);
    command.arg("vitest").arg("run").arg("--exclude").arg("tests/unit/cppCore");
    if let Some(pattern) = &filter {
        command.arg(pattern);
    }
    let output = command
        .current_dir(&root)
        .env("ARKANALYZER_NATIVE_MODE", "on")
        .env("ARKANALYZER_NATIVE_PATH", &addon)
        .env("NODE_BIN", &node)
        .env("PATH", &path_env)
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            eprintln!("cannot run vitest: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let Some((failed, passed)) = parse_counts(&text, "Tests") else {
        eprintln!("cannot parse the vitest summary");
        for line in text.lines().rev().take(20) {
            eprintln!("| {line}");
        }
        return ExitCode::FAILURE;
    };
    let files = parse_counts(&text, "Test Files").unwrap_or((0, 0));
    println!("native-on: {failed} failed / {passed} passed tests, {} failed / {} passed files", files.0, files.1);
    let failures: Vec<String> = text.lines().filter_map(|line| line.trim().strip_prefix("FAIL ")).map(|line| line.trim().replace('"', "\\\"")).collect();
    let failures_json: Vec<String> = failures.iter().map(|name| format!("\"{name}\"")).collect();
    let report = format!(
        "{{\"testsFailed\":{failed},\"testsPassed\":{passed},\"filesFailed\":{},\"filesPassed\":{},\"failures\":[{}]}}",
        files.0,
        files.1,
        failures_json.join(",")
    );
    if let Some(path) = &json_path {
        if let Err(error) = std::fs::write(path, &report) {
            eprintln!("cannot write {path}: {error}");
            return ExitCode::FAILURE;
        }
        println!("json: {path}");
    }
    if let Some(path) = &baseline_path {
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(error) => {
                eprintln!("cannot read {path}: {error}");
                return ExitCode::FAILURE;
            }
        };
        let previous = parse_json_number(&raw, "testsFailed").unwrap_or(0);
        if failed > previous {
            eprintln!("native-on regressed: {failed} > {previous} failing tests");
            return ExitCode::FAILURE;
        }
        println!("baseline: {failed} <= {previous} failing tests");
    }
    ExitCode::SUCCESS
}

fn parse_counts(text: &str, prefix: &str) -> Option<(usize, usize)> {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with(prefix) {
            continue;
        }
        let rest = trimmed[prefix.len()..].trim();
        let mut failed = 0usize;
        let mut passed = 0usize;
        for part in rest.split('|') {
            let part = part.trim();
            let number = part.split_whitespace().next().and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
            if part.contains("failed") {
                failed = number;
            } else if part.contains("passed") {
                passed = number;
            }
        }
        return Some((failed, passed));
    }
    None
}

fn parse_json_number(text: &str, key: &str) -> Option<usize> {
    let marker = format!("\"{key}\"");
    let start = text.find(&marker)? + marker.len();
    let rest = &text[start..];
    let colon = rest.find(':')? + 1;
    let digits: String = rest[colon..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn parity(flags: &[String]) -> ExitCode {
    let root = workspace_root();
    let resources = root.join("tests").join("resources");
    let script = root.join("rust").join("scripts").join("compare-ts-ir.sh");
    let node = std::env::var("NODE_BIN").unwrap_or_else(|_| "node".to_string());
    let json_index = flags.iter().position(|flag| flag == "--json");
    let option_value_indexes: Vec<usize> = ["--json", "--max-diff", "--baseline"]
        .iter()
        .filter_map(|option| flags.iter().position(|flag| flag == option))
        .map(|index| index + 1)
        .collect();
    let filter: Option<&String> = flags
        .iter()
        .enumerate()
        .find_map(|(index, flag)| (!flag.starts_with("--") && !option_value_indexes.contains(&index)).then_some(flag));
    let fail_on_diff = flags.iter().any(|flag| flag == "--fail-on-diff");
    let baseline_path = flags.iter().position(|flag| flag == "--baseline").and_then(|index| flags.get(index + 1)).cloned();
    let max_diff = flags
        .iter()
        .position(|flag| flag == "--max-diff")
        .and_then(|index| flags.get(index + 1))
        .and_then(|value| value.parse::<usize>().ok());
    let json_path = json_index.and_then(|index| flags.get(index + 1)).cloned();
    let mut entries: Vec<PathBuf> = match std::fs::read_dir(&resources) {
        Ok(entries) => entries.filter_map(|entry| entry.ok()).map(|entry| entry.path()).filter(|path| path.is_dir()).collect(),
        Err(error) => {
            eprintln!("cannot read {}: {error}", resources.display());
            return ExitCode::FAILURE;
        }
    };
    entries.sort();
    let mut passed = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let mut records: Vec<(String, bool, usize, usize)> = Vec::new();
    for directory in &entries {
        let name = directory.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        if filter.map(|filter| !name.contains(filter.as_str())).unwrap_or(false) {
            continue;
        }
        let output = Command::new("bash").arg(&script).arg(directory).arg("1").env("NODE_BIN", &node).current_dir(&root).output();
        match output {
            Ok(output) if output.status.success() => {
                passed += 1;
                println!("pass  {name}");
                records.push((name, true, 0, 0));
            }
            Ok(output) => {
                let text = String::from_utf8_lossy(&output.stdout);
                let added = text.lines().filter(|line| line.starts_with('+') && !line.starts_with("+++")).count();
                let deleted = text.lines().filter(|line| line.starts_with('-') && !line.starts_with("---")).count();
                println!("diff  {name} (-{deleted} +{added})");
                records.push((name.clone(), false, added, deleted));
                failed.push(name);
            }
            Err(error) => {
                eprintln!("cannot run {}: {error}", script.display());
                return ExitCode::FAILURE;
            }
        }
    }
    let total = passed + failed.len();
    println!();
    println!("IR parity: {passed}/{total} exact, {} with diff", failed.len());
    if !failed.is_empty() {
        println!("diff: {}", failed.join(", "));
    }
    if let Some(path) = json_path {
        let entries: Vec<String> = records
            .iter()
            .map(|(name, passed, added, deleted)| format!("{{\"name\":\"{name}\",\"passed\":{passed},\"added\":{added},\"deleted\":{deleted}}}"))
            .collect();
        let report = format!("{{\"total\":{},\"passed\":{},\"diff\":{},\"entries\":[{}]}}", records.len(), passed, failed.len(), entries.join(","));
        if let Err(error) = std::fs::write(&path, report) {
            eprintln!("cannot write {path}: {error}");
            return ExitCode::FAILURE;
        }
        println!("json: {path}");
    }
    if let Some(path) = baseline_path {
        match regression_against(&records, &path) {
            Ok(regressions) => {
                for (name, previous, current) in &regressions {
                    eprintln!("regression {name}: {previous} -> {current} changed lines");
                }
                if !regressions.is_empty() {
                    eprintln!("parity regressed in {} resource(s)", regressions.len());
                    return ExitCode::FAILURE;
                }
                println!("baseline: no regression");
            }
            Err(error) => {
                eprintln!("cannot compare with {path}: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    let over_budget = max_diff.map(|budget| failed.len() > budget).unwrap_or(false);
    if over_budget {
        eprintln!("diff budget exceeded: {} > {}", failed.len(), max_diff.unwrap_or(0));
    }
    if fail_on_diff && !failed.is_empty() || over_budget {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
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
        "native-on" => native_on(&flags),
        "check" => check(false),
        "check-all" => check(true),
        "fix" => fix(),
        "doc" => doc(&flags),
        "native-smoke" => native_smoke(),
        "profile" => profile(&flags),
        "parity" => parity(&flags),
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
            println!("  profile     build a project with statistics and print the stage report (args pass to profile_scene)");
            println!("  native-on   run the TypeScript suite with ARKANALYZER_NATIVE_MODE=on (flags: --json <path>, --baseline <json>)");
            println!("  parity      run the TypeScript/Rust IR parity check for tests/resources (flags: <filter>, --fail-on-diff, --json <path>, --max-diff <n>, --baseline <json>)");
            println!("  version     print the workspace version");
            ExitCode::SUCCESS
        }
    }
}

fn regression_against(records: &[(String, bool, usize, usize)], path: &str) -> Result<Vec<(String, usize, usize)>, String> {
    let raw = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let entries = value.get("entries").and_then(|entries| entries.as_array()).ok_or_else(|| "baseline has no entries".to_string())?;
    let mut baseline: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for entry in entries {
        let Some(name) = entry.get("name").and_then(|name| name.as_str()) else {
            continue;
        };
        let added = entry.get("added").and_then(|value| value.as_u64()).unwrap_or(0) as usize;
        let deleted = entry.get("deleted").and_then(|value| value.as_u64()).unwrap_or(0) as usize;
        baseline.insert(name, added + deleted);
    }
    let mut regressions = Vec::new();
    for (name, passed, added, deleted) in records {
        if *passed {
            continue;
        }
        let current = added + deleted;
        match baseline.get(name.as_str()) {
            Some(previous) if current > *previous => regressions.push((name.clone(), *previous, current)),
            None => regressions.push((name.clone(), 0, current)),
            _ => {}
        }
    }
    Ok(regressions)
}
