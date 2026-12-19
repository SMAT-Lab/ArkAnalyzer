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

//! Output format selection and project dumps.

use arkanalyzer_core::model::ark_file::ArkFile;
use arkanalyzer_core::scene::Scene;

use crate::error::Result;

pub use arkanalyzer_core::save::graph_printer::{dump_file_dep_graph_dot, dump_module_dep_graph_dot};
pub use arkanalyzer_core::save::snapshot::{
    dump_call_graph_snapshot, dump_call_graph_snapshot_binary, dump_class_snapshot, dump_class_snapshot_binary, dump_file_snapshot, dump_file_snapshot_binary, dump_method_snapshot,
    dump_method_snapshot_binary, dump_module_snapshot, dump_module_snapshot_binary, dump_namespace_snapshot, dump_namespace_snapshot_binary, dump_pta_snapshot, dump_pta_snapshot_binary,
    dump_scene_snapshot, dump_scene_snapshot_binary, dump_scene_snapshot_filtered, dump_scene_snapshot_filtered_binary, scene_snapshot_delta_binary, scene_snapshot_delta_value,
};
pub use arkanalyzer_core::save::source_printer::{dump_file_to_source, dump_project_source};
pub use arkanalyzer_core::save::view_tree_printer::{dump_view_tree_to_dot, dump_view_tree_to_json};

/// IR dump format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DumpFormat {
    /// Human-readable ArkIR text.
    Text,
    /// Graphviz DOT for CFG output.
    Dot,
    /// JSON model output.
    Json,
}

/// Dumps one file in the requested format.
#[doc(alias = "dumpFile")]
pub fn dump_file(scene: &mut Scene, file: &ArkFile, format: DumpFormat) -> Result<String> {
    match format {
        DumpFormat::Text => Ok(arkanalyzer_core::save::dump_file_to_ir(scene, file)),
        DumpFormat::Dot => Ok(arkanalyzer_core::save::dump_file_to_dot(scene, file)),
        DumpFormat::Json => Ok(arkanalyzer_core::save::json::dump_file_to_json(scene, file)),
    }
}

/// Dumps one file from a read-only scene (the string type id is precomputed for parallel callers).
#[doc(alias = "dumpFileWith")]
pub fn dump_file_with(scene: &Scene, file: &ArkFile, format: DumpFormat, string_type_id: u32) -> Result<String> {
    match format {
        DumpFormat::Text => Ok(arkanalyzer_core::save::dump_file_to_ir_with(scene, file, string_type_id)),
        DumpFormat::Dot => Ok(arkanalyzer_core::save::dump_file_to_dot_with(scene, file, string_type_id)),
        DumpFormat::Json => Ok(arkanalyzer_core::save::json::dump_file_to_json_with(scene, file, string_type_id)),
    }
}

/// Dumps every project file in the requested format.
#[doc(alias = "dumpProject")]
pub fn dump_project(scene: &mut Scene, format: DumpFormat) -> Result<String> {
    match format {
        DumpFormat::Text => Ok(crate::api::scene::dump_project_text(scene)),
        DumpFormat::Dot => Ok(crate::api::scene::dump_project_dot(scene)),
        DumpFormat::Json => Ok(arkanalyzer_core::save::json::dump_scene_to_json(scene)),
    }
}

/// Returns the source positions of every statement in a file, keyed by method.
pub fn file_stmt_positions(scene: &Scene, file_sig_id: i32) -> Vec<arkanalyzer_core::save::json::StmtPositionEntry> {
    arkanalyzer_core::save::json::file_stmt_positions(scene, file_sig_id)
}

/// Returns the initializer statements of a field in a JSON body shape.
pub fn field_initializer_json(scene: &mut Scene, field_sig_id: i32) -> Option<String> {
    arkanalyzer_core::save::json::field_initializer_json(scene, field_sig_id)
}

/// Serialises a method signature in the JsonPrinter DTO shape.
pub fn method_signature_json(scene: &Scene, id: i32, temp_id: Option<u32>) -> String {
    arkanalyzer_core::save::json::method_signature_json(scene, id, temp_id)
}

/// Serialises the JSDoc metadata of a file (namespaces, classes, methods).
pub fn file_jsdoc_json(scene: &Scene, file_sig_id: i32) -> String {
    arkanalyzer_core::save::json::file_jsdoc_json(scene, file_sig_id)
}
