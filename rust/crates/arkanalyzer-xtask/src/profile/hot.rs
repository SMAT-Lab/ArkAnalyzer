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

//! Parse `/usr/bin/sample` output into scene frames, allocator leaves, and waits.

use std::path::Path;

const IDLE_SYMBOLS: &[&str] = &[
    "__psynch_cvwait",
    "psynch_cvwait",
    "__semwait_signal",
    "semwait_signal",
    "semaphore_wait_trap",
    "kevent",
    "kevent64",
    "mach_msg2_trap",
    "__select",
    "select",
    "pthread_cond_wait",
    "_pthread_cond_wait",
    "start_wqthread",
    "_pthread_wqthread",
    "pthread_wqthread",
    "__ulock_wait",
    "__ulock_wait2",
    "ulock_wait",
    "poll",
    "read",
    "swtch_pri",
];

pub(super) struct HotFunction {
    pub(super) symbol: String,
    pub(super) image: String,
    pub(super) label: String,
    pub(super) samples: u64,
    pub(super) idle: bool,
    pub(super) runtime: bool,
}

pub(super) fn parse_file(path: &Path) -> Vec<HotFunction> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Some(start) = text.find("Sort by top of stack") else {
        return Vec::new();
    };
    let section = &text[start..];
    let end = section.find("Binary Images").unwrap_or(section.len());
    section[..end]
        .lines()
        .skip(1)
        .filter_map(parse_line)
        .map(|(symbol, image, samples)| HotFunction {
            label: short_label(&symbol),
            idle: is_idle(&symbol),
            runtime: is_runtime(&symbol, &image),
            symbol,
            image,
            samples,
        })
        .collect()
}

pub(super) fn explain_empty(out: &Path, hot: &[HotFunction]) -> Option<String> {
    if !hot.is_empty() {
        return None;
    }
    if !cfg!(target_os = "macos") {
        return Some("sample(1) is available on macOS".to_string());
    }
    let log = std::fs::read_to_string(out.join("sample.log")).unwrap_or_default();
    log.lines().find(|line| !line.trim().is_empty()).map(str::trim).map(str::to_string)
}

fn parse_line(line: &str) -> Option<(String, String, u64)> {
    let trimmed = line.trim();
    let split = trimmed.rfind(|ch: char| ch.is_whitespace())?;
    let samples: u64 = trimmed[split + 1..].parse().ok()?;
    let body = trimmed[..split].trim();
    if body.is_empty() {
        return None;
    }
    let (symbol, image) = match body.find("  (in ") {
        Some(index) => {
            let symbol = body[..index].trim().to_string();
            let image = body[index + 6..].trim().trim_end_matches(')').to_string();
            (symbol, image)
        }
        None => (body.to_string(), String::new()),
    };
    if symbol.is_empty() { None } else { Some((symbol, image, samples)) }
}

fn is_runtime(symbol: &str, image: &str) -> bool {
    image.contains("libsystem_malloc")
        || image.contains("libsystem_platform")
        || symbol.starts_with("_xzm_")
        || symbol.starts_with("_malloc")
        || matches!(symbol, "_free" | "_calloc" | "_realloc" | "<deduplicated_symbol>")
}

fn is_idle(symbol: &str) -> bool {
    let bare = symbol.trim_start_matches('_');
    IDLE_SYMBOLS.iter().any(|name| *name == symbol || *name == bare)
}

fn short_label(symbol: &str) -> String {
    let demangled = demangle_symbol(symbol);
    let cleaned = strip_crate_hash(&demangled);
    let parts: Vec<&str> = cleaned.split("::").filter(|part| !part.is_empty()).collect();
    let start = parts.len().saturating_sub(4);
    truncate_label(if parts.is_empty() { symbol.to_string() } else { parts[start..].join("::") })
}

fn demangle_symbol(symbol: &str) -> String {
    for candidate in [symbol, symbol.strip_prefix('_').unwrap_or(symbol)] {
        if let Ok(demangled) = rustc_demangle::try_demangle(candidate) {
            let text = demangled.to_string();
            if text != candidate && text != symbol {
                return text;
            }
        }
    }
    symbol.to_string()
}

fn strip_crate_hash(label: &str) -> String {
    let mut out = String::new();
    let mut rest = label;
    while let Some(start) = rest.find('[') {
        let Some(end) = rest[start + 1..].find(']') else {
            break;
        };
        let inside = &rest[start + 1..start + 1 + end];
        if inside.len() < 8 || !inside.chars().all(|ch| ch.is_ascii_hexdigit()) {
            break;
        }
        out.push_str(&rest[..start]);
        rest = &rest[start + 1 + end + 1..];
    }
    out.push_str(rest);
    out
}

fn truncate_label(label: String) -> String {
    if label.len() <= 160 {
        return label;
    }
    let mut end = 160;
    while !label.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &label[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample_top_and_drops_idle_from_the_working_set() {
        let text = "\
Call graph:
    1 start
Sort by top of stack, same collapsed (when >= 5):
        __semwait_signal  (in libsystem_kernel.dylib)        829
        _ZN3foo3barE  (in perf_scene)        120
        _malloc_zone_malloc  (in libsystem_malloc.dylib)        40
        plain_fn  (in perf_scene)        30

Binary Images:
        0x1 - 0x2 perf_scene 10
";
        let path = std::env::temp_dir().join(format!("arkanalyzer-sample-test-{}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let hot = parse_file(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(hot.len(), 4);
        assert!(hot[0].idle);
        assert_eq!(hot[1].label, "foo::bar");
        assert_eq!(hot[1].samples, 120);
        assert!(!hot[1].idle);
        assert!(!hot[1].runtime);
        assert!(hot[2].runtime);
        assert_eq!(hot[3].label, "plain_fn");
        assert_eq!(
            short_label("arkanalyzer_core[c9e8d274feac30da]::base::position::compute_line_starts"),
            "arkanalyzer_core::base::position::compute_line_starts"
        );
    }
}
