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

use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURES: &[&str] = &[
    "Promise",
    "anonymous",
    "circularImport",
    "concurrent",
    "condExprTempBranch",
    "defUseChain",
    "dependency",
    "desugaring",
    "dummyMain",
    "emptyForLoop",
    "genericTypeLiteral",
    "localClass",
    "moduleMainEntry",
    "nsAnonNumbering",
    "nsAnonObject",
    "originalCfg",
    "reverseTopo",
    "sample",
    "scene",
    "sdkGlobalProbe",
    "ssa",
    "thirdModule",
    "typeCanonicalizerIntegration",
    "typeInference",
    "validator",
    "visiblevalue",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn require_oracle() -> bool {
    matches!(std::env::var("ARKANALYZER_REQUIRE_TS_ORACLE").as_deref(), Ok("1") | Ok("true"))
}

fn node_bin() -> String {
    std::env::var("NODE_BIN").unwrap_or_else(|_| "node".to_string())
}

fn oracle_root(repo: &Path) -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("ARKANALYZER_ORACLE") {
        let root = PathBuf::from(explicit);
        if root.join("lib/index.js").is_file() {
            return Ok(root);
        }
        return Err(format!("ARKANALYZER_ORACLE has no lib/index.js: {}", root.display()));
    }
    let script = repo.join("rust/scripts/build-oracle.sh");
    if !script.is_file() {
        return Err(format!("missing {}", script.display()));
    }
    let output = Command::new("bash")
        .arg(&script)
        .arg("--print-root")
        .arg("--quiet")
        .current_dir(repo)
        .output()
        .map_err(|error| format!("cannot run {}: {error}", script.display()))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() { "build-oracle.sh failed".to_string() } else { detail });
    }
    let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if root.is_empty() {
        return Err("build-oracle.sh printed an empty oracle root".to_string());
    }
    let root = PathBuf::from(root);
    if !root.join("lib/index.js").is_file() {
        return Err(format!("oracle has no lib/index.js: {}", root.display()));
    }
    Ok(root)
}

fn dump_typescript_ir(repo: &Path, oracle: &Path, project: &Path, output: &Path) -> Result<(), String> {
    let script = repo.join("rust/scripts/ts-dump.js");
    let output_status = Command::new(node_bin())
        .arg(&script)
        .arg("--project")
        .arg(project)
        .arg("--infer")
        .arg("1")
        .arg("--format")
        .arg("text")
        .arg("--output")
        .arg(output)
        .env("ARKANALYZER_ROOT", oracle)
        .current_dir(repo)
        .output()
        .map_err(|error| format!("cannot run {}: {error}", script.display()))?;
    if output_status.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output_status.stderr);
    let stdout = String::from_utf8_lossy(&output_status.stdout);
    Err(format!("ts-dump failed for {}: {stdout}{stderr}", project.display()))
}

fn collect_ir_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_ir_files_into(root, &mut files);
    files.sort();
    files
}

fn collect_ir_files_into(dir: &Path, files: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()));
    for entry in entries {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect_ir_files_into(&path, files);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("ir") {
            files.push(path);
        }
    }
}

fn ir_file_name(root: &Path, ir_path: &Path) -> String {
    let relative = ir_path.strip_prefix(root).unwrap_or(ir_path);
    let text = relative.to_string_lossy().replace('\\', "/");
    text.strip_suffix(".ir").unwrap_or(&text).to_string()
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unavailable(reason: String) {
    if require_oracle() {
        panic!("TypeScript oracle is required for live IR comparison: {reason}");
    }
    eprintln!("skipping live TS IR comparison: {reason}");
}

#[test]
fn rust_text_ir_matches_live_typescript_oracle() {
    let repo = repo_root();
    if Command::new(node_bin()).arg("--version").output().is_err() {
        unavailable(format!("{} is not available", node_bin()));
        return;
    }
    let oracle = match oracle_root(&repo) {
        Ok(root) => root,
        Err(reason) => {
            unavailable(reason);
            return;
        }
    };

    let mut compared_files = 0;
    for fixture in FIXTURES {
        let project = repo.join("tests/resources").join(fixture);
        assert!(project.is_dir(), "missing resource directory for fixture {fixture}");
        let dump_dir = TempDir(std::env::temp_dir().join(format!("arkanalyzer-save-baseline-{}-{fixture}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dump_dir.0);
        std::fs::create_dir_all(&dump_dir.0).expect("temp dump directory");
        dump_typescript_ir(&repo, &oracle, &project, &dump_dir.0).unwrap_or_else(|error| panic!("{error}"));

        let mut config = SceneConfig::new(None);
        config.build_from_project_dir(&project.to_string_lossy(), &[]);
        let mut scene = Scene::new();
        scene.build_scene_from_project_dir(&config);
        scene.infer_types(1);

        let ir_files = collect_ir_files(&dump_dir.0);
        assert!(!ir_files.is_empty(), "oracle dump of {fixture} produced no .ir files");
        for ir_path in ir_files {
            let name = ir_file_name(&dump_dir.0, &ir_path);
            let expected = std::fs::read_to_string(&ir_path).expect("oracle IR file");
            let file = scene
                .get_files()
                .into_iter()
                .find(|file| file.get_name(&scene.registry) == name)
                .unwrap_or_else(|| panic!("Rust scene of {fixture} is missing oracle file {name}"));
            let actual = dump_file_to_ir(&mut scene, &file);
            assert_eq!(actual, expected, "text IR drifted from the live TypeScript oracle: {fixture}/{name}");
            compared_files += 1;
        }
    }
    assert!(compared_files > 10, "expected several files to compare, got {compared_files}");
}
