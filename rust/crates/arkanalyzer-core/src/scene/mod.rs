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

pub mod memory_objects;

mod ast;
mod build;
mod closures;
mod constructors;
mod indexes;
mod memory;
mod modules;
mod mutation;
mod parallel;
mod queries;
mod reports;

pub use ast::FileAst;
pub use indexes::NameIds;

use crate::base::ir::{IrArena, StmtId};
use crate::config::SceneOptions;
use crate::dfx::statistics::STAGE_INFER_TYPES;
use crate::dfx::statistics::StageStatistics;
use crate::graph::cfg::Cfg;
use crate::registry::Registry;

pub use memory::IrReleaseStats;
pub use reports::{BudgetOutcome, ModuleBuildOptions, ModuleBuildReport, ModuleBuildStats, ParseDiagnosticRecord, SceneBuildReport};

pub struct Scene {
    pub registry: Registry,
    pub ir_arena: IrArena,
    pub cfgs: Vec<Cfg>,
    pub project_name: String,
    pub real_project_dir: String,
    pub options: SceneOptions,
    /// Retained per-file ASTs: populated when SceneOptions::save_ast_by_default is on or via set_ast.
    asts: std::collections::HashMap<i32, Box<FileAst>>,
    pub include_dirs: Vec<String>,
    pub built_file_order: Vec<i32>,
    pub module_path2name_map: indexmap::IndexMap<String, String>,
    pub overrides: indexmap::IndexMap<String, String>,
    pub es_version: String,
    pub tolerant_parse: bool,
    pub parse_diagnostics: Vec<ParseDiagnosticRecord>,
    pub modules: Vec<crate::model::ark_module::ArkModule>,
    pub module_path_to_id: std::collections::HashMap<String, i32>,
    pub module_dep_graph: Option<crate::graph::module_dep_graph::ModuleDepGraph>,
    pub unhandled_file_paths: Vec<String>,
    pub syntax_error_file_paths: Vec<String>,
    pub statistics: StageStatistics,
    pub class_name_index: std::collections::HashMap<Box<str>, NameIds<crate::base::ids::ClassId>>,
    pub anonymous_class_names: Vec<crate::base::ids::ClassId>,
    /// First anonymous class id per "Name$" prefix (and deeper nested prefixes), parallel to the list above.
    pub anonymous_class_prefix_index: std::collections::HashMap<String, crate::base::ids::ClassId>,
    pub method_name_index: std::collections::HashMap<Box<str>, NameIds<crate::base::ids::MethodId>>,
    /// First local value id per name, rebuilt before inference for ArrayRef index lookups.
    pub local_name_index: std::collections::HashMap<String, u32>,
    /// Declaring class of the method currently being inferred (for invoke fallbacks).
    pub current_inference_class: i32,
    pub type_alias_index: std::collections::HashMap<String, crate::base::ids::TypeId>,
    /// Alias name -> alias type id per declaring file (file-scoped type reference lookup).
    pub file_type_alias_index: std::collections::HashMap<i32, std::collections::HashMap<String, u32>>,
    /// Namespace-qualified alias name (e.g. "NS.Alias") -> alias type id.
    pub qualified_type_alias_index: std::collections::HashMap<String, u32>,
    /// Leading comments attached to the first statement lowered for a source declaration.
    /// Populated only when `SceneOptions::enable_leading_comments` is on.
    pub stmt_leading_comments: std::collections::HashMap<u32, Vec<crate::model::ark_metadata::CommentItem>>,
    /// Whether `infer_types` has run; source printing mirrors mainline's pre-inference types.
    pub types_inferred: bool,
    /// CFG slots whose contents were released. The slots stay so other CFG ids do not shift.
    released_cfg_slots: usize,
    /// Contiguous statement pool that sealed CFG blocks point into (`seal_cfg_block_stmts`).
    pub(crate) cfg_stmt_pool: Box<[StmtId]>,
    cfg_stmt_pool_sealed: bool,
    /// Incremented whenever release compaction renumbers arena values and statements.
    ir_compaction_epoch: u64,
    /// First class id not yet appended to `class_name_index`.
    class_name_index_until: usize,
    /// First method id not yet appended to `method_name_index`.
    method_name_index_until: usize,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    pub fn new() -> Self {
        Self {
            registry: Registry::new(),
            ir_arena: IrArena::new(),
            cfgs: Vec::new(),
            project_name: String::new(),
            real_project_dir: String::new(),
            options: SceneOptions::default(),
            asts: std::collections::HashMap::new(),
            include_dirs: Vec::new(),
            built_file_order: Vec::new(),
            module_path2name_map: indexmap::IndexMap::new(),
            overrides: indexmap::IndexMap::new(),
            es_version: "ES2021".to_string(),
            tolerant_parse: false,
            parse_diagnostics: Vec::new(),
            modules: Vec::new(),
            module_path_to_id: std::collections::HashMap::new(),
            module_dep_graph: None,
            unhandled_file_paths: Vec::new(),
            syntax_error_file_paths: Vec::new(),
            statistics: StageStatistics::new(false),
            class_name_index: std::collections::HashMap::new(),
            anonymous_class_names: Vec::new(),
            anonymous_class_prefix_index: std::collections::HashMap::new(),
            method_name_index: std::collections::HashMap::new(),
            local_name_index: std::collections::HashMap::new(),
            current_inference_class: -1,
            type_alias_index: std::collections::HashMap::new(),
            file_type_alias_index: std::collections::HashMap::new(),
            qualified_type_alias_index: std::collections::HashMap::new(),
            stmt_leading_comments: std::collections::HashMap::new(),
            types_inferred: false,
            released_cfg_slots: 0,
            cfg_stmt_pool: Box::new([]),
            cfg_stmt_pool_sealed: false,
            ir_compaction_epoch: 0,
            class_name_index_until: 0,
            method_name_index_until: 0,
        }
    }

    /// Copies every owned block statement list into one contiguous scene-owned pool.
    ///
    /// Called once after the build and again (as a no-op) before inference. The boxed pool is
    /// never reallocated, so the block slices into it stay valid while the scene lives.
    pub(crate) fn seal_cfg_block_stmts(&mut self) {
        if self.cfg_stmt_pool_sealed {
            return;
        }
        self.cfg_stmt_pool_sealed = true;
        let total: usize = self.cfgs.iter().flat_map(|cfg| cfg.blocks.iter()).map(|block| block.stmts.len()).sum();
        let mut pool: Vec<StmtId> = Vec::with_capacity(total);
        for cfg in &self.cfgs {
            copy_owned_block_stmts(cfg, &mut pool);
        }
        debug_assert_eq!(pool.len(), total);
        let pool = pool.into_boxed_slice();
        let base = pool.as_ptr();
        let mut offset = 0usize;
        for cfg in &mut self.cfgs {
            seal_cfg_blocks(cfg, base, &mut offset);
        }
        debug_assert_eq!(offset, total);
        self.cfg_stmt_pool = pool;
    }

    /// Rebuilds the sealed block slice pool from the live CFGs after release compaction.
    /// The old pool keeps stale statement ids and its pre-compaction size, so surviving
    /// blocks are copied into one fresh pool sized to the statements that are still live.
    fn rebuild_cfg_stmt_pool(&mut self) {
        if !self.cfg_stmt_pool_sealed {
            return;
        }
        let total: usize = self.cfgs.iter().flat_map(|cfg| cfg.blocks.iter()).map(|block| block.stmts.len()).sum();
        if total == self.cfg_stmt_pool.len() {
            return;
        }
        let mut pool: Vec<StmtId> = Vec::with_capacity(total);
        for cfg in &self.cfgs {
            for block in &cfg.blocks {
                pool.extend_from_slice(&block.stmts);
            }
        }
        let pool = pool.into_boxed_slice();
        let base = pool.as_ptr();
        let mut offset = 0usize;
        for cfg in &mut self.cfgs {
            for block in &mut cfg.blocks {
                block.stmts.reseal_to(unsafe { base.add(offset) });
                offset += block.stmts.len();
            }
        }
        debug_assert_eq!(offset, total);
        self.cfg_stmt_pool = pool;
    }

    /// Runs the current best-effort type inference pass.
    ///
    /// This is an initial Rust implementation; it is not yet byte-for-byte
    /// equivalent to the TypeScript inference pipeline.
    #[doc(alias = "inferTypes")]
    pub fn infer_types(&mut self, times: u32) {
        self.seal_cfg_block_stmts();
        self.types_inferred = true;
        self.statistics.start_stage(STAGE_INFER_TYPES);
        crate::inference::infer_types(self, times);
        self.local_name_index.clear();
        self.local_name_index.shrink_to_fit();
        self.file_type_alias_index.clear();
        self.file_type_alias_index.shrink_to_fit();
        self.qualified_type_alias_index.clear();
        self.qualified_type_alias_index.shrink_to_fit();
        crate::dfx::statistics::release_free_memory();
        self.statistics.record_signature_stats("post-infer", &self.registry);
        self.statistics.end_stage();
    }
}

fn copy_owned_block_stmts(cfg: &crate::graph::cfg::Cfg, pool: &mut Vec<StmtId>) {
    for block in &cfg.blocks {
        if block.stmts.is_owned() {
            pool.extend_from_slice(&block.stmts);
        }
    }
}

fn seal_cfg_blocks(cfg: &mut crate::graph::cfg::Cfg, base: *const StmtId, offset: &mut usize) {
    for block in &mut cfg.blocks {
        let len = block.stmts.len();
        if block.stmts.is_owned() {
            block.stmts.seal_to(unsafe { base.add(*offset) });
        }
        *offset += len;
    }
}
