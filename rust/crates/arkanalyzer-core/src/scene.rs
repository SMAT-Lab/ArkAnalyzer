#![allow(clippy::too_many_arguments)]

use crate::base::ir::IrArena;
use crate::base::r#type::TypeData;
use crate::common::consts::DEFAULT_ARK_CLASS_NAME;
use crate::common::registry::Registry;
use crate::config::{SceneConfig, SceneOptions};
use crate::graph::cfg::Cfg;
use crate::graph::cfg_builder::CfgBuilder;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::{ClassSignature, FileSignature};
use crate::model::builder::ark_file_builder::build_ark_file;
use crate::model::builder::ark_method_builder::wire_nested_into_class;
use crate::statistics::{STAGE_BUILDER, STAGE_BUILDER_BODIES, STAGE_BUILDER_FILES, STAGE_BUILDER_SDK, STAGE_INFER_TYPES, StageStatistics};
use crate::utils::file_utils::{extname, get_file_language};
use std::path::Path;

pub struct Scene {
    pub registry: Registry,
    pub ir_arena: IrArena,
    pub cfgs: Vec<Cfg>,
    pub project_name: String,
    pub real_project_dir: String,
    pub options: SceneOptions,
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
    pub class_name_index: std::collections::HashMap<String, Vec<crate::base::ids::ClassId>>,
    pub anonymous_class_names: Vec<(String, crate::base::ids::ClassId)>,
    pub method_name_index: std::collections::HashMap<String, Vec<crate::base::ids::MethodId>>,
    pub type_alias_index: std::collections::HashMap<String, crate::base::ids::TypeId>,
}

#[derive(Clone, Debug)]
pub struct ParseDiagnosticRecord {
    pub file_path: String,
    pub start: u32,
    pub end: u32,
    pub code: String,
    pub message: String,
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
            method_name_index: std::collections::HashMap::new(),
            type_alias_index: std::collections::HashMap::new(),
        }
    }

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

    pub fn build_scene_from_project_dir(&mut self, config: &SceneConfig) {
        self.registry.emit_block_order = config.options.emit_block_order;
        let _ = self.build_scene_from_project_dir_inner(config, false);
    }

    fn build_scene_from_project_dir_inner(&mut self, config: &SceneConfig, strict: bool) -> crate::error::Result<()> {
        crate::common::build_counters::set_enabled(config.options.enable_statistics);
        let result = self.build_scene_from_project_dir_finish(config, strict);
        for (name, nanos) in crate::common::build_counters::take() {
            self.statistics.count(&format!("{name}_ms"), (nanos + 500_000) / 1_000_000);
        }
        crate::common::build_counters::set_enabled(false);
        result
    }

    fn build_scene_from_project_dir_finish(&mut self, config: &SceneConfig, strict: bool) -> crate::error::Result<()> {
        self.build_scene_sdk_only(config);
        self.tolerant_parse = !strict;
        self.statistics.start_stage(STAGE_BUILDER_FILES);
        self.pre_register_components(config);
        for project_file in config.get_project_files() {
            if let Err(error) = self.try_build_project_file(project_file) {
                if strict {
                    return Err(error);
                }
                self.unhandled_file_paths.push(project_file.to_string());
            }
        }
        self.statistics.end_stage();
        self.statistics.start_stage(STAGE_BUILDER_BODIES);
        self.lower_closures();
        self.update_or_add_default_constructors();
        self.attach_body_traps();
        for cfg in &mut self.cfgs {
            cfg.cache_starting_block();
            cfg.stmt_to_block.clear();
            cfg.stmt_to_block.shrink_to_fit();
            cfg.block_remap.clear();
            cfg.block_remap.shrink_to_fit();
            cfg.for_of_spliced.clear();
            cfg.for_of_spliced.shrink_to_fit();
            cfg.blocks.shrink_to_fit();
            cfg.block_order.shrink_to_fit();
        }
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.stmts.shrink_to_fit();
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
        crate::inference::resolve_export_aliases(self);
        crate::inference::expand_export_all(self);
        crate::inference::resolve_unclear_constructors(self);
        crate::inference::resolve_alias_new_exprs(self);
        crate::inference::hydrate_invoke_signatures(self);
        self.statistics.record_signature_stats("post-build", &self.registry);
        self.statistics.end_stage();
        self.statistics.end_stage();
        Ok(())
    }

    fn lower_closures(&mut self) {
        let method_count = self.registry.method_sig_canonicalizer.size();
        let mut closure_func_type_updates: std::collections::HashMap<i32, u32> = std::collections::HashMap::new();
        let mut closure_type_updates: std::collections::HashMap<i32, u32> = std::collections::HashMap::new();
        let mut nested_by_outer: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
        let mut outer_of: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        for nid in 1..method_count {
            if let Some(m) = self.registry.method_sig_canonicalizer.get_model(nid) {
                if let Some(oid) = m.get_outer_method_sig_id() {
                    nested_by_outer.entry(oid).or_default().push(nid as u32);
                    outer_of.insert(nid as u32, oid);
                }
            }
        }
        for id in 1..method_count {
            if outer_of.contains_key(&(id as u32)) {
                continue;
            }
            let outer = match self.registry.method_sig_canonicalizer.get_model(id).cloned() {
                Some(m) => m,
                None => continue,
            };
            let outer_sig_id = match outer.get_method_sig_id() {
                Some(s) => s,
                None => continue,
            };
            let outer_locals = match outer.get_body() {
                Some(b) => b.get_locals().clone(),
                None => continue,
            };
            let nested_ids: Vec<u32> = nested_by_outer.get(&{ outer_sig_id }).cloned().unwrap_or_default();
            let mut closures_index = 0u32;
            for nid in nested_ids {
                closures_index = self.build_lexical_env(
                    nid,
                    outer_sig_id,
                    &outer_locals,
                    &outer.captured_globals,
                    closures_index,
                    &nested_by_outer,
                    &mut closure_func_type_updates,
                    &mut closure_type_updates,
                );
            }
        }
        self.update_closure_field_types(&closure_func_type_updates);
        self.update_closure_return_types(&closure_type_updates);
        self.update_closure_value_types(&closure_func_type_updates);
    }

    fn map_closure_type(&mut self, type_id: u32, updates: &std::collections::HashMap<i32, u32>) -> u32 {
        match self.registry.type_canonicalizer.get(type_id) {
            Some(crate::base::r#type::TypeData::Function { method_sig_id, .. }) => updates.get(&method_sig_id).copied().unwrap_or(type_id),
            Some(crate::base::r#type::TypeData::Union { type_ids, curr_type_id }) => {
                let mapped: Vec<u32> = type_ids.iter().map(|&t| self.map_closure_type(t, updates)).collect();
                if mapped == type_ids { type_id } else { self.registry.union_type_id(&mapped, curr_type_id) }
            }
            Some(crate::base::r#type::TypeData::Array {
                base_type_id,
                dimension,
                readonly_flag,
            }) => {
                let mb = self.map_closure_type(base_type_id, updates);
                if mb == base_type_id { type_id } else { self.registry.array_type_id(mb, dimension, readonly_flag) }
            }
            _ => type_id,
        }
    }

    fn update_closure_value_types(&mut self, updates: &std::collections::HashMap<i32, u32>) {
        if updates.is_empty() {
            return;
        }
        let count = self.ir_arena.values.len();
        let mut changes: Vec<(usize, u32)> = Vec::new();
        for idx in 0..count {
            let type_id = match &self.ir_arena.values[idx] {
                crate::base::ir::ValueData::Local(l) => Some(l.type_id),
                crate::base::ir::ValueData::NewArrayExpr { base_type_id, .. } => Some(*base_type_id),
                _ => None,
            };
            if let Some(tid) = type_id {
                let new_tid = self.map_closure_type(tid, updates);
                if new_tid != tid {
                    changes.push((idx, new_tid));
                }
            }
        }
        for (idx, new_tid) in changes {
            match &mut self.ir_arena.values[idx] {
                crate::base::ir::ValueData::Local(l) => l.type_id = new_tid,
                crate::base::ir::ValueData::NewArrayExpr { base_type_id, .. } => *base_type_id = new_tid,
                _ => {}
            }
        }
    }

    fn update_closure_return_types(&mut self, closure_type_updates: &std::collections::HashMap<i32, u32>) {
        if closure_type_updates.is_empty() {
            return;
        }
        let method_count = self.registry.method_sig_canonicalizer.size();
        for id in 1..method_count {
            let (sig_id, cfg_id) = match self.registry.method_sig_canonicalizer.get_model(id) {
                Some(m) => match (m.get_method_sig_id(), m.get_body().and_then(|b| b.get_cfg())) {
                    (Some(s), Some(c)) => (s, c as usize),
                    _ => continue,
                },
                None => continue,
            };
            let stmt_ids: Vec<u32> = self.cfgs[cfg_id].blocks.iter().flat_map(|b| b.stmts.iter().copied()).collect();
            let mut new_return: Option<u32> = None;
            for sid in stmt_ids {
                if let crate::base::ir::StmtKind::Return { op } = self.ir_arena.stmt(sid).kind {
                    if let crate::base::ir::ValueData::Local(l) = self.ir_arena.value(op) {
                        if let Some(crate::base::r#type::TypeData::Function { method_sig_id, .. }) = self.registry.type_canonicalizer.get(l.type_id) {
                            if let Some(&closure_t) = closure_type_updates.get(&method_sig_id) {
                                if let crate::base::ir::ValueData::Local(lm) = self.ir_arena.value_mut(op) {
                                    lm.type_id = closure_t;
                                }
                                new_return = Some(closure_t);
                            }
                        }
                    }
                }
            }
            if let Some(closure_t) = new_return {
                if let Some(sig) = self.registry.method_sig_canonicalizer.get_mut(sig_id as usize) {
                    sig.method_sub_signature.return_type_id = closure_t;
                }
            }
        }
    }

    fn build_lexical_env(
        &mut self,
        nid: u32,
        parent_id: u32,
        base_locals: &indexmap::IndexMap<String, u32>,
        outer_captured: &indexmap::IndexMap<String, u32>,
        mut index: u32,
        nested_by_outer: &std::collections::HashMap<u32, Vec<u32>>,
        closure_func_type_updates: &mut std::collections::HashMap<i32, u32>,
        closure_type_updates: &mut std::collections::HashMap<i32, u32>,
    ) -> u32 {
        let mut nested = match self.registry.method_sig_canonicalizer.get_model(nid as usize).cloned() {
            Some(m) => m,
            None => return index,
        };
        let mut all_nested_locals = outer_captured.clone();
        let captured: Vec<(String, u32)> = self.find_closures_used_in_nested(nid, base_locals, &mut all_nested_locals, nested_by_outer);
        let mut current_id = nid;
        if !captured.is_empty() {
            let closure_name = format!("{}{}", crate::common::consts::LEXICAL_ENV_NAME_PREFIX, index);
            index += 1;
            if let Some(nested_sig) = nested.get_signature(&self.registry).cloned() {
                let closure_type_id = self.registry.lexical_env_type_id(&nested_sig, captured.clone());
                let closure_local = self.ir_arena.add_value(crate::base::ir::ValueData::Local(crate::base::ir::LocalData {
                    name: closure_name.clone(),
                    type_id: closure_type_id,
                    original_value: None,
                    declaring_stmt: None,
                    used_stmts: Vec::new(),
                    const_flag: false,
                }));
                let old_nested_id = nested.get_method_sig_id();
                if let (Some(new_nested_id), Some(old_id)) = (self.inject_closure_param(&mut nested, &closure_name, closure_type_id, &captured), old_nested_id) {
                    self.update_outer_call_sites(parent_id, old_id, new_nested_id, closure_local);
                    current_id = new_nested_id;
                    if let Some(new_sig) = self.registry.method_sig_canonicalizer.get(new_nested_id as usize) {
                        let new_func_type = self.registry.function_type_id(&new_sig, None);
                        closure_func_type_updates.insert(old_id as i32, new_func_type);
                        let closure_t = self.registry.closure_type_id(&new_sig, None, closure_type_id);
                        closure_type_updates.insert(old_id as i32, closure_t);
                    }
                }
            }
        }
        let child_ids: Vec<u32> = nested_by_outer.get(&nid).cloned().unwrap_or_default();
        if !child_ids.is_empty() {
            let new_base_locals = nested.get_body().map(|b| b.get_locals().clone()).unwrap_or_default();
            let new_outer_captured = if captured.is_empty() { nested.captured_globals.clone() } else { indexmap::IndexMap::new() };
            for cid in child_ids {
                index = self.build_lexical_env(
                    cid,
                    current_id,
                    &new_base_locals,
                    &new_outer_captured,
                    index,
                    nested_by_outer,
                    closure_func_type_updates,
                    closure_type_updates,
                );
            }
        }
        index
    }

    fn find_closures_used_in_nested(
        &self,
        nid: u32,
        base_locals: &indexmap::IndexMap<String, u32>,
        all_nested_locals: &mut indexmap::IndexMap<String, u32>,
        nested_by_outer: &std::collections::HashMap<u32, Vec<u32>>,
    ) -> Vec<(String, u32)> {
        let nested = match self.registry.method_sig_canonicalizer.get_model(nid as usize) {
            Some(m) => m,
            None => return Vec::new(),
        };
        let mut res: Vec<(String, u32)> = Vec::new();
        for (name, _) in nested.captured_globals.iter() {
            if !all_nested_locals.contains_key(name) && base_locals.contains_key(name) {
                res.push((name.clone(), *base_locals.get(name).unwrap()));
            }
        }
        let child_ids: Vec<u32> = nested_by_outer.get(&nid).cloned().unwrap_or_default();
        if !child_ids.is_empty() {
            let nested_locals = nested.get_body().map(|b| b.get_locals().clone()).unwrap_or_default();
            for cid in child_ids {
                for (k, v) in nested_locals.iter() {
                    all_nested_locals.insert(k.clone(), *v);
                }
                res.extend(self.find_closures_used_in_nested(cid, base_locals, all_nested_locals, nested_by_outer));
            }
        }
        res
    }

    fn update_closure_field_types(&mut self, updates: &std::collections::HashMap<i32, u32>) {
        if updates.is_empty() {
            return;
        }
        let mapped = |reg: &Registry, type_id: u32| -> Option<u32> {
            match reg.type_canonicalizer.get(type_id) {
                Some(crate::base::r#type::TypeData::Function { method_sig_id, .. }) => updates.get(&method_sig_id).copied(),
                _ => None,
            }
        };
        let field_count = self.registry.field_sig_canonicalizer.size();
        for id in 0..field_count {
            let type_id = match self.registry.field_sig_canonicalizer.get(id) {
                Some(s) => s.type_id,
                None => continue,
            };
            if let Some(new_type) = mapped(&self.registry, type_id) {
                if let Some(fs) = self.registry.field_sig_canonicalizer.get_mut(id) {
                    fs.type_id = new_type;
                }
            }
        }
        let temp_count = self.registry.temp_field_sig_canonicalizer.total_registered();
        for id in 0..temp_count {
            let type_id = match self.registry.temp_field_sig_canonicalizer.get(id) {
                Some(s) => s.type_id,
                None => continue,
            };
            if let Some(new_type) = mapped(&self.registry, type_id) {
                if let Some(fs) = self.registry.temp_field_sig_canonicalizer.get_mut(id) {
                    fs.type_id = new_type;
                }
            }
        }
    }

    fn inject_closure_param(&mut self, nested: &mut crate::model::ark_method::ArkMethod, closure_name: &str, closure_type_id: u32, captured: &[(String, u32)]) -> Option<u32> {
        let old_sig = nested.get_signature(&self.registry).cloned()?;
        let mut new_sub = old_sig.method_sub_signature.clone();
        let closure_param = crate::model::ark_signature::MethodParameter {
            name: closure_name.to_string(),
            type_id: closure_type_id,
            optional: false,
            rest_flag: false,
            obj_elements: Vec::new(),
            array_elements: Vec::new(),
        };
        new_sub.parameters.insert(0, closure_param);
        let new_sig = crate::model::ark_signature::MethodSignature::new(old_sig.declaring_class_sig_id, new_sub, old_sig.declaring_class_temp_sig_id);
        nested.set_implementation_signature(&mut self.registry, new_sig);
        let body = nested.get_body()?.clone();
        let cfg_id = body.get_cfg()? as usize;
        let closure_local = self.ir_arena.add_value(crate::base::ir::ValueData::Local(crate::base::ir::LocalData {
            name: closure_name.to_string(),
            type_id: closure_type_id,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        let param_ref = self.ir_arena.add_value(crate::base::ir::ValueData::ParameterRef {
            index: 0,
            param_type_id: closure_type_id,
        });
        let param_assign = self.ir_arena.add_stmt(crate::base::ir::StmtKind::Assign {
            left: closure_local,
            right: param_ref,
        });
        let mut closure_reads = Vec::new();
        let mut captured_locals: Vec<(String, crate::base::ir::ValueId)> = Vec::new();
        for (name, type_id) in captured {
            let local = match body.get_locals().get(name) {
                Some(&lid) => {
                    if let crate::base::ir::ValueData::Local(l) = self.ir_arena.value_mut(lid) {
                        l.type_id = *type_id;
                    }
                    lid
                }
                None => self.ir_arena.add_value(crate::base::ir::ValueData::Local(crate::base::ir::LocalData {
                    name: name.clone(),
                    type_id: *type_id,
                    original_value: None,
                    declaring_stmt: None,
                    used_stmts: Vec::new(),
                    const_flag: false,
                })),
            };
            captured_locals.push((name.clone(), local));
            let closure_ref = self.ir_arena.add_value(crate::base::ir::ValueData::ClosureFieldRef {
                base: closure_local,
                field_name: name.clone(),
                type_id: *type_id,
            });
            closure_reads.push(self.ir_arena.add_stmt(crate::base::ir::StmtKind::Assign { left: local, right: closure_ref }));
        }
        let cfg = &mut self.cfgs[cfg_id];
        let starting_block = cfg.get_starting_block()?;
        let existing = cfg.blocks[starting_block as usize].stmts.clone();
        let mut leading_params = Vec::new();
        let mut rest_idx = 0;
        for (i, &s) in existing.iter().enumerate() {
            let right = match self.ir_arena.stmt(s).kind {
                crate::base::ir::StmtKind::Assign { right, .. } => Some(right),
                _ => None,
            };
            let is_param = match right {
                Some(r) => matches!(self.ir_arena.value(r), crate::base::ir::ValueData::ParameterRef { .. }),
                None => false,
            };
            if is_param {
                if let Some(r) = right {
                    if let crate::base::ir::ValueData::ParameterRef { index, .. } = self.ir_arena.value_mut(r) {
                        *index += 1;
                    }
                }
                leading_params.push(s);
                rest_idx = i + 1;
            } else {
                break;
            }
        }
        let mut combined = vec![param_assign];
        combined.extend(leading_params);
        combined.extend(closure_reads);
        combined.extend(existing[rest_idx..].iter().copied());
        cfg.blocks[starting_block as usize].stmts = combined.clone();
        cfg.update_stmt_to_block(starting_block, &combined);
        if let Some(&first) = combined.first() {
            cfg.set_starting_stmt(first);
        }
        let mut new_locals = body.get_locals().clone();
        new_locals.insert(closure_name.to_string(), closure_local);
        for (name, lid) in captured_locals {
            new_locals.insert(name, lid);
        }
        let new_body = crate::model::ark_body::ArkBody::new(new_locals, cfg_id as u32);
        nested.set_body(new_body);
        let new_id = nested.get_method_sig_id()?;
        self.registry.register_method(new_id, nested.clone());
        let class_id = nested.get_declaring_class_id();
        if class_id > 0 {
            if let Some(mut cls) = self.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                let name = nested.get_name(&self.registry);
                let is_static = nested.is_static();
                let index = if is_static { &mut cls.static_method_name_index } else { &mut cls.method_name_index };
                if let Some(ids) = index.get_mut(&name) {
                    let typed = crate::base::ids::MethodId::new(new_id);
                    if !ids.contains(&typed) {
                        *ids = vec![typed];
                    }
                }
                self.registry.register_class(class_id, cls);
            }
        }
        Some(new_id)
    }

    fn update_outer_call_sites(&mut self, outer_sig_id: u32, old_nested_id: u32, new_nested_id: u32, closure_local: u32) {
        let outer = match self.registry.method_sig_canonicalizer.get_model(outer_sig_id as usize).cloned() {
            Some(m) => m,
            None => return,
        };
        let body = match outer.get_body() {
            Some(b) => b.clone(),
            None => return,
        };
        let cfg_id = match body.get_cfg() {
            Some(c) => c as usize,
            None => return,
        };
        let stmt_ids: Vec<u32> = self.cfgs[cfg_id].blocks.iter().flat_map(|b| b.stmts.iter().copied()).collect();
        let nested_name = self
            .registry
            .method_sig_canonicalizer
            .get_model(old_nested_id as usize)
            .map(|m| m.get_name(&self.registry))
            .unwrap_or_default();
        let mut assigned_from_nested: std::collections::HashSet<String> = std::collections::HashSet::new();
        for &sid in &stmt_ids {
            if let crate::base::ir::StmtKind::Assign { left, right } = &self.ir_arena.stmt(sid).kind {
                let right_name = match self.ir_arena.value(*right) {
                    crate::base::ir::ValueData::Local(l) => l.name.as_str(),
                    _ => "",
                };
                if right_name == nested_name {
                    if let crate::base::ir::ValueData::Local(l) = self.ir_arena.value(*left) {
                        assigned_from_nested.insert(l.name.clone());
                    }
                }
            }
        }
        for sid in stmt_ids {
            let invoke_value = match self.ir_arena.stmt(sid).kind {
                crate::base::ir::StmtKind::Invoke { invoke_expr } => Some(invoke_expr),
                crate::base::ir::StmtKind::Assign { right, .. } => Some(right),
                _ => None,
            };
            let iv = match invoke_value {
                Some(v) => v,
                None => continue,
            };
            let matches = match self.ir_arena.value(iv) {
                crate::base::ir::ValueData::PtrInvokeExpr { ptr, invoke } => {
                    let ptr_id = *ptr;
                    let sig_match = invoke.method_sig_id == old_nested_id as i32;
                    let ptr_func_match = match self.ir_arena.value(ptr_id) {
                        crate::base::ir::ValueData::Local(l) => match self.registry.type_canonicalizer.get(l.type_id) {
                            Some(crate::base::r#type::TypeData::Function { method_sig_id, .. }) => method_sig_id == old_nested_id as i32,
                            _ => false,
                        },
                        _ => false,
                    };
                    let name_chain_match = assigned_from_nested.contains(&match self.ir_arena.value(ptr_id) {
                        crate::base::ir::ValueData::Local(l) => l.name.clone(),
                        _ => String::new(),
                    });
                    ptr_func_match || sig_match || name_chain_match
                }
                crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } | crate::base::ir::ValueData::StaticInvokeExpr { invoke } => invoke.method_sig_id == old_nested_id as i32,
                _ => false,
            };
            if matches {
                if let crate::base::ir::ValueData::PtrInvokeExpr { invoke, .. }
                | crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. }
                | crate::base::ir::ValueData::StaticInvokeExpr { invoke } = self.ir_arena.value_mut(iv)
                {
                    invoke.method_sig_id = new_nested_id as i32;
                    invoke.temp_method_sig_id = None;
                    invoke.args.insert(0, closure_local);
                }
            }
        }
        let closure_name = match self.ir_arena.value(closure_local) {
            crate::base::ir::ValueData::Local(l) => l.name.clone(),
            _ => return,
        };
        let mut new_locals = body.get_locals().clone();
        new_locals.insert(closure_name, closure_local);
        let new_body = crate::model::ark_body::ArkBody::new(new_locals, cfg_id as u32);
        let mut outer_mut = outer;
        outer_mut.set_body(new_body);
        self.registry.register_method(outer_sig_id, outer_mut);
    }

    fn update_or_add_default_constructors(&mut self) {
        let class_count = self.registry.class_sig_canonicalizer.size();
        for id in 0..class_count {
            let mut cls = match self.registry.class_sig_canonicalizer.get_model(id).cloned() {
                Some(c) => c,
                None => continue,
            };
            let file_id = cls.get_declaring_file_id();
            let is_library = if file_id >= 0 {
                self.registry.file_sig_canonicalizer.get_model(file_id as usize).map(|f| !f.is_project_file()).unwrap_or(true)
            } else {
                true
            };
            let mut super_visited = std::collections::HashSet::new();
            crate::model::builder::ark_method_builder::ensure_super_constructors(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &cls, &mut super_visited);
            if crate::model::builder::ark_method_builder::need_default_constructor(&self.registry, &cls, is_library) {
                crate::model::builder::ark_method_builder::build_default_constructor(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &mut cls);
                self.registry.register_class(cls.get_class_sig_id(), cls.clone());
            }
            if cls.is_default_ark_class(&self.registry) {
                continue;
            }
            if let Some(ctor) = cls.get_method_with_name(&self.registry, crate::common::ts_const::CONSTRUCTOR_NAME) {
                crate::model::builder::ark_method_builder::replace_super_2_constructor(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ctor, &cls);
                crate::model::builder::ark_method_builder::add_init_in_constructor(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ctor, &cls);
            }
        }
    }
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
        crate::common::sdk_inference::infer_sdk_signature_parameters(&mut self.registry);
        if let Some(infer_started) = infer_started {
            self.statistics.count("sdk.infer_params_ms", infer_started.elapsed().as_millis() as u64);
        }
        self.registry.mark_project_file_boundary();
        self.statistics.end_stage();
    }

    fn parse_project_configs(&mut self) {
        let build_profile = Path::new(&self.real_project_dir).join("build-profile.json5");
        if build_profile.exists() {
            if let Ok(text) = std::fs::read_to_string(&build_profile) {
                let v = crate::json5::parse_json5(&text);
                self.set_es_version(&v);
                if let Some(modules) = v["modules"].as_array() {
                    for m in modules {
                        let name = m["name"].as_str().unwrap_or("");
                        let src_path = m["srcPath"].as_str().unwrap_or("");
                        if name.is_empty() || src_path.is_empty() {
                            continue;
                        }
                        let resolved = Path::new(&self.real_project_dir).join(src_path);
                        let resolved = std::fs::canonicalize(&resolved).unwrap_or(resolved);
                        self.module_path2name_map.insert(resolved.to_string_lossy().to_string(), name.to_string());
                        let oh_pkg = resolved.join("oh-package.json5");
                        if oh_pkg.exists() {
                            if let Ok(txt) = std::fs::read_to_string(&oh_pkg) {
                                let pv = crate::json5::parse_json5(&txt);
                                if let Some(pkg_name) = pv["name"].as_str() {
                                    if !pkg_name.is_empty() {
                                        self.registry.module_name2path_map.insert(pkg_name.to_string(), resolved.to_string_lossy().to_string());
                                        let entry = pv["types"].as_str().filter(|s| !s.is_empty()).or_else(|| pv["main"].as_str().filter(|s| !s.is_empty()));
                                        if let Some(entry) = entry {
                                            self.registry.module_name2main_map.insert(pkg_name.to_string(), entry.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let oh_package = Path::new(&self.real_project_dir).join("oh-package.json5");
        if oh_package.exists() {
            if let Ok(text) = std::fs::read_to_string(&oh_package) {
                let v = crate::json5::parse_json5(&text);
                if let Some(overrides) = v["overrides"].as_object() {
                    for (k, val) in overrides {
                        if let Some(s) = val.as_str() {
                            self.overrides.insert(k.clone(), s.to_string());
                        }
                    }
                }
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
                let mut ark_file = ArkFile::new(get_file_language(&name));
                ark_file.set_file_signature(&mut self.registry, &FileSignature::new(crate::sdk::BUILT_IN_NAME, &name));
                ark_file.set_project_file(false);
                let utf16: Vec<u16> = content.encode_utf16().collect();
                if self.options.save_source_code_by_default {
                    ark_file.set_source_code(content);
                }
                ark_file.set_line_starts(crate::base::position::build_line_starts(&utf16));
                let parse_started = self.statistics.is_enabled().then(std::time::Instant::now);
                let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(&name, content, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
                if let Some(parse_started) = parse_started {
                    self.statistics.count("sdk.builtin_parse_ms", parse_started.elapsed().as_millis() as u64);
                }
                crate::base::position::clear_line_starts_cache();
                let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None);
                let this_type_id = self.registry.class_type_id(&dflt_sig, None);
                let build_started = self.statistics.is_enabled().then(std::time::Instant::now);
                build_ark_file(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ast, root, &utf16, &mut ark_file, this_type_id);
                if let Some(build_started) = build_started {
                    self.statistics.count("sdk.build_ms", build_started.elapsed().as_millis() as u64);
                }
                if let Some(reg_file) = self.registry.file_sig_canonicalizer.get_model(ark_file.get_file_sig_id() as usize) {
                    for &id in reg_file.get_top_class_sig_ids() {
                        std::sync::Arc::make_mut(&mut ark_file.top_class_sig_ids).insert(id);
                    }
                }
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
        }
        for sdk in &config.sdks_obj {
            if sdk.name == crate::sdk::BUILT_IN_NAME || !sdk.module_name.is_empty() {
                continue;
            }
            self.build_sdk(&sdk.name, &sdk.path);
        }
    }

    fn build_sdk(&mut self, sdk_name: &str, sdk_path: &str) {
        let sdk_path_norm = std::fs::canonicalize(sdk_path).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| sdk_path.to_string());
        let files = crate::utils::get_all_files::get_all_files(&sdk_path_norm, &self.options.support_file_exts, &self.options.ignore_file_names);
        for file in files {
            let lang = get_file_language(&file);
            if lang == crate::model::ark_file::language::CXX {
                continue;
            }
            let relative = path_relative(&sdk_path_norm, &file);
            let mut ark_file = ArkFile::new(lang);
            ark_file.set_file_path(&file);
            ark_file.set_project_dir(&sdk_path_norm);
            ark_file.set_file_signature(&mut self.registry, &FileSignature::new(sdk_name, &relative));
            ark_file.set_project_file(false);
            let is_ets = relative.ends_with(".ets");
            let is_common = relative == "component/common.d.ts";
            if let Ok(content) = std::fs::read_to_string(&file) {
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
                let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(&file, &content, 99, script_kind, components, String::new(), String::new(), Vec::new());
                if let Some(parse_started) = parse_started {
                    self.statistics.count("sdk.parse_ms", parse_started.elapsed().as_millis() as u64);
                }
                crate::base::position::clear_line_starts_cache();
                let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None);
                let this_type_id = self.registry.class_type_id(&dflt_sig, None);
                let build_started = self.statistics.is_enabled().then(std::time::Instant::now);
                build_ark_file(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ast, root, &utf16, &mut ark_file, this_type_id);
                if let Some(build_started) = build_started {
                    self.statistics.count("sdk.build_ms", build_started.elapsed().as_millis() as u64);
                }
                if let Some(reg_file) = self.registry.file_sig_canonicalizer.get_model(ark_file.get_file_sig_id() as usize) {
                    for &id in reg_file.get_top_class_sig_ids() {
                        std::sync::Arc::make_mut(&mut ark_file.top_class_sig_ids).insert(id);
                    }
                }
                if !self.options.save_source_code_by_default {
                    ark_file.clear_source_code();
                }
                self.registry.register_file(ark_file.get_file_sig_id(), ark_file.clone());
                if crate::sdk::is_global_path(&file, &self.options.sdk_global_folders) {
                    let global_started = self.statistics.is_enabled().then(std::time::Instant::now);
                    crate::sdk::load_global_api(&mut self.registry, &ark_file);
                    if let Some(global_started) = global_started {
                        self.statistics.count("sdk.global_ms", global_started.elapsed().as_millis() as u64);
                    }
                }
                if is_common {
                    if let Some(crate::common::registry::SdkGlobal::Class(common_cid)) = crate::sdk::get_sdk_global(&self.registry, "CommonMethod") {
                        if let Some(mut common_cls) = self.registry.class_sig_canonicalizer.get_model(common_cid as usize).cloned() {
                            let void_id = self.registry.void_type_id();
                            let sub = crate::model::ark_signature::MethodSubSignature::new(crate::model::builder::ark_signature_builder::COMPONENT_POP_FUNCTION, Vec::new(), void_id, false);
                            let sig = crate::model::ark_signature::MethodSignature::new(common_cid, sub, None);
                            let mut mtd = crate::model::ark_method::ArkMethod::new(common_cid);
                            mtd.set_implementation_signature(&mut self.registry, sig);
                            mtd.set_generated(true);
                            common_cls.add_method(&mut self.registry, &mtd);
                            self.registry.register_class(common_cid, common_cls);
                        }
                    }
                }
            }
        }
    }

    fn pre_register_components(&mut self, config: &SceneConfig) {
        for project_file in config.get_project_files() {
            let ext = extname(project_file);
            if !self.options.support_file_exts.iter().any(|e| e == &ext) {
                continue;
            }
            let relative = path_relative(&self.real_project_dir, project_file);
            if relative.starts_with("..") || Path::new(&relative).is_absolute() {
                continue;
            }
            let source_text = match std::fs::read_to_string(project_file) {
                Ok(t) => t,
                Err(_) => continue,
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
            let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(project_file, &source_text, 99, script_kind, components, String::new(), styles_type, extend_components);
            crate::base::position::clear_line_starts_cache();
            let utf16: Vec<u16> = source_text.encode_utf16().collect();
            let statements = ast.get(root).nodes_field("statements");
            for &child in &statements {
                if !matches!(ast.get(child).kind, 264 | 265) {
                    continue;
                }
                let decorators = crate::model::builder::builder_utils::build_decorators(&ast, child, &utf16);
                if !decorators.iter().any(|d| crate::model::ark_base_model::COMPONENT_DECORATORS.contains(&d.get_kind())) {
                    continue;
                }
                let name = ast.get(child).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("")).unwrap_or("");
                if name.is_empty() || name.starts_with('%') {
                    continue;
                }
                self.registry.custom_component_map.insert(name.to_string(), ClassSignature::new(name, 0, None));
            }
        }
    }

    fn try_build_project_file(&mut self, project_file: &str) -> crate::error::Result<()> {
        let ext = extname(project_file);
        if !self.options.support_file_exts.iter().any(|e| e == &ext) {
            return Ok(());
        }
        let relative = path_relative(&self.real_project_dir, project_file);
        if relative.starts_with("..") || Path::new(&relative).is_absolute() {
            return Ok(());
        }
        let sig = FileSignature::new(&self.project_name, &relative);
        let existing = self.registry.file_sig_canonicalizer.get_existing_id(&sig);
        if existing >= 0 && self.registry.file_sig_canonicalizer.get_model(existing as usize).is_some() {
            return Ok(());
        }
        let source_text = std::fs::read_to_string(project_file).map_err(|error| crate::error::ArkError::Io(format!("cannot read {project_file}: {error}")))?;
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
        let parse_started = std::time::Instant::now();
        let parsed = arkanalyzer_parser::parser::parse_with_full_options_result(project_file, &source_text, 99, script_kind, components, String::new(), styles_type, extend_components);
        crate::common::build_counters::add("project.parse", parse_started.elapsed().as_nanos() as u64);
        for diagnostic in &parsed.diagnostics {
            self.parse_diagnostics.push(ParseDiagnosticRecord {
                file_path: project_file.to_string(),
                start: diagnostic.start,
                end: diagnostic.end,
                code: diagnostic.code.to_string(),
                message: diagnostic.message.to_string(),
            });
        }
        if let Some(diagnostic) = parsed.diagnostics.first() {
            if !self.tolerant_parse {
                return Err(crate::error::ArkError::Parse(format!(
                    "{}:{}:{}: {} ({})",
                    project_file, diagnostic.start, diagnostic.end, diagnostic.message, diagnostic.code
                )));
            }
            self.syntax_error_file_paths.push(project_file.to_string());
        }
        let (ast, root) = parsed.into_parts();
        crate::base::position::clear_line_starts_cache();
        let utf16: Vec<u16> = source_text.encode_utf16().collect();
        let mut ark_file = ArkFile::new(get_file_language(project_file));
        ark_file.set_file_path(project_file);
        ark_file.set_project_dir(&self.real_project_dir);
        if self.options.save_source_code_by_default {
            ark_file.set_source_code(&source_text);
        }
        ark_file.set_line_starts(crate::base::position::build_line_starts(&utf16));
        ark_file.set_file_signature(&mut self.registry, &sig);
        let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None);
        let this_type_id = self.registry.class_type_id(&dflt_sig, None);
        self.registry.defer_class_bodies = true;
        self.registry.defer_function_bodies = true;
        self.registry.building_project_file = true;
        let file_started = std::time::Instant::now();
        build_ark_file(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ast, root, &utf16, &mut ark_file, this_type_id);
        crate::common::build_counters::add("project.file", file_started.elapsed().as_nanos() as u64);
        self.registry.building_project_file = false;
        self.registry.defer_class_bodies = false;
        self.registry.defer_function_bodies = false;
        if self.options.enable_method_body_build {
            let body_started = std::time::Instant::now();
            self.build_default_method_body(&ast, root, &utf16, &mut ark_file, this_type_id);
            crate::common::build_counters::add("project.default_body", body_started.elapsed().as_nanos() as u64);
        }
        let deferred_started = std::time::Instant::now();
        let deferred_functions = std::mem::take(&mut self.registry.deferred_function_bodies);
        if !deferred_functions.is_empty() {
            if let Some(mut default_cls) = ark_file.get_default_class(&self.registry) {
                for (node, mut mtd) in deferred_functions {
                    crate::model::builder::ark_method_builder::build_deferred_method_body(
                        &mut self.registry,
                        &mut self.ir_arena,
                        &mut self.cfgs,
                        &ast,
                        node,
                        &utf16,
                        &mut default_cls,
                        this_type_id,
                        &mut mtd,
                    );
                }
                self.registry.register_class(default_cls.get_class_sig_id(), default_cls.clone());
            }
        }
        crate::common::build_counters::add("project.deferred", deferred_started.elapsed().as_nanos() as u64);
        let class_bodies_started = std::time::Instant::now();
        crate::model::builder::ark_class_builder::build_deferred_class_bodies(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ast, &utf16);
        crate::common::build_counters::add("project.class_bodies", class_bodies_started.elapsed().as_nanos() as u64);
        ark_file.set_project_file(true);
        if let Some(reg_file) = self.registry.file_sig_canonicalizer.get_model(ark_file.get_file_sig_id() as usize) {
            for &id in reg_file.get_top_class_sig_ids() {
                std::sync::Arc::make_mut(&mut ark_file.top_class_sig_ids).insert(id);
            }
            if reg_file.anonymous_class_number > ark_file.anonymous_class_number {
                ark_file.anonymous_class_number = reg_file.anonymous_class_number;
            }
        }
        let metadata_started = std::time::Instant::now();
        crate::model::builder::metadata_builder::attach_file_metadata(&mut self.registry, &ark_file, &source_text, &self.options);
        crate::common::build_counters::add("project.metadata", metadata_started.elapsed().as_nanos() as u64);
        if !self.options.save_source_code_by_default {
            ark_file.clear_source_code();
        }
        self.registry.register_file(ark_file.get_file_sig_id(), ark_file.clone());
        self.built_file_order.push(ark_file.get_file_sig_id());
        Ok(())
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
        let body = crate::model::ark_body::ArkBody::new(locals, cfg_id);
        method.set_body(body);
        method.captured_globals = globals;
        self.registry.register_method(default_method_sig_id, method);
    }

    pub fn get_syntax_error_file_paths(&self) -> &[String] {
        &self.syntax_error_file_paths
    }

    pub fn get_unhandled_file_paths(&self) -> &[String] {
        &self.unhandled_file_paths
    }

    pub fn unhandled_file_count(&self) -> usize {
        self.unhandled_file_paths.len()
    }

    pub fn get_file(&self, id: i32) -> Option<ArkFile> {
        if id < 0 {
            return None;
        }
        self.registry.file_sig_canonicalizer.get_model(id as usize).cloned()
    }

    /// Returns the file registered under `sig`, mirroring `Scene.getFile(FileSignature)`.
    pub fn get_file_by_sig(&self, sig: &FileSignature) -> Option<ArkFile> {
        let id = self.registry.file_sig_canonicalizer.find_existing_id(sig);
        if id < 0 {
            return None;
        }
        self.get_file(id as i32)
    }

    /// Returns the file whose absolute path equals `path`, or the first file it is a suffix of.
    pub fn get_file_by_path(&self, path: &str) -> Option<ArkFile> {
        let target = absolute_lookup_path(path);
        let mut suffix_match: Option<ArkFile> = None;
        for file in self.get_files().into_iter().chain(self.get_sdk_files()) {
            let file_path = absolute_lookup_path(file.get_absolute_file_path());
            if file_path == target {
                return Some(file);
            }
            if suffix_match.is_none() && file_path.ends_with(&target) {
                suffix_match = Some(file);
            }
        }
        suffix_match
    }

    pub fn get_file_by_name(&self, name: &str) -> Option<ArkFile> {
        self.get_files().into_iter().chain(self.get_sdk_files()).find(|file| file.get_name(&self.registry) == name)
    }

    pub fn get_files(&self) -> Vec<ArkFile> {
        let start = self.registry.first_project_file_sig_id();
        if start < 0 {
            return Vec::new();
        }
        let end = self.registry.file_sig_canonicalizer.size() as i32;
        (start..end).filter_map(|id| self.get_file(id)).collect()
    }

    pub fn get_sdk_files(&self) -> Vec<ArkFile> {
        let end = self.registry.first_project_file_sig_id();
        let end = if end < 0 { self.registry.file_sig_canonicalizer.size() as i32 } else { end };
        (0..end).filter_map(|id| self.get_file(id)).collect()
    }

    pub fn get_class(&self, id: i32) -> Option<ArkClass> {
        if id < 0 {
            return None;
        }
        self.registry.class_sig_canonicalizer.get_model(id as usize).cloned()
    }

    pub fn get_classes(&self) -> Vec<ArkClass> {
        let size = self.registry.class_sig_canonicalizer.size();
        let mut result: Vec<ArkClass> = Vec::new();
        let mut seen: std::collections::HashSet<i32> = std::collections::HashSet::new();
        for id in 0..size {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model(id) else {
                continue;
            };
            if !seen.insert(class.class_sig_id) {
                continue;
            }
            let Some(file) = self.registry.file_sig_canonicalizer.get_model(class.declaring_file_id as usize) else {
                continue;
            };
            if !file.project_file {
                continue;
            }
            result.push(class.clone());
        }
        result
    }

    pub fn get_namespace(&self, id: i32) -> Option<ArkNamespace> {
        if id < 0 {
            return None;
        }
        self.registry.namespace_sig_canonicalizer.get_model(id as usize).cloned()
    }

    pub fn get_namespaces(&self) -> Vec<ArkNamespace> {
        let mut result = Vec::new();
        for file in self.get_files() {
            result.extend(file.get_namespaces(&self.registry));
        }
        result
    }

    /// Returns every project class; equivalent to [`Scene::get_classes`].
    pub fn get_all_classes(&self) -> Vec<ArkClass> {
        self.get_classes()
    }

    /// Returns every method of every project class; equivalent to [`Scene::get_methods`].
    pub fn get_all_methods(&self) -> Vec<ArkMethod> {
        self.get_methods()
    }

    pub fn get_method(&self, id: u32) -> Option<ArkMethod> {
        self.registry.method_sig_canonicalizer.get_model(id as usize).cloned()
    }

    /// Returns every method of the project classes, including compiler-generated
    /// ones, matching `Scene.getMethods()` in the TypeScript implementation.
    pub fn get_methods(&self) -> Vec<ArkMethod> {
        let mut result = Vec::new();
        for class in self.get_classes() {
            result.extend(class.get_methods(&self.registry, true));
        }
        result
    }

    pub fn get_class_with_name(&self, name: &str) -> Option<ArkClass> {
        self.get_classes().into_iter().find(|class| class.get_name(&self.registry) == name)
    }

    pub fn get_method_with_name(&self, name: &str) -> Option<ArkMethod> {
        for class in self.get_classes() {
            if let Some(method) = class.get_method_with_name(&self.registry, name) {
                return Some(method);
            }
        }
        None
    }

    pub fn get_static_method_with_name(&self, name: &str) -> Option<ArkMethod> {
        for class in self.get_classes() {
            if let Some(method) = class.get_static_method_with_name(&self.registry, name) {
                return Some(method);
            }
        }
        None
    }

    pub fn get_namespace_with_name(&self, name: &str) -> Option<ArkNamespace> {
        self.get_namespaces().into_iter().find(|namespace| namespace.get_name(&self.registry) == name)
    }

    /// Resolves a type id into its canonical type data. Accepts both `u32` and
    /// [`crate::base::ids::TypeId`].
    pub fn get_type(&self, type_id: impl Into<crate::base::ids::TypeId>) -> Option<TypeData> {
        self.registry.type_canonicalizer.get(type_id.into().get())
    }

    pub fn get_fields(&self) -> Vec<ArkField> {
        let mut result = Vec::new();
        for class in self.get_classes() {
            result.extend(class.get_fields(&self.registry));
        }
        result
    }

    /// Runs the current best-effort type inference pass.
    ///
    /// This is an initial Rust implementation; it is not yet byte-for-byte
    /// equivalent to the TypeScript inference pipeline.
    pub fn infer_types(&mut self, times: u32) {
        self.statistics.start_stage(STAGE_INFER_TYPES);
        crate::inference::infer_types(self, times);
        self.statistics.record_signature_stats("post-infer", &self.registry);
        self.statistics.end_stage();
    }

    /// Returns the stage statistics report, or `None` when statistics are disabled.
    pub fn statistics_report(&self) -> Option<String> {
        if !self.statistics.is_enabled() {
            return None;
        }
        let mut report = self.statistics.report_text();
        let usage = self.memory_usage();
        report.push_str(&format!(
            "memory: rss {:.1} MB, values {}, stmts {}, cfgs {}, models {}, strings ~{} B\n",
            usage.rss_mb(),
            usage.values,
            usage.stmts,
            usage.cfgs,
            usage.models,
            usage.strings
        ));
        Some(report)
    }

    /// Returns the live size of the scene: process RSS plus arena and model counts.
    ///
    /// `strings` is a coarse estimate (sum of class and method name lengths), which is enough to
    /// spot name bloat without walking every field and type.
    pub fn memory_usage(&self) -> crate::statistics::MemoryUsage {
        let mut models = 0usize;
        let mut strings = 0usize;
        for id in 0..self.registry.class_sig_canonicalizer.size() {
            if let Some(class) = self.registry.class_sig_canonicalizer.get_model(id) {
                models += 1;
                strings += class.get_name(&self.registry).len();
            }
        }
        for id in 0..self.registry.method_sig_canonicalizer.size() {
            if let Some(method) = self.registry.method_sig_canonicalizer.get_model(id) {
                models += 1;
                strings += method.get_name(&self.registry).len();
            }
        }
        models += self.registry.file_sig_canonicalizer.size();
        models += self.registry.field_sig_canonicalizer.size();
        models += self.registry.namespace_sig_canonicalizer.size();
        crate::statistics::MemoryUsage {
            rss_bytes: crate::statistics::current_rss_bytes().unwrap_or(0),
            values: self.ir_arena.values.len(),
            stmts: self.ir_arena.stmts.len(),
            cfgs: self.cfgs.len(),
            models,
            strings,
        }
    }

    /// Removes a file from the file registry; returns whether it was present.
    pub fn remove_file(&mut self, file_sig_id: i32) -> bool {
        if file_sig_id < 0 || self.registry.file_sig_canonicalizer.get_model(file_sig_id as usize).is_none() {
            return false;
        }
        self.registry.file_sig_canonicalizer.remove_model(file_sig_id as usize);
        self.built_file_order.retain(|&id| id != file_sig_id);
        true
    }

    /// Rebuilds the name to class-id index used by the inference passes.
    pub fn rebuild_class_name_index(&mut self) -> usize {
        self.class_name_index.clear();
        self.anonymous_class_names.clear();
        let delimiter = crate::common::consts::ANONYMOUS_CLASS_DELIMITER;
        for id in 0..self.registry.class_sig_canonicalizer.size() {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model(id) else {
                continue;
            };
            let name = class.get_signature(&self.registry).class_name.clone();
            if name.contains(delimiter) {
                self.anonymous_class_names.push((name.clone(), crate::base::ids::ClassId::new(id as i32)));
            }
            self.class_name_index.entry(name).or_default().push(crate::base::ids::ClassId::new(id as i32));
        }
        self.class_name_index.len()
    }

    /// Rebuilds the method-name to signature-id index used by the inference passes.
    pub fn rebuild_method_name_index(&mut self) -> usize {
        self.method_name_index.clear();
        for id in 0..self.registry.method_sig_canonicalizer.size() {
            let Some(signature) = self.registry.method_sig_canonicalizer.get_ref(id) else {
                continue;
            };
            self.method_name_index
                .entry(signature.method_sub_signature.method_name.clone())
                .or_default()
                .push(crate::base::ids::MethodId::new(id as u32));
        }
        self.method_name_index.len()
    }

    pub fn method_ids_by_name(&self, name: &str) -> Option<&Vec<crate::base::ids::MethodId>> {
        self.method_name_index.get(name)
    }

    /// Rebuilds the alias-name to type-id index used during inference.
    pub fn rebuild_type_alias_index(&mut self) -> usize {
        self.type_alias_index = self.registry.type_alias_defs.clone();
        for id in 0..self.registry.type_canonicalizer.size() as u32 {
            if let Some(TypeData::AliasType { alias_name, .. }) = self.registry.type_canonicalizer.get(id) {
                self.type_alias_index.entry(alias_name).or_insert(crate::base::ids::TypeId::new(id));
            }
        }
        self.type_alias_index.len()
    }

    pub fn type_alias_id(&self, name: &str) -> Option<crate::base::ids::TypeId> {
        self.type_alias_index.get(name).copied()
    }

    pub fn class_ids_by_name(&self, name: &str) -> Option<&Vec<crate::base::ids::ClassId>> {
        self.class_name_index.get(name)
    }

    /// Removes a class from its declaring file and from the class registry.
    pub fn remove_class(&mut self, class_sig_id: i32) -> bool {
        let Some(class) = self.get_class(class_sig_id) else {
            return false;
        };
        if class.declaring_file_id >= 0 {
            if let Some(file) = self.registry.file_sig_canonicalizer.get_model_mut(class.declaring_file_id as usize) {
                std::sync::Arc::make_mut(&mut file.top_class_sig_ids).shift_remove(&(class_sig_id as u32));
            }
        }
        if let Some(namespace_id) = class.declaring_namespace_sig_id {
            let name = class.get_name(&self.registry);
            if let Some(ids) = self.registry.class_ns_name_index.get_mut(&(crate::base::ids::NamespaceId::new(namespace_id), name)) {
                ids.retain(|id| id.get() != class_sig_id);
            }
        }
        self.registry.class_sig_canonicalizer.remove_model(class_sig_id as usize);
        self.class_name_index.clear();
        self.anonymous_class_names.clear();
        true
    }

    /// Removes a method from its declaring class and from the method registry.
    pub fn remove_method(&mut self, method_sig_id: u32) -> bool {
        let Some(method) = self.get_method(method_sig_id) else {
            return false;
        };
        let class_id = method.get_declaring_class_id();
        if class_id < 0 {
            self.registry.method_sig_canonicalizer.remove_model(method_sig_id as usize);
            return true;
        }
        let Some(mut class) = self.get_class(class_id) else {
            return false;
        };
        let removed = class.remove_method(&mut self.registry, &method);
        if removed {
            self.registry.class_sig_canonicalizer.set_model(class_id as usize, class);
            self.method_name_index.clear();
        }
        removed
    }

    /// Removes a field from its declaring class and from the field registry.
    pub fn remove_field(&mut self, field_sig_id: i32) -> bool {
        let Some(field) = self.registry.field_sig_canonicalizer.get_model(field_sig_id.max(0) as usize).cloned() else {
            return false;
        };
        let class_id = field.get_declaring_class_id();
        let Some(mut class) = self.get_class(class_id) else {
            return false;
        };
        let removed = class.remove_field(&mut self.registry, &field);
        if removed {
            self.registry.class_sig_canonicalizer.set_model(class_id as usize, class);
        }
        removed
    }

    fn attach_body_traps(&mut self) {
        let mut attached = 0usize;
        for id in 0..self.registry.method_sig_canonicalizer.size() {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model(id) else {
                continue;
            };
            let Some(cfg_id) = method.get_cfg_id() else {
                continue;
            };
            let Some(cfg) = self.cfgs.get(cfg_id as usize) else {
                continue;
            };
            if cfg.traps.is_empty() {
                continue;
            }
            let traps = cfg.traps.clone();
            if let Some(method) = self.registry.method_sig_canonicalizer.get_model_mut(id) {
                if let Some(body) = method.body.as_mut() {
                    body.set_traps(traps);
                    attached += 1;
                }
            }
        }
        if attached > 0 {
            self.registry.method_sig_canonicalizer.shrink_to_fit();
        }
    }

    /// Trims model and IR indexes after the scene stops being mutated.
    pub fn compact_occupied_memory(&mut self) {
        for cfg in &mut self.cfgs {
            cfg.blocks.shrink_to_fit();
            cfg.stmt_to_block.shrink_to_fit();
            cfg.block_order.shrink_to_fit();
        }
        self.cfgs.shrink_to_fit();
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.stmts.shrink_to_fit();
        self.built_file_order.shrink_to_fit();
        for file_id in 0..self.registry.file_sig_canonicalizer.size() {
            if let Some(file) = self.registry.file_sig_canonicalizer.get_model_mut(file_id) {
                file.compact_occupied_memory();
            }
        }
        for class_id in 0..self.registry.class_sig_canonicalizer.size() {
            if let Some(class) = self.registry.class_sig_canonicalizer.get_model_mut(class_id) {
                class.compact_occupied_memory();
            }
        }
        self.registry.file_sig_canonicalizer.shrink_to_fit();
        self.registry.class_sig_canonicalizer.shrink_to_fit();
        self.registry.method_sig_canonicalizer.shrink_to_fit();
        self.registry.field_sig_canonicalizer.shrink_to_fit();
        self.registry.namespace_sig_canonicalizer.shrink_to_fit();
        self.registry.type_canonicalizer.shrink_to_fit();
    }

    pub fn build_def_use_chains(&mut self) {
        for cfg in self.cfgs.iter_mut() {
            cfg.build_def_use_chains(&self.ir_arena, &mut self.registry);
        }
    }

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

    pub fn get_module(&self, module_id: i32) -> Option<&crate::model::ark_module::ArkModule> {
        if module_id < 0 {
            return None;
        }
        self.modules.get(module_id as usize)
    }

    pub fn get_module_mut(&mut self, module_id: i32) -> Option<&mut crate::model::ark_module::ArkModule> {
        if module_id < 0 {
            return None;
        }
        self.modules.get_mut(module_id as usize)
    }

    pub fn get_module_count(&self) -> usize {
        self.modules.len()
    }

    pub fn get_module_id_by_path(&self, module_path: &str) -> Option<i32> {
        self.module_path_to_id.get(module_path).copied()
    }

    pub fn get_module_by_path(&self, module_path: &str) -> Option<&crate::model::ark_module::ArkModule> {
        self.get_module_id_by_path(module_path).and_then(|module_id| self.get_module(module_id))
    }

    pub fn build_module_dep_graph(&mut self) -> &crate::graph::module_dep_graph::ModuleDepGraph {
        let mut graph = crate::graph::module_dep_graph::ModuleDepGraph::new();
        for (index, module) in self.modules.iter().enumerate() {
            graph.add_module(index as i32, module.clone());
        }
        crate::module_builder::link_module_dependencies(&mut graph);
        self.module_dep_graph = Some(graph);
        self.module_dep_graph.as_ref().expect("module dependency graph")
    }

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
            if let Some(module_id) = owner {
                if let Some(module) = self.modules.get_mut(module_id as usize) {
                    module.add_file(file.get_file_sig_id());
                    module.set_load_state(crate::model::ark_module::LOAD_STATE_BODIES);
                    assigned += 1;
                }
            }
        }
        assigned
    }

    pub fn dispose_module(&mut self, module_id: i32) -> usize {
        let Some(module) = self.modules.get(module_id as usize).cloned() else {
            return 0;
        };
        let mut released = 0;
        for &file_id in module.get_file_sig_ids() {
            let Some(file) = self.get_file(file_id) else {
                continue;
            };
            for &class_id in file.get_top_class_sig_ids() {
                if let Some(class) = self.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                    for method in class.get_methods(&self.registry, true) {
                        if let Some(method_id) = method.get_method_sig_id() {
                            self.registry.method_sig_canonicalizer.remove_model(method_id as usize);
                        }
                    }
                }
                self.registry.class_sig_canonicalizer.remove_model(class_id as usize);
            }
            self.registry.file_sig_canonicalizer.remove_model(file_id as usize);
            released += 1;
        }
        if let Some(slot) = self.modules.get_mut(module_id as usize) {
            slot.clear_files();
            slot.set_load_state(crate::model::ark_module::LOAD_STATE_NOT_LOADED);
        }
        if released > 0 {
            self.rebuild_class_name_index();
            self.rebuild_method_name_index();
        }
        released
    }

    pub fn dispose_all_modules(&mut self) -> usize {
        let module_ids: Vec<i32> = (0..self.modules.len() as i32).collect();
        let released: usize = module_ids.into_iter().map(|module_id| self.dispose_module(module_id)).sum();
        if released > 0 {
            self.compact_occupied_memory();
        }
        released
    }

    pub fn clear(&mut self) {
        *self = Scene::new();
    }
}

#[derive(Clone, Debug, Default)]
pub struct ModuleBuildOptions {
    pub dispose_modules: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ModuleBuildStats {
    pub module_id: i32,
    pub module_name: String,
    pub files_built: usize,
    pub files_disposed: usize,
}

impl Scene {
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
            for project_file in &module_files {
                if let Err(_error) = self.try_build_project_file(project_file) {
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
                if let Some(file_id) = file_id {
                    if let Some(module) = self.modules.get_mut(module_id as usize) {
                        module.add_file(file_id);
                        module.set_load_state(crate::model::ark_module::LOAD_STATE_BODIES);
                    }
                }
            }
        }
        self.statistics.end_stage();
        self.statistics.start_stage(STAGE_BUILDER_BODIES);
        self.lower_closures();
        self.update_or_add_default_constructors();
        self.attach_body_traps();
        for cfg in &mut self.cfgs {
            cfg.cache_starting_block();
            cfg.stmt_to_block.clear();
            cfg.stmt_to_block.shrink_to_fit();
            cfg.block_remap.clear();
            cfg.block_remap.shrink_to_fit();
            cfg.for_of_spliced.clear();
            cfg.for_of_spliced.shrink_to_fit();
            cfg.blocks.shrink_to_fit();
            cfg.block_order.shrink_to_fit();
        }
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.stmts.shrink_to_fit();
        self.cfgs.shrink_to_fit();
        crate::inference::resolve_export_aliases(self);
        crate::inference::expand_export_all(self);
        crate::inference::resolve_unclear_constructors(self);
        crate::inference::resolve_alias_new_exprs(self);
        crate::inference::hydrate_invoke_signatures(self);
        self.statistics.record_signature_stats("post-build", &self.registry);
        self.statistics.end_stage();
        self.statistics.end_stage();
        if options.dispose_modules {
            for entry in stats.iter_mut() {
                entry.files_disposed = self.dispose_module(entry.module_id);
            }
        }
        stats
    }

    pub fn prepare_modules(&mut self, project_dir: &str) {
        if self.modules.is_empty() {
            for module in crate::module_builder::discover_project_modules(std::path::Path::new(project_dir)) {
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

fn absolute_lookup_path(path: &str) -> String {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical.to_string_lossy().replace('\\', "/");
    }
    path.replace('\\', "/")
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
