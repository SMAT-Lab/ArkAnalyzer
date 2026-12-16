//! # ArkAnalyzer Rust API
//!
//! `arkanalyzer` is the public Rust facade for ArkAnalyzer. It builds a
//! [`Scene`] from an ArkTS/TypeScript project, exposes the resulting model,
//! IR and CFG, and dumps IR text.
//!
//! ## Scope
//!
//! The current Rust path covers project scanning, SDK declaration loading,
//! Scene/model/IR/CFG construction, text IR dumping, call graph construction
//! (class-hierarchy and RTA) and RTA queries. Pointer analysis, VFG, dataflow,
//! SSA and the module system are still being migrated. Unsupported operations
//! return errors rather than silently changing semantics.
//!
//! ## Example
//!
//! ```no_run
//! use arkanalyzer::{Scene, SceneConfig};
//!
//! let mut config = SceneConfig::new(None);
//! config.build_from_project_dir("path/to/project", &[]);
//!
//! let mut scene = Scene::new();
//! scene.build_scene_from_project_dir(&config);
//!
//! for name in arkanalyzer::project_file_names(&scene) {
//!     println!("{name}");
//! }
//! ```
//!
//! See `docs/rust/api-reference.md` in the repository for the full public API
//! reference, and `docs/rust/rust-api.md` for a shorter overview.

#![warn(missing_docs)]

pub mod api;
pub mod error;
pub mod prelude;

pub use error::{ArkError, Result};

pub use api::callgraph::{
    CallEdgeKind, CallGraph, CallGraphNode, CallGraphNodeKind, CallGraphStats, CallSite, RtaEdge, RtaOptions, RtaOutcome, RtaResult, analyze_rta, apply_rta, build_call_graph, build_rta_call_graph,
    call_graph_dot, call_graph_json, call_graph_stats, cha_call_graph, pick_entries, rta_call_graph, rta_call_graph_from_entries, run_rta,
};
pub use api::cfg::{BasicBlock, Cfg};
pub use api::config::{SceneConfig, SceneOptions, Sdk, build_scene_config_from_project};
pub use api::ir::{IrArena, Stmt, StmtKind, ValueData};
pub use api::model::{ArkBody, ArkClass, ArkField, ArkFile, ArkMethod, ArkNamespace};
pub use api::save::{
    DumpFormat, dump_call_graph_snapshot, dump_call_graph_snapshot_binary, dump_class_snapshot, dump_class_snapshot_binary, dump_file, dump_file_dep_graph_dot, dump_file_snapshot,
    dump_file_snapshot_binary, dump_file_to_source, dump_method_snapshot, dump_method_snapshot_binary, dump_module_dep_graph_dot, dump_module_snapshot, dump_module_snapshot_binary,
    dump_namespace_snapshot, dump_namespace_snapshot_binary, dump_project, dump_project_source, dump_pta_snapshot, dump_pta_snapshot_binary, dump_scene_snapshot, dump_scene_snapshot_binary,
    dump_scene_snapshot_filtered, dump_scene_snapshot_filtered_binary, dump_view_tree_to_dot, dump_view_tree_to_json, field_initializer_json, file_jsdoc_json, file_stmt_positions,
    method_signature_json, scene_snapshot_delta_binary, scene_snapshot_delta_value,
};
pub use api::scene::{
    MemoryUsage, ModuleBuildOptions, ModuleBuildStats, Scene, dump_project_dot, dump_project_text, file_count, load_scene_config, memory_usage, project_file_names, statistics_report,
    try_build_scene_from_project_dir,
};
pub use api::signature::{ClassSignature, FieldSignature, FileSignature, MethodSignature, MethodSubSignature, NamespaceSignature};
pub use api::types::{TypeData, type_to_string};
pub use arkanalyzer_core::base;
pub use arkanalyzer_core::common;
pub use arkanalyzer_core::graph;
pub use arkanalyzer_core::model;
pub use arkanalyzer_core::save;
pub use arkanalyzer_core::save::json::{dump_file_to_json, dump_scene_to_json};
pub use arkanalyzer_core::save::{dump_file_to_dot, dump_file_to_ir};
pub use arkanalyzer_core::utils;
pub use arkanalyzer_core::utils::int_map::IntMap;
pub use arkanalyzer_core::utils::logger::{LogLevel, Logger, init_log_level_from_env, log_level, set_log_level};
pub use arkanalyzer_core::utils::packed_sparse_map::PackedSparseMap;
pub use arkanalyzer_core::utils::sparse_bit_vector::SparseBitVector;

/// The ArkTS/TypeScript parser behind the Scene (`parse_with_options`, AST arena, syntax kinds),
/// for consumers that walk the raw AST instead of the Scene/IR this facade builds.
pub use arkanalyzer_parser as parser;
