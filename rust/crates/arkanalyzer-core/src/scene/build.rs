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
use super::reports::ParseDiagnosticRecord;
use crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME;
use crate::config::SceneConfig;
use crate::config::files::extname;
use crate::config::files::get_file_language;
use crate::dfx::statistics::STAGE_BUILDER;
use crate::dfx::statistics::STAGE_BUILDER_BODIES;
use crate::dfx::statistics::STAGE_BUILDER_FILES;
use crate::dfx::statistics::STAGE_BUILDER_SDK;
use crate::dfx::statistics::StageStatistics;
use crate::graph::cfg_builder::CfgBuilder;
use crate::model::ark_file::ArkFile;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::FileSignature;
use crate::model::builder::AstView;
use crate::model::builder::ClassTarget;
use crate::model::builder::ark_file_builder::build_ark_file;
use crate::model::builder::ark_method_builder::wire_nested_into_class;
use std::path::Path;

/// Rebuild a file's top-level class order from the registry's chronological add log. The
/// builder's local `ArkFile` snapshot only knows classes it added itself; type-literal and
/// anonymous classes attached to the registry copy while a class body was still being built
/// must sit at their original positions (TS's `ArkFile.addArkClass` order), not at the end.
fn merge_file_class_order(registry: &crate::registry::Registry, ark_file: &mut ArkFile) {
    let file_id = ark_file.get_file_sig_id();
    let local_order: Vec<u32> = ark_file.get_top_class_sig_ids().iter().copied().collect();
    let reg_order: Vec<u32> = registry
        .file_sig_canonicalizer
        .get_model(file_id as usize)
        .map(|file| file.get_top_class_sig_ids().iter().copied().collect())
        .unwrap_or_default();
    let log: Vec<u32> = registry.file_class_add_order.get(&file_id).cloned().unwrap_or_default();
    let mut ordered: Vec<u32> = Vec::with_capacity(local_order.len() + reg_order.len());
    for id in log.iter().chain(local_order.iter()).chain(reg_order.iter()) {
        if (local_order.contains(id) || reg_order.contains(id)) && !ordered.contains(id) {
            ordered.push(*id);
        }
    }
    ark_file.top_class_sig_ids = std::sync::Arc::new(ordered.into_iter().collect());
}

fn path_relative(from: &str, to: &str) -> String {
    let from_path = Path::new(from);
    let to_path = Path::new(to);
    let mut from_components = from_path.components().peekable();
    let mut to_components = to_path.components().peekable();
    while let (Some(f), Some(t)) = (from_components.peek(), to_components.peek()) {
        if f == t {
            from_components.next();
            to_components.next();
        } else {
            break;
        }
    }
    let mut result = std::path::PathBuf::new();
    for _ in from_components {
        result.push("..");
    }
    for component in to_components {
        result.push(component);
    }
    result.to_string_lossy().to_string()
}

impl Scene {
    pub fn try_build_scene_from_project_dir(&mut self, config: &SceneConfig) -> crate::error::Result<()> {
        let project = config.get_target_project_directory();
        if project.is_empty() {
            return Err(crate::error::ArkError::Config("target project directory is empty".to_string()));
        }
        if !Path::new(project).exists() {
            return Err(crate::error::ArkError::Io(format!("project not found: {project}")));
        }
        self.build_scene_from_project_dir_inner(config, true)
    }

    #[doc(alias = "buildSceneFromProjectDir")]
    pub fn build_scene_from_project_dir(&mut self, config: &SceneConfig) {
        self.registry.emit_block_order = config.options.emit_block_order;
        let _ = self.build_scene_from_project_dir_inner(config, false);
    }

    fn build_scene_from_project_dir_inner(&mut self, config: &SceneConfig, strict: bool) -> crate::error::Result<()> {
        crate::dfx::build_counters::set_enabled(config.options.enable_statistics);
        self.tolerant_parse = !strict;
        let result = self.build_scene_from_project_dir_finish(config);
        for (name, nanos) in crate::dfx::build_counters::take() {
            self.statistics.count(&format!("{name}_ms"), (nanos + 500_000) / 1_000_000);
        }
        crate::dfx::build_counters::set_enabled(false);
        result
    }

    fn build_scene_from_project_dir_finish(&mut self, config: &SceneConfig) -> crate::error::Result<()> {
        crate::base::ir::SharedMethodSignature::clear_interner();
        self.build_scene_sdk_only(config);
        self.statistics.start_stage(STAGE_BUILDER_FILES);
        self.pre_register_components(config);
        crate::dfx::statistics::release_free_memory();
        self.build_project_files(config)?;
        crate::dfx::statistics::release_free_memory();
        self.statistics.end_stage();
        self.statistics.start_stage(STAGE_BUILDER_BODIES);
        self.lower_closures();
        self.update_or_add_default_constructors();
        self.attach_body_traps();
        for cfg in &mut self.cfgs {
            cfg.block_remap.release();
            cfg.for_of_spliced.release();
            cfg.blocks.shrink_to_fit();
            cfg.block_order.shrink_to_fit();
        }
        self.ir_arena.stmts.shrink_to_fit();
        self.ir_arena.finalize_operand_positions();
        self.cfgs.shrink_to_fit();
        let r = &mut self.registry;
        r.file_sig_canonicalizer.shrink_to_fit();
        r.class_sig_canonicalizer.shrink_to_fit();
        r.namespace_sig_canonicalizer.shrink_to_fit();
        r.field_sig_canonicalizer.shrink_to_fit();
        r.method_sig_canonicalizer.shrink_to_fit();
        r.temp_class_sig_canonicalizer.shrink_to_fit();
        r.temp_method_sig_canonicalizer.shrink_to_fit();
        r.temp_field_sig_canonicalizer.shrink_to_fit();
        r.type_canonicalizer.shrink_to_fit();
        // The post-build passes below call find_class_by_name / method lookups; without the
        // indexes they scan every class/method per lookup (about half of the builder's
        // sampled time on scene_board).
        self.rebuild_class_name_index();
        self.rebuild_method_name_index();
        crate::inference::resolve_export_aliases(self);
        crate::inference::resolve_unclear_constructors(self);
        crate::inference::resolve_alias_new_exprs(self);
        crate::inference::hydrate_invoke_signatures(self);
        // Model/signature tables also grow in the post-build passes (e.g. unresolved constructors
        // added as methods); shrink them after those passes so the next single push does not
        // double the whole table during inference.
        let r = &mut self.registry;
        r.file_sig_canonicalizer.shrink_to_fit();
        r.class_sig_canonicalizer.shrink_to_fit();
        r.namespace_sig_canonicalizer.shrink_to_fit();
        r.field_sig_canonicalizer.shrink_to_fit();
        r.method_sig_canonicalizer.shrink_to_fit();
        r.type_canonicalizer.shrink_to_fit();
        // Shrink the value arena after the post-build passes (which add values) and leave
        // headroom for the ones inference adds later; shrinking to exact size before the
        // post-build passes made the first later push double the buffer (scene_board:
        // 10.61M values ended with a 21.22M capacity, ~560 MB of unused slab).
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.values.reserve_exact((self.ir_arena.values.len() / 8).max(1024));
        self.retire_released_temp_signatures();
        self.seal_cfg_block_stmts();
        crate::dfx::statistics::release_free_memory();
        self.statistics.record_signature_stats("post-build", &self.registry);
        self.statistics.end_stage();
        self.statistics.end_stage();
        Ok(())
    }

    #[doc(alias = "buildSceneSdkOnly")]
    pub fn build_scene_sdk_only(&mut self, config: &SceneConfig) {
        self.project_name = config.get_target_project_name().to_string();
        self.real_project_dir = std::fs::canonicalize(config.get_target_project_directory())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| config.get_target_project_directory().to_string());
        self.options = config.options.clone();
        self.include_dirs = config.include_dirs.clone();
        self.statistics = StageStatistics::new(self.options.enable_statistics);
        self.statistics.start();
        self.statistics.start_stage(STAGE_BUILDER);
        self.statistics.start_stage(STAGE_BUILDER_SDK);
        self.parse_project_configs();
        self.build_sdk_stage(config);
        let infer_started = self.statistics.is_enabled().then(std::time::Instant::now);
        crate::inference::sdk::infer_sdk_signature_parameters(&mut self.registry);
        if let Some(infer_started) = infer_started {
            self.statistics.count("sdk.infer_params_ms", infer_started.elapsed().as_millis() as u64);
        }
        self.registry.mark_project_file_boundary();
        self.statistics.end_stage();
    }

    fn parse_project_configs(&mut self) {
        let build_profile = Path::new(&self.real_project_dir).join("build-profile.json5");
        if let Ok(text) = std::fs::read_to_string(&build_profile) {
            self.apply_build_profile(&text);
        }
        let oh_package = Path::new(&self.real_project_dir).join("oh-package.json5");
        if let Ok(text) = std::fs::read_to_string(&oh_package) {
            self.apply_oh_package(&text);
        }
    }

    fn apply_build_profile(&mut self, text: &str) {
        let v = crate::config::json5::parse_json5(text);
        self.set_es_version(&v);
        let Some(modules) = v["modules"].as_array() else {
            return;
        };
        for m in modules {
            let name = m["name"].as_str().unwrap_or("");
            let src_path = m["srcPath"].as_str().unwrap_or("");
            if name.is_empty() || src_path.is_empty() {
                continue;
            }
            let resolved = Path::new(&self.real_project_dir).join(src_path);
            let resolved = std::fs::canonicalize(&resolved).unwrap_or(resolved);
            self.module_path2name_map.insert(resolved.to_string_lossy().to_string(), name.to_string());
            self.register_oh_package(&resolved);
        }
    }

    fn register_oh_package(&mut self, resolved: &Path) {
        let oh_pkg = resolved.join("oh-package.json5");
        let Ok(txt) = std::fs::read_to_string(&oh_pkg) else {
            return;
        };
        let pv = crate::config::json5::parse_json5(&txt);
        let Some(pkg_name) = pv["name"].as_str() else {
            return;
        };
        if pkg_name.is_empty() {
            return;
        }
        self.registry.module_name2path_map.insert(pkg_name.to_string(), resolved.to_string_lossy().to_string());
        let entry = pv["types"].as_str().filter(|s| !s.is_empty()).or_else(|| pv["main"].as_str().filter(|s| !s.is_empty()));
        if let Some(entry) = entry {
            self.registry.module_name2main_map.insert(pkg_name.to_string(), entry.to_string());
        }
    }

    fn apply_oh_package(&mut self, text: &str) {
        let v = crate::config::json5::parse_json5(text);
        let Some(overrides) = v["overrides"].as_object() else {
            return;
        };
        for (k, val) in overrides {
            if let Some(s) = val.as_str() {
                self.overrides.insert(k.clone(), s.to_string());
            }
        }
    }

    fn set_es_version(&mut self, build_profile: &serde_json::Value) {
        let mut version: Option<String> = None;
        if let Some(products) = build_profile["app"]["products"].as_array() {
            let access = |p: &serde_json::Value| -> Option<String> { p["buildOption"]["arkOptions"]["tscConfig"]["targetESVersion"].as_str().map(|s| s.to_string()) };
            if let Some(default_product) = products.iter().find(|p| p["name"].as_str() == Some("default")) {
                version = access(default_product);
            }
            if version.is_none() {
                version = products.iter().find_map(access);
            }
        }
        let version = version.unwrap_or_else(|| "ES2021".to_string());
        if version == "ES2017" || version == "ES2021" {
            self.es_version = version;
        }
    }

    fn build_sdk_stage(&mut self, config: &SceneConfig) {
        if self.options.enable_built_in {
            let entry = crate::sdk::es_version_entry(&self.es_version);
            for (name, content) in crate::sdk::fetch_built_in_files_with_entry(entry) {
                self.build_builtin_sdk_file(&name, content);
            }
        }
        for sdk in &config.sdks_obj {
            if sdk.name == crate::sdk::BUILT_IN_NAME || !sdk.module_name.is_empty() {
                continue;
            }
            self.build_sdk(&sdk.name, &sdk.path);
        }
    }

    fn build_builtin_sdk_file(&mut self, name: &str, content: &str) {
        let mut ark_file = ArkFile::new(get_file_language(name));
        ark_file.set_file_signature(&mut self.registry, &FileSignature::new(crate::sdk::BUILT_IN_NAME, name));
        ark_file.set_project_file(false);
        let utf16: Vec<u16> = content.encode_utf16().collect();
        if self.options.save_source_code_by_default {
            ark_file.set_source_code(content);
        }
        ark_file.set_line_starts(crate::base::position::build_line_starts(&utf16));
        let parse_started = self.statistics.is_enabled().then(std::time::Instant::now);
        let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(name, content, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
        if let Some(parse_started) = parse_started {
            self.statistics.count("sdk.builtin_parse_ms", parse_started.elapsed().as_millis() as u64);
        }
        crate::base::position::clear_line_starts_cache();
        let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None);
        let this_type_id = self.registry.class_type_id(&dflt_sig, None);
        let build_started = self.statistics.is_enabled().then(std::time::Instant::now);
        build_ark_file(
            &mut self.registry,
            &mut self.ir_arena,
            &mut self.cfgs,
            AstView { ast: &ast, text: &utf16 },
            root,
            &mut ark_file,
            this_type_id,
        );
        self.registry.abort_project_file = false;
        if let Some(build_started) = build_started {
            self.statistics.count("sdk.build_ms", build_started.elapsed().as_millis() as u64);
        }
        merge_file_class_order(&self.registry, &mut ark_file);
        if !self.options.save_source_code_by_default {
            ark_file.clear_source_code();
        }
        self.registry.register_file(ark_file.get_file_sig_id(), ark_file.clone());
        let global_started = self.statistics.is_enabled().then(std::time::Instant::now);
        crate::sdk::load_global_api(&mut self.registry, &ark_file);
        if let Some(global_started) = global_started {
            self.statistics.count("sdk.global_ms", global_started.elapsed().as_millis() as u64);
        }
    }

    fn build_sdk(&mut self, sdk_name: &str, sdk_path: &str) {
        let sdk_path_norm = std::fs::canonicalize(sdk_path).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| sdk_path.to_string());
        let files = crate::config::files::get_all_files(&sdk_path_norm, &self.options.support_file_exts, &self.options.ignore_file_names);
        for file in files {
            self.build_sdk_file(sdk_name, &sdk_path_norm, &file);
        }
    }

    fn build_sdk_file(&mut self, sdk_name: &str, sdk_path_norm: &str, file: &str) {
        let lang = get_file_language(file);
        if lang == crate::model::ark_file::language::CXX {
            return;
        }
        let relative = path_relative(sdk_path_norm, file);
        let mut ark_file = ArkFile::new(lang);
        ark_file.set_file_path(file);
        ark_file.set_project_dir(sdk_path_norm);
        ark_file.set_file_signature(&mut self.registry, &FileSignature::new(sdk_name, &relative));
        ark_file.set_project_file(false);
        let is_ets = relative.ends_with(".ets");
        let is_common = relative == "component/common.d.ts";
        let Ok(content) = std::fs::read_to_string(file) else {
            return;
        };
        let utf16: Vec<u16> = content.encode_utf16().collect();
        if self.options.save_source_code_by_default {
            ark_file.set_source_code(&content);
        }
        ark_file.set_line_starts(crate::base::position::build_line_starts(&utf16));
        let script_kind = if is_ets { 8 } else { 3 };
        let components: Vec<String> = if is_ets {
            crate::model::builder::ark_signature_builder::DEFAULT_COMPONENTS.iter().map(|s| s.to_string()).collect()
        } else {
            Vec::new()
        };
        let parse_started = self.statistics.is_enabled().then(std::time::Instant::now);
        let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(file, &content, 99, script_kind, arkanalyzer_parser::parser::EtsOptions { components, ..Default::default() });
        if let Some(parse_started) = parse_started {
            self.statistics.count("sdk.parse_ms", parse_started.elapsed().as_millis() as u64);
        }
        crate::base::position::clear_line_starts_cache();
        let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None);
        let this_type_id = self.registry.class_type_id(&dflt_sig, None);
        let build_started = self.statistics.is_enabled().then(std::time::Instant::now);
        build_ark_file(
            &mut self.registry,
            &mut self.ir_arena,
            &mut self.cfgs,
            AstView { ast: &ast, text: &utf16 },
            root,
            &mut ark_file,
            this_type_id,
        );
        self.registry.abort_project_file = false;
        if let Some(build_started) = build_started {
            self.statistics.count("sdk.build_ms", build_started.elapsed().as_millis() as u64);
        }
        merge_file_class_order(&self.registry, &mut ark_file);
        if !self.options.save_source_code_by_default {
            ark_file.clear_source_code();
        }
        self.registry.register_file(ark_file.get_file_sig_id(), ark_file.clone());
        if crate::sdk::is_global_path(file, &self.options.sdk_global_folders) {
            let global_started = self.statistics.is_enabled().then(std::time::Instant::now);
            crate::sdk::load_global_api(&mut self.registry, &ark_file);
            if let Some(global_started) = global_started {
                self.statistics.count("sdk.global_ms", global_started.elapsed().as_millis() as u64);
            }
        }
        if is_common {
            self.add_common_pop_method();
        }
    }

    fn add_common_pop_method(&mut self) {
        let Some(crate::registry::SdkGlobal::Class(common_cid)) = crate::sdk::get_sdk_global(&self.registry, "CommonMethod") else {
            return;
        };
        let Some(mut common_cls) = self.registry.class_sig_canonicalizer.get_model(common_cid as usize).cloned() else {
            return;
        };
        let void_id = self.registry.void_type_id();
        let sub = crate::model::ark_signature::MethodSubSignature::new(crate::model::builder::ark_signature_builder::COMPONENT_POP_FUNCTION, Vec::new(), void_id, false);
        let sig = crate::model::ark_signature::MethodSignature::new(common_cid, sub, None);
        let mut mtd = crate::model::ark_method::ArkMethod::new(common_cid);
        mtd.set_implementation_signature(&mut self.registry, sig);
        mtd.set_generated(true);
        common_cls.add_method(&mut self.registry, &mtd);
        self.registry.register_class(common_cid, common_cls);
    }

    pub(super) fn pre_register_components(&mut self, config: &SceneConfig) {
        let files = config.get_project_files();
        let threads = self.options.resolved_parse_threads();
        let real_project_dir = self.real_project_dir.clone();
        let support_file_exts = self.options.support_file_exts.clone();
        let discovered = super::parallel::parallel_map_indexed(files.len(), threads, |index| scan_component_file(&files[index], &real_project_dir, &support_file_exts));
        for entries in discovered {
            for (name, signature) in entries {
                self.registry.custom_component_map.insert(name, signature);
            }
        }
    }

    pub(super) fn try_build_project_file(&mut self, project_file: &str) -> crate::error::Result<()> {
        let Some(job) = self.prepare_project_file_job(project_file) else {
            return Ok(());
        };
        self.consume_project_file_outcome(parse_project_file_job(job))
    }

    fn build_project_files(&mut self, config: &SceneConfig) -> crate::error::Result<()> {
        let files = config.get_project_files();
        let threads = self.options.resolved_parse_threads().min(files.len().max(1));
        if threads > 1 {
            return self.build_project_files_parallel(files, threads);
        }
        for project_file in files {
            let Err(error) = self.try_build_project_file(project_file) else {
                continue;
            };
            if !self.tolerant_parse {
                return Err(error);
            }
            self.unhandled_file_paths.push(project_file.to_string());
        }
        Ok(())
    }

    fn build_project_files_parallel(&mut self, files: &[String], threads: usize) -> crate::error::Result<()> {
        let strict = !self.tolerant_parse;
        let real_project_dir = self.real_project_dir.clone();
        let project_name = self.project_name.clone();
        let support_file_exts = self.options.support_file_exts.clone();
        let (sender, receiver) = std::sync::mpsc::sync_channel::<(usize, ProjectFileParseOutcome)>(2);
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| -> crate::error::Result<()> {
            let receiver = receiver;
            for _ in 0..threads {
                let sender = sender.clone();
                let next = &next;
                let real_project_dir = &real_project_dir;
                let project_name = &project_name;
                let support_file_exts = &support_file_exts;
                scope.spawn(move || run_project_parse_worker(files, next, real_project_dir, project_name, support_file_exts, sender));
            }
            drop(sender);
            let mut pending: std::collections::HashMap<usize, ProjectFileParseOutcome> = std::collections::HashMap::new();
            for (index, file) in files.iter().enumerate() {
                let outcome = receive_project_file_outcome(&receiver, &mut pending, index);
                self.consume_next_project_file(file, outcome, strict)?;
            }
            Ok(())
        })
    }

    fn consume_next_project_file(&mut self, file: &str, outcome: ProjectFileParseOutcome, strict: bool) -> crate::error::Result<()> {
        let job = match &outcome {
            ProjectFileParseOutcome::Skipped => return Ok(()),
            ProjectFileParseOutcome::ReadFailed { job, .. } => job,
            ProjectFileParseOutcome::Parsed(parsed) => &parsed.job,
        };
        if self.has_registered_file(&job.sig) {
            return Ok(());
        }
        let Err(error) = self.consume_project_file_outcome(outcome) else {
            return Ok(());
        };
        if strict {
            return Err(error);
        }
        self.unhandled_file_paths.push(file.to_string());
        Ok(())
    }

    fn prepare_project_file_job(&mut self, project_file: &str) -> Option<ProjectFileJob> {
        let job = project_file_job(project_file, &self.real_project_dir, &self.project_name, &self.options.support_file_exts)?;
        if self.has_registered_file(&job.sig) {
            return None;
        }
        Some(job)
    }

    fn has_registered_file(&mut self, sig: &FileSignature) -> bool {
        let existing = self.registry.file_sig_canonicalizer.get_existing_id(sig);
        existing >= 0 && self.registry.file_sig_canonicalizer.get_model(existing as usize).is_some()
    }

    fn consume_project_file_outcome(&mut self, outcome: ProjectFileParseOutcome) -> crate::error::Result<()> {
        match outcome {
            ProjectFileParseOutcome::Skipped => Ok(()),
            ProjectFileParseOutcome::ReadFailed { job, message } => self.handle_project_read_failure(&job, &message),
            ProjectFileParseOutcome::Parsed(parsed) => self.build_parsed_project_file(*parsed),
        }
    }

    fn handle_project_read_failure(&mut self, job: &ProjectFileJob, message: &str) -> crate::error::Result<()> {
        let project_file = job.project_file.as_str();
        let is_symlink = std::fs::symlink_metadata(project_file).map(|meta| meta.file_type().is_symlink()).unwrap_or(false);
        if is_symlink {
            // A broken symlink is enumerated by the file walker (TS includes it and emits an
            // empty .ir file after its read fails). Register an empty ArkFile so the text dump
            // produces the same empty file instead of dropping it from the output set.
            let mut ark_file = ArkFile::new(get_file_language(project_file));
            ark_file.set_file_path(project_file);
            ark_file.set_project_dir(&self.real_project_dir);
            ark_file.set_file_signature(&mut self.registry, &job.sig);
            ark_file.set_project_file(true);
            self.registry.register_file(ark_file.get_file_sig_id(), ark_file.clone());
            self.built_file_order.push(ark_file.get_file_sig_id());
            self.unhandled_file_paths.push(project_file.to_string());
            return Ok(());
        }
        Err(crate::error::ArkError::Io(format!("cannot read {project_file}: {message}")))
    }

    fn build_parsed_project_file(&mut self, parsed: ParsedProjectFile) -> crate::error::Result<()> {
        let ParsedProjectFile {
            job,
            source_text,
            utf16,
            line_starts,
            ast,
            root,
            diagnostics,
            parse_nanos,
        } = parsed;
        crate::dfx::build_counters::add("project.parse", parse_nanos);
        let project_file = job.project_file.as_str();
        for diagnostic in &diagnostics {
            self.parse_diagnostics.push(ParseDiagnosticRecord {
                file_path: project_file.to_string(),
                start: diagnostic.start,
                end: diagnostic.end,
                code: diagnostic.code.to_string(),
                message: diagnostic.message.to_string(),
            });
        }
        if let Some(diagnostic) = diagnostics.first() {
            if !self.tolerant_parse {
                return Err(crate::error::ArkError::Parse(format!(
                    "{}:{}:{}: {} ({})",
                    project_file, diagnostic.start, diagnostic.end, diagnostic.message, diagnostic.code
                )));
            }
            self.syntax_error_file_paths.push(project_file.to_string());
        }
        crate::base::position::clear_line_starts_cache();
        let mut ark_file = ArkFile::new(get_file_language(project_file));
        ark_file.set_file_path(project_file);
        ark_file.set_project_dir(&self.real_project_dir);
        if self.options.save_source_code_by_default {
            ark_file.set_source_code(&source_text);
        }
        ark_file.set_line_starts(line_starts);
        ark_file.set_file_signature(&mut self.registry, &job.sig);
        let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None);
        let this_type_id = self.registry.class_type_id(&dflt_sig, None);
        self.registry.defer_class_bodies = true;
        self.registry.defer_function_bodies = true;
        self.registry.building_project_file = true;
        let deferred_class_bodies_before = self.registry.deferred_class_bodies.len();
        let file_started = std::time::Instant::now();
        build_ark_file(
            &mut self.registry,
            &mut self.ir_arena,
            &mut self.cfgs,
            AstView { ast: &ast, text: &utf16 },
            root,
            &mut ark_file,
            this_type_id,
        );
        crate::dfx::build_counters::add("project.file", file_started.elapsed().as_nanos() as u64);
        self.registry.building_project_file = false;
        self.registry.defer_class_bodies = false;
        self.registry.defer_function_bodies = false;
        let file_aborted = std::mem::take(&mut self.registry.abort_project_file);
        if file_aborted {
            self.registry.deferred_class_bodies.truncate(deferred_class_bodies_before);
        }
        self.finish_project_file(AstView { ast: &ast, text: &utf16 }, root, &source_text, &mut ark_file, this_type_id, file_aborted);
        if self.options.save_ast_by_default {
            self.asts.insert(ark_file.get_file_sig_id(), Box::new(crate::scene::FileAst { arena: ast, root, text: utf16 }));
        }
        Ok(())
    }

    fn finish_project_file(&mut self, ast_view: AstView<'_>, root: arkanalyzer_parser::ast::NodeId, source_text: &str, ark_file: &mut ArkFile, this_type_id: u32, file_aborted: bool) {
        if self.options.enable_method_body_build && !file_aborted {
            let body_started = std::time::Instant::now();
            self.build_default_method_body(ast_view.ast, root, ast_view.text, ark_file, this_type_id);
            crate::dfx::build_counters::add("project.default_body", body_started.elapsed().as_nanos() as u64);
        }
        let deferred_started = std::time::Instant::now();
        let deferred_functions = std::mem::take(&mut self.registry.deferred_function_bodies);
        if !deferred_functions.is_empty() {
            if let Some(mut default_cls) = ark_file.get_default_class(&self.registry) {
                self.build_deferred_function_bodies(ast_view, &mut default_cls, this_type_id, deferred_functions);
                self.registry.register_class(default_cls.get_class_sig_id(), default_cls.clone());
            }
        }
        crate::dfx::build_counters::add("project.deferred", deferred_started.elapsed().as_nanos() as u64);
        if !file_aborted {
            let class_bodies_started = std::time::Instant::now();
            crate::model::builder::ark_class_builder::build_deferred_class_bodies(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, ast_view.ast, ast_view.text);
            crate::dfx::build_counters::add("project.class_bodies", class_bodies_started.elapsed().as_nanos() as u64);
        }
        ark_file.set_project_file(true);
        if let Some(reg_file) = self.registry.file_sig_canonicalizer.get_model(ark_file.get_file_sig_id() as usize) {
            if reg_file.anonymous_class_number > ark_file.anonymous_class_number {
                ark_file.anonymous_class_number = reg_file.anonymous_class_number;
            }
        }
        merge_file_class_order(&self.registry, ark_file);
        let metadata_started = std::time::Instant::now();
        let stmt_comments = crate::model::builder::metadata_builder::attach_file_metadata(&mut self.registry, ark_file, source_text, &self.options, &self.ir_arena, &self.cfgs);
        self.stmt_leading_comments.extend(stmt_comments);
        crate::dfx::build_counters::add("project.metadata", metadata_started.elapsed().as_nanos() as u64);
        if !self.options.save_source_code_by_default {
            ark_file.clear_source_code();
        }
        self.registry.register_file(ark_file.get_file_sig_id(), ark_file.clone());
        self.built_file_order.push(ark_file.get_file_sig_id());
    }

    fn build_deferred_function_bodies(
        &mut self,
        ast_view: AstView<'_>,
        default_cls: &mut crate::model::ark_class::ArkClass,
        this_type_id: u32,
        deferred_functions: Vec<(arkanalyzer_parser::ast::NodeId, crate::model::ark_method::ArkMethod)>,
    ) {
        for (node, mut mtd) in deferred_functions {
            crate::model::builder::ark_method_builder::build_deferred_method_body(
                &mut self.registry,
                &mut self.ir_arena,
                &mut self.cfgs,
                ast_view,
                node,
                ClassTarget { cls: default_cls, this_type_id },
                &mut mtd,
            );
        }
    }

    fn build_default_method_body(&mut self, ast: &arkanalyzer_parser::ast::Arena, root: arkanalyzer_parser::ast::NodeId, text: &[u16], ark_file: &mut ArkFile, this_type_id: u32) {
        let default_cls = match ark_file.get_default_class(&self.registry) {
            Some(c) => c,
            None => return,
        };
        let mut default_cls = default_cls;
        let default_method_sig_id = match default_cls.default_method_sig_id {
            Some(id) => id,
            None => return,
        };
        let mut method = match self.registry.method_sig_canonicalizer.get_model(default_method_sig_id as usize) {
            Some(m) => m.clone(),
            None => return,
        };
        let statements = ast.get(root).nodes_field("statements");
        let mut cb = CfgBuilder::new();
        cb.declaring_method_sig_id = Some(default_method_sig_id);
        cb.declaring_class = Some(default_cls.clone());
        cb.line_starts = crate::base::position::build_line_starts_shared(text);
        cb.build_statement_graph(&statements, ast, text);
        let (cfg, locals, globals) = cb.build_cfg(&mut self.ir_arena, &mut self.registry, ast, text, &[], this_type_id);
        let cfg_id = self.cfgs.len() as u32;
        self.cfgs.push(cfg);
        let nested = std::mem::take(&mut cb.nested_methods);
        let nested_classes = std::mem::take(&mut cb.nested_classes);
        wire_nested_into_class(&mut self.registry, &mut self.cfgs, &mut default_cls, nested, nested_classes);
        crate::model::builder::ark_class_builder::sync_class_methods_from_registry(&mut self.registry, &mut default_cls);
        self.registry.register_class(default_cls.get_class_sig_id(), default_cls.clone());
        let mut body = crate::model::ark_body::ArkBody::from_owned_names(&mut self.ir_arena, locals, cfg_id);
        // TS's BodyBuilder.handleGlobalAndClosure deletes the outer method's globals from
        // its locals; keep the captured list separately for later reference resolution.
        body.apply_globals(&mut self.ir_arena, &globals);
        method.captured_globals = body.used_globals.clone();
        method.set_body(body);
        self.registry.register_method(default_method_sig_id, method);
    }
}

fn scan_component_file(project_file: &str, real_project_dir: &str, support_file_exts: &[String]) -> Vec<(String, ClassSignature)> {
    let ext = extname(project_file);
    if !support_file_exts.iter().any(|e| e == &ext) {
        return Vec::new();
    }
    let relative = path_relative(real_project_dir, project_file);
    if relative.starts_with("..") || Path::new(&relative).is_absolute() {
        return Vec::new();
    }
    let Ok(source_text) = std::fs::read_to_string(project_file) else {
        return Vec::new();
    };
    let script_kind = if ext == ".ets" { 8 } else { 3 };
    let components: Vec<String> = if ext == ".ets" {
        crate::model::builder::ark_signature_builder::DEFAULT_COMPONENTS.iter().map(|s| s.to_string()).collect()
    } else {
        Vec::new()
    };
    let styles_type = if ext == ".ets" { "T".to_string() } else { String::new() };
    let extend_components: Vec<(String, String)> = if ext == ".ets" {
        crate::model::builder::ark_signature_builder::DEFAULT_COMPONENTS
            .iter()
            .filter(|n| !matches!(**n, "ContentSlot" | "ForEach" | "LazyForEach" | "WithTheme"))
            .map(|n| (n.to_string(), format!("{}Attribute", n)))
            .collect()
    } else {
        Vec::new()
    };
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(
        project_file,
        &source_text,
        99,
        script_kind,
        arkanalyzer_parser::parser::EtsOptions {
            components,
            styles_type,
            extend_components,
            ..Default::default()
        },
    );
    crate::base::position::clear_line_starts_cache();
    let utf16: Vec<u16> = source_text.encode_utf16().collect();
    let statements = ast.get(root).nodes_field("statements");
    let mut discovered = Vec::new();
    for &child in &statements {
        discover_component_declaration(&ast, child, &utf16, &mut discovered);
    }
    discovered
}

fn discover_component_declaration(ast: &arkanalyzer_parser::ast::Arena, child: arkanalyzer_parser::ast::NodeId, utf16: &[u16], discovered: &mut Vec<(String, ClassSignature)>) {
    if !matches!(ast.get(child).kind, 264 | 265) {
        return;
    }
    let decorators = crate::model::builder::builder_utils::build_decorators(ast, child, utf16);
    if !decorators.iter().any(|d| crate::model::ark_base_model::COMPONENT_DECORATORS.contains(&d.get_kind())) {
        return;
    }
    let name = ast.get(child).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("")).unwrap_or("");
    if name.is_empty() || name.starts_with('%') {
        return;
    }
    discovered.push((name.to_string(), ClassSignature::new(name, 0, None)));
}

struct ProjectFileJob {
    project_file: String,
    sig: FileSignature,
    ext: String,
}

struct ParsedProjectFile {
    job: ProjectFileJob,
    source_text: String,
    utf16: Vec<u16>,
    line_starts: Vec<u32>,
    ast: arkanalyzer_parser::ast::Arena,
    root: arkanalyzer_parser::ast::NodeId,
    diagnostics: Vec<arkanalyzer_parser::parser::ParseDiagnostic>,
    parse_nanos: u64,
}

enum ProjectFileParseOutcome {
    Skipped,
    ReadFailed { job: ProjectFileJob, message: String },
    Parsed(Box<ParsedProjectFile>),
}

fn project_file_job(project_file: &str, real_project_dir: &str, project_name: &str, support_file_exts: &[String]) -> Option<ProjectFileJob> {
    let ext = extname(project_file);
    if !support_file_exts.iter().any(|e| e == &ext) {
        return None;
    }
    let relative = path_relative(real_project_dir, project_file);
    if relative.starts_with("..") || Path::new(&relative).is_absolute() {
        return None;
    }
    Some(ProjectFileJob {
        project_file: project_file.to_string(),
        sig: FileSignature::new(project_name, &relative),
        ext,
    })
}

fn parse_project_file_job(job: ProjectFileJob) -> ProjectFileParseOutcome {
    let source_text = match std::fs::read_to_string(&job.project_file) {
        Ok(text) => text,
        Err(error) => {
            return ProjectFileParseOutcome::ReadFailed { job, message: error.to_string() };
        }
    };
    let parse_started = std::time::Instant::now();
    let parsed = parse_project_file_text(&job.project_file, &source_text, &job.ext);
    let parse_nanos = parse_started.elapsed().as_nanos() as u64;
    let utf16: Vec<u16> = source_text.encode_utf16().collect();
    crate::base::position::clear_line_starts_cache();
    let line_starts = crate::base::position::build_line_starts(&utf16);
    let arkanalyzer_parser::parser::ParseResult { arena, root, diagnostics } = parsed;
    ProjectFileParseOutcome::Parsed(Box::new(ParsedProjectFile {
        job,
        source_text,
        utf16,
        line_starts,
        ast: arena,
        root,
        diagnostics,
        parse_nanos,
    }))
}

pub(super) fn parse_project_file_text(project_file: &str, source_text: &str, ext: &str) -> arkanalyzer_parser::parser::ParseResult {
    let script_kind = if ext == ".ets" { 8 } else { 3 };
    let components: Vec<String> = if ext == ".ets" {
        crate::model::builder::ark_signature_builder::DEFAULT_COMPONENTS.iter().map(|s| s.to_string()).collect()
    } else {
        Vec::new()
    };
    let styles_type = if ext == ".ets" { "T".to_string() } else { String::new() };
    let extend_components: Vec<(String, String)> = if ext == ".ets" {
        crate::model::builder::ark_signature_builder::DEFAULT_COMPONENTS
            .iter()
            .filter(|n| !matches!(**n, "ContentSlot" | "ForEach" | "LazyForEach" | "WithTheme"))
            .map(|n| (n.to_string(), format!("{}Attribute", n)))
            .collect()
    } else {
        Vec::new()
    };
    arkanalyzer_parser::parser::parse_with_full_options_result(
        project_file,
        source_text,
        99,
        script_kind,
        arkanalyzer_parser::parser::EtsOptions {
            components,
            styles_type,
            extend_components,
            ..Default::default()
        },
    )
}

fn run_project_parse_worker(
    files: &[String],
    next: &std::sync::atomic::AtomicUsize,
    real_project_dir: &str,
    project_name: &str,
    support_file_exts: &[String],
    sender: std::sync::mpsc::SyncSender<(usize, ProjectFileParseOutcome)>,
) {
    loop {
        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(file) = files.get(index) else {
            break;
        };
        let outcome = match project_file_job(file, real_project_dir, project_name, support_file_exts) {
            Some(job) => parse_project_file_job(job),
            None => ProjectFileParseOutcome::Skipped,
        };
        if sender.send((index, outcome)).is_err() {
            break;
        }
    }
}

fn receive_project_file_outcome(
    receiver: &std::sync::mpsc::Receiver<(usize, ProjectFileParseOutcome)>,
    pending: &mut std::collections::HashMap<usize, ProjectFileParseOutcome>,
    index: usize,
) -> ProjectFileParseOutcome {
    loop {
        let received = pending.remove(&index).map(|outcome| (index, outcome)).or_else(|| receiver.recv().ok());
        let Some((received_index, outcome)) = received else {
            return ProjectFileParseOutcome::Skipped;
        };
        if received_index == index {
            return outcome;
        }
        pending.insert(received_index, outcome);
    }
}
