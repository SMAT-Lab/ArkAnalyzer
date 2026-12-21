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

//! Scene construction, query helpers and project dumps.

pub use arkanalyzer_core::dfx::statistics::{MemoryUsage, release_free_memory};
pub use arkanalyzer_core::scene::memory_objects::MemoryObjects;
pub use arkanalyzer_core::scene::{BudgetOutcome, FileAst, IrReleaseStats, ModuleBuildOptions, ModuleBuildReport, ModuleBuildStats, Scene, SceneBuildReport};

/// Returns the stage statistics report, or `None` when statistics are disabled.
pub fn statistics_report(scene: &Scene) -> Option<String> {
    scene.statistics_report()
}

/// Returns the live size of the scene: RSS plus arena and model counts (roadmap R6.1).
pub fn memory_usage(scene: &Scene) -> MemoryUsage {
    scene.memory_usage()
}

/// Returns the number of files known to the scene, including SDK declarations.
pub fn file_count(scene: &Scene) -> usize {
    scene.registry.file_sig_canonicalizer.size()
}

/// Returns the names of project files (excluding SDK/built-in files).
pub fn project_file_names(scene: &Scene) -> Vec<String> {
    scene.get_files().iter().map(|file| file.get_name(&scene.registry)).collect()
}

/// Returns the concatenated text IR for every project file in the scene.
#[doc(alias = "dumpProjectText")]
pub fn dump_project_text(scene: &mut Scene) -> String {
    let files = scene.get_files();
    let mut output = String::new();
    for file in files {
        output.push_str(&arkanalyzer_core::save::dump_file_to_ir(scene, &file));
    }
    output
}

/// Returns the CFG DOT graph for every project file in the scene.
#[doc(alias = "dumpProjectDot")]
pub fn dump_project_dot(scene: &mut Scene) -> String {
    let mut output = String::new();
    for file in scene.get_files() {
        output.push_str(&arkanalyzer_core::save::dump_file_to_dot(scene, &file));
    }
    output
}

/// Builds a scene, returning an error when the project path is missing.
pub fn try_build_scene_from_project_dir(scene: &mut Scene, config: &crate::api::config::SceneConfig) -> crate::error::Result<()> {
    scene.try_build_scene_from_project_dir(config)
}

/// Loads a scene config from JSON and validates the project directory.
pub fn load_scene_config(config_path: &str) -> crate::error::Result<crate::api::config::SceneConfig> {
    let mut config = crate::api::config::SceneConfig::new(None);
    config.try_build_from_json(config_path)?;
    Ok(config)
}
