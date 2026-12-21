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

use std::path::Path;
use std::process::Command;

#[test]
fn statistics_flag_prints_the_stage_report() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let project = manifest.join("../../../tests/resources/save");
    let output_dir = std::env::temp_dir().join(format!("arkanalyzer-cli-stats-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_arkanalyzer-cli"))
        .arg("--project")
        .arg(&project)
        .arg("--statistics")
        .arg("--output")
        .arg(&output_dir)
        .output()
        .expect("run cli");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "cli failed: {stderr}");
    assert!(stderr.contains("ArkAnalyzer Stage Statistics Report"), "missing report:\n{stderr}");
    assert!(stderr.contains("builderSdk"), "missing builderSdk stage:\n{stderr}");
    let _ = std::fs::remove_dir_all(&output_dir);
}
