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
