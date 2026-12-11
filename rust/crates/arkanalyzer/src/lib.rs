//! # ArkAnalyzer Rust API
//!
//! `arkanalyzer` is the public Rust facade for ArkAnalyzer. It builds a
//! [`Scene`] from an ArkTS/TypeScript project, exposes the resulting model,
//! IR and CFG, and dumps IR text.
//!
//! ## Scope
//!
//! The current Rust path covers project scanning, SDK declaration loading,
//! Scene/model/IR/CFG construction and text IR dumping. Type inference,
//! JSON/DOT output and the optional analysis subsystems are still being
//! migrated. Unsupported operations return errors rather than silently
//! changing semantics.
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

pub use api::cfg::{BasicBlock, Cfg};
pub use api::config::{SceneConfig, SceneOptions, Sdk, build_scene_config_from_project};
pub use api::ir::{IrArena, Stmt, StmtKind, ValueData};
pub use api::model::{ArkBody, ArkClass, ArkField, ArkFile, ArkMethod, ArkNamespace};
pub use api::save::{DumpFormat, dump_file, dump_project};
pub use api::scene::{Scene, dump_project_dot, dump_project_text, file_count, load_scene_config, project_file_names, try_build_scene_from_project_dir};
pub use api::signature::{ClassSignature, FieldSignature, FileSignature, MethodSignature, MethodSubSignature, NamespaceSignature};
pub use api::types::{TypeData, type_to_string};
pub use arkanalyzer_core::base;
pub use arkanalyzer_core::common;
pub use arkanalyzer_core::graph;
pub use arkanalyzer_core::model;
pub use arkanalyzer_core::save;
pub use arkanalyzer_core::save::json::{dump_file_to_json, dump_scene_to_json};
pub use arkanalyzer_core::save::{dump_file_to_dot, dump_file_to_ir};
