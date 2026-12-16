//! Points-to data structures and context handling for the pointer analysis.
//!
//! The modules are hand-ported from `src/callgraph/pointerAnalysis/`; the context,
//! classifier and config layers are validated against a trace recorded from the
//! TypeScript implementation.

pub mod config;
pub mod context;
pub mod glue;
pub mod ir_adapter;
pub mod pag;
pub mod pag_builder;
pub mod plugins;
pub mod pointer_analysis;
pub mod pts_ds;
pub mod report;
pub mod stat;
pub mod utils;

pub use config::*;
pub use context::*;
pub use glue::*;
pub use ir_adapter::*;
pub use pag::*;
pub use pag_builder::*;
pub use plugins::*;
pub use pointer_analysis::*;
pub use pts_ds::*;
pub use report::*;
pub use stat::*;
pub use utils::*;
