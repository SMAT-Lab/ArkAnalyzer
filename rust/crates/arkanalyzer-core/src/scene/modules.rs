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

use super::Scene;
use super::reports::BudgetOutcome;
use super::reports::ModuleBuildOptions;
use super::reports::ModuleBuildReport;
use super::reports::ModuleBuildStats;
use super::reports::SceneBuildReport;
use crate::config::SceneConfig;
use crate::dfx::statistics::STAGE_BUILDER_BODIES;
use crate::dfx::statistics::STAGE_BUILDER_FILES;

pub(super) struct StreamingEviction<'a> {
    pub(super) per_module: &'a mut [ModuleBuildReport],
    pub(super) evicted: &'a mut [bool],
    pub(super) budget_evicted: &'a mut usize,
    pub(super) ir_released: &'a mut usize,
}

#[derive(Default)]
pub(super) struct StreamingClassMethodTracker {
    pub(super) class_cursor: usize,
    pub(super) method_cursor: usize,
    pub(super) class_holes: Vec<u32>,
    pub(super) method_holes: Vec<u32>,
}

impl StreamingClassMethodTracker {
    fn new_models(&mut self, scene: &Scene) -> (Vec<u32>, Vec<u32>) {
        let mut classes = Vec::new();
        let class_count = scene.registry.class_sig_canonicalizer.size();
        for id in self.class_cursor..class_count {
            if scene.registry.class_sig_canonicalizer.get_model(id).is_some() {
                classes.push(id as u32);
            } else {
                self.class_holes.push(id as u32);
            }
        }
        self.class_cursor = class_count;
        self.class_holes.retain(|&id| {
            if scene.registry.class_sig_canonicalizer.get_model(id as usize).is_some() {
                classes.push(id);
                false
            } else {
                true
            }
        });
        classes.sort_unstable();
        let mut methods = Vec::new();
        let method_count = scene.registry.method_sig_canonicalizer.size();
        for id in self.method_cursor..method_count {
            if scene.registry.method_sig_canonicalizer.get_model(id).is_some() {
                methods.push(id as u32);
            } else {
                self.method_holes.push(id as u32);
            }
        }
        self.method_cursor = method_count;
        self.method_holes.retain(|&id| {
            if scene.registry.method_sig_canonicalizer.get_model(id as usize).is_some() {
                methods.push(id);
                false
            } else {
                true
            }
        });
        methods.sort_unstable();
        (classes, methods)
    }
}

#[derive(Default)]
pub(super) struct StreamingClosureState {
    pub(super) methods_scanned: usize,
    pub(super) nested_by_outer: std::collections::HashMap<u32, Vec<u32>>,
    pub(super) outer_methods: std::collections::HashSet<u32>,
    pub(super) seen_nested_sig_ids: std::collections::HashSet<u32>,
}

#[derive(Default)]
pub(super) struct StreamingBuildState {
    pub(super) tracker: StreamingClassMethodTracker,
    pub(super) closure: StreamingClosureState,
    pub(super) method_mark: usize,
    pub(super) value_mark: usize,
    pub(super) constructor_method_mark: usize,
    pub(super) trap_mark: usize,
    pub(super) cfg_mark: usize,
    pub(super) ir_epoch: u64,
    pub(super) new_expr_values: Vec<usize>,
    pub(super) unresolved_invokes: Vec<usize>,
    pub(super) constructor_candidates: Vec<(usize, Option<i32>)>,
}

struct StreamingModuleLoop<'a> {
    scene: &'a mut Scene,
    options: &'a ModuleBuildOptions,
    baseline_rss_bytes: u64,
    budget: Option<u64>,
    soft_limit: Option<f64>,
    project_files: &'a [String],
    module_of_file: &'a std::collections::HashMap<String, i32>,
    build_order: &'a [i32],
    per_module: Vec<ModuleBuildReport>,
    evicted: Vec<bool>,
    budget_evicted: usize,
    files_disposed: usize,
    ir_released: usize,
    budget_outcome: BudgetOutcome,
    skipped_modules: usize,
    stopped: bool,
    processed: usize,
    files_built: usize,
    peak_rss_bytes: u64,
    streaming_state: StreamingBuildState,
    module_id: i32,
    module_files_built: usize,
    need_evict_current: bool,
    module_peak_rss_bytes: u64,
    last_rss_bytes: u64,
}

impl<'a> StreamingModuleLoop<'a> {
    fn process_module(&mut self, index: usize) -> Option<ModuleBuildReport> {
        if self.stopped {
            self.skipped_modules += 1;
            return None;
        }
        let module_id = self.build_order[index];
        let module_started = std::time::Instant::now();
        let mut module_peak_rss_bytes = crate::dfx::statistics::current_rss_bytes().unwrap_or(0);
        self.peak_rss_bytes = self.peak_rss_bytes.max(module_peak_rss_bytes);
        let mut module_files: Vec<String> = self.project_files.iter().filter(|file| self.module_of_file.get(*file).copied() == Some(module_id)).cloned().collect();
        module_files.sort();
        let mut module_files_built = 0usize;
        for project_file in &module_files {
            if self.scene.try_build_project_file(project_file).is_err() {
                continue;
            }
            module_files_built += 1;
            self.files_built += 1;
            if let Some(file_id) = self.scene.file_id_for_path(project_file)
                && let Some(module) = self.scene.modules.get_mut(module_id as usize)
            {
                module.add_file(file_id);
                module.set_load_state(crate::model::ark_module::LOAD_STATE_BODIES);
            }
        }
        let module_file_ids: Vec<i32> = self.scene.modules.get(module_id as usize).map(|module| module.get_file_sig_ids().to_vec()).unwrap_or_default();
        self.scene.finish_streaming_module_files(&mut self.streaming_state, &module_file_ids);
        module_peak_rss_bytes = module_peak_rss_bytes.max(crate::dfx::statistics::current_rss_bytes().unwrap_or(0));
        self.module_id = module_id;
        self.module_files_built = module_files_built;
        self.module_peak_rss_bytes = module_peak_rss_bytes;
        let (report, need_evict_current) = self.prepare_module_report(index, module_id, module_files_built, module_started);
        self.need_evict_current = need_evict_current;
        self.per_module[index] = report.clone();
        self.processed = index + 1;
        Some(report)
    }

    fn prepare_module_report(&mut self, index: usize, module_id: i32, module_files_built: usize, module_started: std::time::Instant) -> (ModuleBuildReport, bool) {
        let mut need_evict_current = false;
        let mut usage = self.scene.memory_usage();
        if let (Some(limit), Some(soft)) = (self.budget, self.soft_limit) {
            let mut delta = usage.rss_bytes.saturating_sub(self.baseline_rss_bytes);
            if delta as f64 > soft || delta > limit {
                let mut eviction = StreamingEviction {
                    per_module: &mut self.per_module,
                    evicted: &mut self.evicted,
                    budget_evicted: &mut self.budget_evicted,
                    ir_released: &mut self.ir_released,
                };
                self.scene.evict_streaming_modules_before(&mut eviction, self.baseline_rss_bytes, soft, index);
                usage = self.scene.memory_usage();
            }
            let rss = usage.rss_bytes;
            self.peak_rss_bytes = self.peak_rss_bytes.max(rss);
            self.module_peak_rss_bytes = self.module_peak_rss_bytes.max(rss);
            delta = rss.saturating_sub(self.baseline_rss_bytes);
            need_evict_current = module_files_built > 0 && (delta as f64 > soft || delta > limit);
        }
        let rss = usage.rss_bytes;
        self.last_rss_bytes = rss;
        self.peak_rss_bytes = self.peak_rss_bytes.max(rss);
        self.module_peak_rss_bytes = self.module_peak_rss_bytes.max(rss);
        let projected = self.budget_evicted + usize::from(need_evict_current);
        let report_outcome = if self.budget.is_some() && projected > 0 {
            BudgetOutcome::Evicted(projected)
        } else {
            BudgetOutcome::Within
        };
        let report = ModuleBuildReport {
            module_id,
            module_name: self.scene.get_module(module_id).map(|module| module.get_module_name().to_string()).unwrap_or_default(),
            files_built: module_files_built,
            files_disposed: 0,
            ir_released: 0,
            values: usage.values,
            stmts: usage.stmts,
            cfgs: usage.cfgs,
            models: usage.models,
            rss_bytes: rss,
            budget_outcome: report_outcome,
            elapsed_ms: module_started.elapsed().as_secs_f64() * 1000.0,
            peak_rss_bytes: self.module_peak_rss_bytes,
        };
        (report, need_evict_current)
    }

    fn finalize_module(&mut self, index: usize) {
        if self.options.dispose_modules {
            self.dispose_module(index);
            return;
        }
        if self.need_evict_current {
            self.release_module_ir(index);
        } else if self.budget.is_some() {
            self.update_module_budget(index);
        }
    }

    fn dispose_module(&mut self, index: usize) {
        let module_id = self.module_id;
        let released = self.scene.dispose_module(module_id);
        self.files_disposed += released;
        self.per_module[index].files_disposed = released;
        self.evicted[index] = true;
        let rss = self.scene.memory_usage().rss_bytes;
        self.peak_rss_bytes = self.peak_rss_bytes.max(rss);
        self.module_peak_rss_bytes = self.module_peak_rss_bytes.max(rss);
        self.per_module[index].peak_rss_bytes = self.module_peak_rss_bytes;
        let delta = rss.saturating_sub(self.baseline_rss_bytes);
        if let Some(limit) = self.budget {
            if delta > limit {
                self.per_module[index].budget_outcome = BudgetOutcome::Exceeded;
                self.budget_outcome = BudgetOutcome::Exceeded;
                self.stopped = true;
            } else if self.need_evict_current || self.budget_evicted > 0 {
                self.budget_evicted += usize::from(self.need_evict_current);
                let outcome = BudgetOutcome::Evicted(self.budget_evicted);
                self.per_module[index].budget_outcome = outcome;
                self.budget_outcome = outcome;
            }
        }
    }

    fn release_module_ir(&mut self, index: usize) {
        let module_id = self.module_id;
        self.scene.release_module_ir(module_id);
        self.evicted[index] = true;
        self.budget_evicted += 1;
        self.ir_released += self.module_files_built;
        self.per_module[index].ir_released = self.module_files_built;
        let rss = self.scene.memory_usage().rss_bytes;
        self.peak_rss_bytes = self.peak_rss_bytes.max(rss);
        self.module_peak_rss_bytes = self.module_peak_rss_bytes.max(rss);
        self.per_module[index].peak_rss_bytes = self.module_peak_rss_bytes;
        let delta = rss.saturating_sub(self.baseline_rss_bytes);
        if let Some(limit) = self.budget {
            if delta > limit {
                self.per_module[index].budget_outcome = BudgetOutcome::Exceeded;
                self.budget_outcome = BudgetOutcome::Exceeded;
                self.stopped = true;
            } else {
                let outcome = BudgetOutcome::Evicted(self.budget_evicted);
                self.per_module[index].budget_outcome = outcome;
                self.budget_outcome = outcome;
            }
        }
    }

    fn update_module_budget(&mut self, index: usize) {
        let limit = self.budget.expect("budget exists");
        let rss = self.last_rss_bytes;
        self.module_peak_rss_bytes = self.module_peak_rss_bytes.max(rss);
        self.per_module[index].peak_rss_bytes = self.module_peak_rss_bytes;
        let delta = rss.saturating_sub(self.baseline_rss_bytes);
        if delta > limit {
            self.per_module[index].budget_outcome = BudgetOutcome::Exceeded;
            self.budget_outcome = BudgetOutcome::Exceeded;
            self.stopped = true;
        } else if self.budget_evicted > 0 {
            let outcome = BudgetOutcome::Evicted(self.budget_evicted);
            self.per_module[index].budget_outcome = outcome;
            self.budget_outcome = outcome;
        }
    }
}

impl Scene {
    pub fn register_module(&mut self, module: crate::model::ark_module::ArkModule) -> i32 {
        let module_path = module.get_module_path().to_string();
        if let Some(&existing) = self.module_path_to_id.get(&module_path) {
            if let Some(slot) = self.modules.iter_mut().find(|candidate| candidate.get_module_path() == module_path) {
                *slot = module;
            }
            return existing;
        }
        let module_id = self.modules.len() as i32;
        self.module_path_to_id.insert(module_path, module_id);
        self.modules.push(module);
        module_id
    }

    #[doc(alias = "getModule")]
    pub fn get_module(&self, module_id: i32) -> Option<&crate::model::ark_module::ArkModule> {
        if module_id < 0 {
            return None;
        }
        self.modules.get(module_id as usize)
    }

    #[doc(alias = "getModuleMut")]
    pub fn get_module_mut(&mut self, module_id: i32) -> Option<&mut crate::model::ark_module::ArkModule> {
        if module_id < 0 {
            return None;
        }
        self.modules.get_mut(module_id as usize)
    }

    #[doc(alias = "getModuleCount")]
    pub fn get_module_count(&self) -> usize {
        self.modules.len()
    }

    #[doc(alias = "getModuleIdByPath")]
    pub fn get_module_id_by_path(&self, module_path: &str) -> Option<i32> {
        self.module_path_to_id.get(module_path).copied()
    }

    #[doc(alias = "getModuleByPath")]
    pub fn get_module_by_path(&self, module_path: &str) -> Option<&crate::model::ark_module::ArkModule> {
        self.get_module_id_by_path(module_path).and_then(|module_id| self.get_module(module_id))
    }

    #[doc(alias = "buildModuleDepGraph")]
    pub fn build_module_dep_graph(&mut self) -> &crate::graph::module_dep_graph::ModuleDepGraph {
        let mut graph = crate::graph::module_dep_graph::ModuleDepGraph::new();
        for (index, module) in self.modules.iter().enumerate() {
            graph.add_module(index as i32, module.clone());
        }
        crate::module_builder::link_module_dependencies(&mut graph);
        self.module_dep_graph = Some(graph);
        self.module_dep_graph.as_ref().expect("module dependency graph")
    }

    #[doc(alias = "getModuleDepGraph")]
    pub fn get_module_dep_graph(&self) -> Option<&crate::graph::module_dep_graph::ModuleDepGraph> {
        self.module_dep_graph.as_ref()
    }

    pub fn module_topo_order(&self) -> Option<Vec<i32>> {
        self.module_dep_graph.as_ref().and_then(|graph| graph.get_topo_order())
    }

    pub fn module_build_order(&self) -> Vec<i32> {
        match self.module_topo_order() {
            Some(mut order) => {
                order.reverse();
                order
            }
            None => (0..self.modules.len() as i32).collect(),
        }
    }

    pub fn assign_files_to_modules(&mut self) -> usize {
        let files = self.get_files();
        let mut assigned = 0;
        for file in files {
            let file_path = file.get_absolute_file_path().to_string();
            let Some(module_id) = owner_module_for_file(&self.modules, &file_path) else {
                continue;
            };
            let Some(module) = self.modules.get_mut(module_id as usize) else {
                continue;
            };
            module.add_file(file.get_file_sig_id());
            module.set_load_state(crate::model::ark_module::LOAD_STATE_BODIES);
            assigned += 1;
        }
        assigned
    }

    /// Removes a module's live files, classes, methods and fields, archives their lightweight
    /// bindings, then releases the IR and CFG storage that belonged to them.
    ///
    /// Archived bindings keep signatures, exports, imports, heritage and method indexes
    /// addressable by id (and through the registry), so later modules can still resolve
    /// imports, virtual dispatch and types from a disposed dependency. Archived models carry no
    /// IR, source text, line table, positions or comment metadata. Live listings
    /// (`get_files`, `get_classes`, `get_methods`, `memory_usage`) exclude them; only
    /// `get_file`/`get_class`/`get_method` by id and `get_archived_classes` see them.
    /// Returns the number of files archived; calling it again returns zero.
    pub fn dispose_module(&mut self, module_id: i32) -> usize {
        let Some(scope) = self.collect_module_ir_scope(module_id) else {
            return 0;
        };
        let cleared = self.release_module_ir_scope(&scope);
        let released = self.remove_module_models(module_id, &scope);
        let compacted = self.compact_released_ir_with(false);
        let retired_temp = self.retire_released_temp_signatures();
        if released > 0 || cleared.cfgs > 0 || cleared.methods > 0 || compacted.values > 0 || compacted.stmts > 0 {
            self.rebuild_class_name_index();
            self.rebuild_method_name_index();
        }
        if released > 0 || compacted.values > 0 || compacted.stmts > 0 || retired_temp > 0 {
            crate::dfx::statistics::release_free_memory();
        }
        released
    }

    /// Disposes every module, archives the lightweight bindings and compacts the released IR
    /// once after all live models are gone.
    pub fn dispose_all_modules(&mut self) -> usize {
        let module_ids: Vec<i32> = (0..self.modules.len() as i32).collect();
        let mut released = 0;
        for module_id in module_ids {
            let Some(scope) = self.collect_module_ir_scope(module_id) else {
                continue;
            };
            self.release_module_ir_scope(&scope);
            released += self.remove_module_models(module_id, &scope);
        }
        self.compact_released_ir();
        self.retire_released_temp_signatures();
        self.rebuild_class_name_index();
        self.rebuild_method_name_index();
        self.compact_occupied_memory();
        crate::dfx::statistics::release_free_memory();
        released
    }

    fn build_module_files(&mut self, module_id: i32, module_files: &[String], stats: &mut [ModuleBuildStats]) {
        for project_file in module_files {
            if self.try_build_project_file(project_file).is_err() {
                continue;
            }
            if let Some(entry) = stats.iter_mut().find(|entry| entry.module_id == module_id) {
                entry.files_built += 1;
            }
            let file_id = self
                .get_files()
                .iter()
                .find(|file| file.get_absolute_file_path() == project_file.as_str())
                .map(|file| file.get_file_sig_id());
            if let Some(file_id) = file_id
                && let Some(module) = self.modules.get_mut(module_id as usize)
            {
                module.add_file(file_id);
                module.set_load_state(crate::model::ark_module::LOAD_STATE_BODIES);
            }
        }
    }

    #[doc(alias = "buildSceneByModule")]
    pub fn build_scene_by_module(&mut self, config: &SceneConfig, options: &ModuleBuildOptions) -> Vec<ModuleBuildStats> {
        self.build_scene_sdk_only(config);
        self.tolerant_parse = true;
        self.statistics.start_stage(STAGE_BUILDER_FILES);
        self.pre_register_components(config);
        self.prepare_modules(&config.target_project_directory);
        let project_files: Vec<String> = config.get_project_files().to_vec();
        let module_of_file: std::collections::HashMap<String, i32> = project_files.iter().map(|file| (file.clone(), self.module_id_for_path(file).unwrap_or(-1))).collect();
        let build_order: Vec<i32> = self.module_build_order();
        let mut stats: Vec<ModuleBuildStats> = build_order
            .iter()
            .map(|&module_id| ModuleBuildStats {
                module_id,
                module_name: self.get_module(module_id).map(|module| module.get_module_name().to_string()).unwrap_or_default(),
                files_built: 0,
                files_disposed: 0,
            })
            .collect();
        for project_file in project_files.iter() {
            let module_id = module_of_file.get(project_file).copied().unwrap_or(-1);
            if module_id >= 0 {
                continue;
            }
            let _ = self.try_build_project_file(project_file);
        }
        for module_id in build_order {
            let mut module_files: Vec<String> = project_files.iter().filter(|file| module_of_file.get(*file).copied() == Some(module_id)).cloned().collect();
            module_files.sort();
            self.build_module_files(module_id, &module_files, &mut stats);
        }
        self.statistics.end_stage();
        self.statistics.start_stage(STAGE_BUILDER_BODIES);
        self.lower_closures();
        self.update_or_add_default_constructors();
        self.attach_body_traps();
        for cfg in &mut self.cfgs {
            cfg.block_remap.clear();
            cfg.block_remap.shrink_to_fit();
            cfg.for_of_spliced.clear();
            cfg.for_of_spliced.shrink_to_fit();
            cfg.blocks.shrink_to_fit();
            cfg.block_order.shrink_to_fit();
        }
        self.ir_arena.stmts.shrink_to_fit();
        self.ir_arena.finalize_operand_positions();
        self.cfgs.shrink_to_fit();
        self.rebuild_class_name_index();
        self.rebuild_method_name_index();
        crate::inference::resolve_export_aliases(self);
        crate::inference::resolve_unclear_constructors(self);
        crate::inference::resolve_alias_new_exprs(self);
        crate::inference::hydrate_invoke_signatures(self);
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.values.reserve_exact((self.ir_arena.values.len() / 8).max(1024));
        self.statistics.record_signature_stats("post-build", &self.registry);
        self.statistics.end_stage();
        self.statistics.end_stage();
        if options.dispose_modules {
            for entry in stats.iter_mut() {
                entry.files_disposed = self.dispose_module_records(entry.module_id);
            }
            self.compact_released_ir();
            self.retire_released_temp_signatures();
            self.rebuild_class_name_index();
            self.rebuild_method_name_index();
            self.compact_occupied_memory();
        }
        stats
    }

    #[doc(alias = "buildSceneStreaming")]
    pub fn build_scene_streaming<F>(&mut self, config: &SceneConfig, options: &ModuleBuildOptions, mut on_module: F) -> SceneBuildReport
    where
        F: FnMut(&Scene, &ModuleBuildReport),
    {
        let baseline_rss_bytes = crate::dfx::statistics::current_rss_bytes().unwrap_or(0);
        let build_started = std::time::Instant::now();
        let budget = options.memory_budget_bytes;
        let evict_at = if options.evict_at.is_finite() && options.evict_at > 0.0 { options.evict_at.min(1.0) } else { 0.8 };
        let soft_limit = budget.map(|limit| limit as f64 * evict_at as f64);
        let mut peak_rss_bytes = baseline_rss_bytes;
        self.build_scene_sdk_only(config);
        self.tolerant_parse = true;
        self.statistics.start_stage(STAGE_BUILDER_FILES);
        self.pre_register_components(config);
        self.prepare_modules(&config.target_project_directory);
        let project_files: Vec<String> = config.get_project_files().to_vec();
        let module_of_file: std::collections::HashMap<String, i32> = project_files.iter().map(|file| (file.clone(), self.module_id_for_path(file).unwrap_or(-1))).collect();
        let build_order: Vec<i32> = self.module_build_order();
        let per_module = self.initial_streaming_module_reports(&build_order);
        let (files_built, unowned_file_ids) = self.build_streaming_unowned_files(&project_files, &module_of_file);
        let mut initial_file_ids: Vec<i32> = self.get_sdk_files().iter().map(|file| file.get_file_sig_id()).collect();
        initial_file_ids.extend(unowned_file_ids);
        let mut streaming_state = StreamingBuildState::default();
        self.finish_streaming_module_files(&mut streaming_state, &initial_file_ids);
        peak_rss_bytes = peak_rss_bytes.max(self.memory_usage().rss_bytes);
        let mut context = StreamingModuleLoop {
            scene: self,
            options,
            baseline_rss_bytes,
            budget,
            soft_limit,
            project_files: &project_files,
            module_of_file: &module_of_file,
            build_order: &build_order,
            per_module,
            evicted: vec![false; build_order.len()],
            budget_evicted: 0,
            files_disposed: 0,
            ir_released: 0,
            budget_outcome: BudgetOutcome::Within,
            skipped_modules: 0,
            stopped: false,
            processed: 0,
            files_built,
            peak_rss_bytes,
            streaming_state,
            module_id: 0,
            module_files_built: 0,
            need_evict_current: false,
            module_peak_rss_bytes: 0,
            last_rss_bytes: 0,
        };
        for index in 0..build_order.len() {
            if let Some(report) = context.process_module(index) {
                on_module(context.scene, &report);
                context.finalize_module(index);
            }
        }
        let StreamingModuleLoop {
            per_module,
            skipped_modules,
            files_built,
            files_disposed,
            ir_released,
            budget_outcome,
            processed,
            peak_rss_bytes,
            ..
        } = context;
        let mut per_module = per_module;
        per_module.truncate(processed);
        self.statistics.end_stage();
        self.statistics.start_stage(STAGE_BUILDER_BODIES);
        self.statistics.record_signature_stats("post-build", &self.registry);
        self.statistics.end_stage();
        self.statistics.end_stage();
        let live = self.memory_usage();
        let peak_rss_bytes = peak_rss_bytes.max(live.rss_bytes);
        SceneBuildReport {
            modules: processed,
            skipped_modules,
            files_built,
            files_disposed,
            ir_released,
            baseline_rss_bytes,
            peak_rss_bytes,
            budget_bytes: budget,
            budget_outcome,
            per_module,
            elapsed_ms: build_started.elapsed().as_secs_f64() * 1000.0,
            live,
        }
    }

    fn initial_streaming_module_reports(&self, build_order: &[i32]) -> Vec<ModuleBuildReport> {
        build_order
            .iter()
            .map(|&module_id| ModuleBuildReport {
                module_id,
                module_name: self.get_module(module_id).map(|module| module.get_module_name().to_string()).unwrap_or_default(),
                ..ModuleBuildReport::default()
            })
            .collect()
    }

    fn build_streaming_unowned_files(&mut self, project_files: &[String], module_of_file: &std::collections::HashMap<String, i32>) -> (usize, Vec<i32>) {
        let mut files_built = 0usize;
        let mut unowned_file_ids: Vec<i32> = Vec::new();
        for project_file in project_files.iter() {
            let module_id = module_of_file.get(project_file).copied().unwrap_or(-1);
            if module_id >= 0 {
                continue;
            }
            if self.try_build_project_file(project_file).is_ok() {
                files_built += 1;
            }
            if let Some(file_id) = self.file_id_for_path(project_file) {
                unowned_file_ids.push(file_id);
            }
        }
        (files_built, unowned_file_ids)
    }

    fn evict_streaming_modules_before(&mut self, eviction: &mut StreamingEviction<'_>, baseline_rss_bytes: u64, soft_limit: f64, upto: usize) {
        for candidate in 0..upto {
            if eviction.evicted[candidate] || eviction.per_module[candidate].files_built == 0 {
                continue;
            }
            if self.memory_usage().rss_bytes.saturating_sub(baseline_rss_bytes) as f64 <= soft_limit {
                break;
            }
            let module_id = eviction.per_module[candidate].module_id;
            self.release_module_ir(module_id);
            eviction.evicted[candidate] = true;
            let files = eviction.per_module[candidate].files_built;
            eviction.per_module[candidate].ir_released = files;
            *eviction.ir_released += files;
            *eviction.budget_evicted += 1;
            eviction.per_module[candidate].budget_outcome = BudgetOutcome::Evicted(*eviction.budget_evicted);
        }
    }

    fn file_id_for_path(&self, path: &str) -> Option<i32> {
        let start = self.registry.first_project_file_sig_id();
        let start = if start < 0 { 0 } else { start };
        let end = self.registry.file_sig_canonicalizer.size() as i32;
        (start..end).find(|&id| {
            self.registry
                .file_sig_canonicalizer
                .get_live_model(id as usize)
                .is_some_and(|file| file.get_absolute_file_path() == path)
        })
    }

    fn class_declaring_file(&self, id: u32) -> Option<i32> {
        self.registry.class_sig_canonicalizer.get_model(id as usize).map(|class| class.get_declaring_file_id())
    }

    fn method_declaring_file(&self, id: u32) -> Option<i32> {
        let method = self.registry.method_sig_canonicalizer.get_model(id as usize)?;
        let declaring_class = method.get_declaring_class_id();
        let mut file_id = if declaring_class >= 0 {
            self.registry.class_sig_canonicalizer.get_model(declaring_class as usize).map(|class| class.get_declaring_file_id())
        } else {
            None
        };
        if file_id.is_none() {
            file_id = self.registry.method_sig_canonicalizer.get_ref(id as usize).and_then(|signature| {
                self.registry
                    .class_sig_canonicalizer
                    .get_ref(signature.declaring_class_sig_id.max(0) as usize)
                    .map(|class| class.declaring_file_sig_id)
            });
        }
        file_id
    }

    fn finish_streaming_module_files(&mut self, state: &mut StreamingBuildState, file_ids: &[i32]) {
        if state.ir_epoch != self.ir_compaction_epoch {
            state.ir_epoch = self.ir_compaction_epoch;
            state.value_mark = 0;
            state.constructor_method_mark = 0;
            state.new_expr_values.clear();
            state.unresolved_invokes.clear();
            state.constructor_candidates.clear();
        }
        let wanted: std::collections::HashSet<i32> = file_ids.iter().copied().collect();
        let (new_classes, new_methods) = state.tracker.new_models(self);
        let classes: Vec<u32> = new_classes
            .into_iter()
            .filter(|&id| self.class_declaring_file(id).is_some_and(|file_id| wanted.contains(&file_id)))
            .collect();
        let methods: Vec<u32> = new_methods
            .into_iter()
            .filter(|&id| self.method_declaring_file(id).is_some_and(|file_id| wanted.contains(&file_id)))
            .collect();

        self.lower_closures_streaming(state, &methods);
        self.update_or_add_default_constructors_for(&classes);
        self.attach_body_traps_from(state.trap_mark);
        if state.cfg_mark < self.cfgs.len() {
            for cfg in &mut self.cfgs[state.cfg_mark..] {
                cfg.block_remap.clear();
                cfg.block_remap.shrink_to_fit();
                cfg.for_of_spliced.clear();
                cfg.for_of_spliced.shrink_to_fit();
                cfg.blocks.shrink_to_fit();
                cfg.block_order.shrink_to_fit();
            }
        }
        self.ir_arena.stmts.shrink_to_fit();
        self.ir_arena.finalize_operand_positions();
        self.cfgs.shrink_to_fit();

        let (late_classes, late_methods) = state.tracker.new_models(self);
        let class_late = late_classes.iter().any(|&id| (id as usize) < self.class_name_index_until);
        let method_late = late_methods.iter().any(|&id| (id as usize) < self.method_name_index_until);
        self.ensure_class_name_index(class_late);
        self.ensure_method_name_index(method_late);

        crate::inference::resolve_export_aliases(self);
        crate::inference::resolve_unclear_constructors_streaming(self, &mut state.constructor_candidates, state.value_mark, state.constructor_method_mark);
        state.constructor_method_mark = self.registry.method_sig_canonicalizer.size();
        crate::inference::resolve_alias_new_exprs_streaming(self, &mut state.new_expr_values, state.value_mark);
        crate::inference::hydrate_invoke_signatures_streaming(self, &mut state.unresolved_invokes, state.value_mark);
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.values.reserve_exact((self.ir_arena.values.len() / 8).max(1024));
        state.trap_mark = self.registry.method_sig_canonicalizer.size();
        state.cfg_mark = self.cfgs.len();
        state.method_mark = self.registry.method_sig_canonicalizer.size();
        state.value_mark = self.ir_arena.values.len();
    }

    pub fn prepare_modules(&mut self, project_dir: &str) {
        if self.modules.is_empty() {
            let root = if self.real_project_dir.is_empty() { project_dir } else { self.real_project_dir.as_str() };
            for module in crate::module_builder::discover_project_modules(std::path::Path::new(root)) {
                self.register_module(module);
            }
        }
        self.build_module_dep_graph();
    }

    pub fn module_id_for_path(&self, file_path: &str) -> Option<i32> {
        let mut owner: Option<i32> = None;
        let mut owner_len = 0;
        for (index, module) in self.modules.iter().enumerate() {
            let module_path = module.get_module_path();
            let is_prefix = file_path == module_path || file_path.starts_with(&format!("{module_path}/"));
            if is_prefix && module_path.len() >= owner_len {
                owner = Some(index as i32);
                owner_len = module_path.len();
            }
        }
        owner
    }
}

fn owner_module_for_file(modules: &[crate::model::ark_module::ArkModule], file_path: &str) -> Option<i32> {
    let mut owner: Option<i32> = None;
    let mut owner_len = 0;
    for (index, module) in modules.iter().enumerate() {
        let module_path = module.get_module_path();
        let is_prefix = file_path == module_path || file_path.starts_with(&format!("{module_path}/"));
        if is_prefix && module_path.len() >= owner_len {
            owner = Some(index as i32);
            owner_len = module_path.len();
        }
    }
    owner
}
