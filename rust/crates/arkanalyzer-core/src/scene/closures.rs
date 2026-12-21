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
use super::modules::StreamingBuildState;
use crate::registry::Registry;

struct LexicalEnvRefs<'a> {
    pub(super) base_locals: &'a crate::model::ark_body::LocalMap,
    pub(super) outer_captured: &'a indexmap::IndexMap<crate::base::ir::SharedStr, u32>,
    pub(super) nested_by_outer: &'a std::collections::HashMap<u32, Vec<u32>>,
}

struct ClosureTypeUpdates<'a> {
    pub(super) func_type_updates: &'a mut std::collections::HashMap<i32, u32>,
    pub(super) type_updates: &'a mut std::collections::HashMap<i32, u32>,
}

impl Scene {
    pub(super) fn lower_closures(&mut self) {
        self.lower_closures_scoped(None);
    }

    fn lower_closures_scoped(&mut self, scope: Option<&std::collections::HashSet<u32>>) {
        let method_count = self.registry.method_sig_canonicalizer.size();
        let mut closure_func_type_updates: std::collections::HashMap<i32, u32> = std::collections::HashMap::new();
        let mut closure_type_updates: std::collections::HashMap<i32, u32> = std::collections::HashMap::new();
        let mut nested_by_outer: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
        let mut outer_of: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut seen_nested_ids: std::collections::HashSet<u32> = std::collections::HashSet::new();
        for nid in 1..method_count {
            let Some(m) = self.registry.method_sig_canonicalizer.get_model(nid) else {
                continue;
            };
            let Some(oid) = m.get_outer_method_sig_id() else {
                continue;
            };
            // Overload declarations/aliases can repeat the same nested method (same
            // method sig id); inject the lexical-env parameter only once per method.
            let unique = m.get_method_sig_id().map(|sid| seen_nested_ids.insert(sid)).unwrap_or(true);
            if unique {
                nested_by_outer.entry(oid).or_default().push(nid as u32);
            }
            outer_of.insert(nid as u32, oid);
        }
        for id in 1..method_count {
            if outer_of.contains_key(&(id as u32)) {
                continue;
            }
            if scope.is_some_and(|scope| !scope.contains(&(id as u32))) {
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
            let empty_captured = indexmap::IndexMap::new();
            let outer_captured = outer.captured_globals.as_deref().unwrap_or(&empty_captured);
            let refs = LexicalEnvRefs {
                base_locals: &outer_locals,
                outer_captured,
                nested_by_outer: &nested_by_outer,
            };
            let mut updates = ClosureTypeUpdates {
                func_type_updates: &mut closure_func_type_updates,
                type_updates: &mut closure_type_updates,
            };
            for nid in nested_ids {
                closures_index = self.build_lexical_env(nid, outer_sig_id, &refs, closures_index, &mut updates);
            }
        }
        self.update_closure_field_types(&closure_func_type_updates);
        self.update_closure_return_types_from(&closure_type_updates, 1);
        self.update_closure_value_types_from(&closure_func_type_updates, 0);
        self.reorganize_captured_globals_from(0);
    }

    pub(super) fn lower_closures_streaming(&mut self, state: &mut StreamingBuildState, scope_methods: &[u32]) {
        let method_count = self.registry.method_sig_canonicalizer.size();
        let closure = &mut state.closure;
        for nid in closure.methods_scanned.max(1)..method_count {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model(nid) else {
                continue;
            };
            let Some(outer_id) = method.get_outer_method_sig_id() else {
                continue;
            };
            let unique = method.get_method_sig_id().map(|sid| closure.seen_nested_sig_ids.insert(sid)).unwrap_or(true);
            if unique {
                closure.nested_by_outer.entry(outer_id).or_default().push(nid as u32);
            }
            closure.outer_methods.insert(nid as u32);
        }
        closure.methods_scanned = method_count;
        let mut closure_func_type_updates: std::collections::HashMap<i32, u32> = std::collections::HashMap::new();
        let mut closure_type_updates: std::collections::HashMap<i32, u32> = std::collections::HashMap::new();
        let nested_by_outer = &state.closure.nested_by_outer;
        let outer_methods = &state.closure.outer_methods;
        for &id in scope_methods {
            if id == 0 || outer_methods.contains(&id) {
                continue;
            }
            let outer = match self.registry.method_sig_canonicalizer.get_model(id as usize).cloned() {
                Some(method) => method,
                None => continue,
            };
            let outer_sig_id = match outer.get_method_sig_id() {
                Some(sig_id) => sig_id,
                None => continue,
            };
            let outer_locals = match outer.get_body() {
                Some(body) => body.get_locals().clone(),
                None => continue,
            };
            let nested_ids: Vec<u32> = nested_by_outer.get(&outer_sig_id).cloned().unwrap_or_default();
            let mut closures_index = 0u32;
            let empty_captured = indexmap::IndexMap::new();
            let outer_captured = outer.captured_globals.as_deref().unwrap_or(&empty_captured);
            let refs = LexicalEnvRefs {
                base_locals: &outer_locals,
                outer_captured,
                nested_by_outer,
            };
            let mut updates = ClosureTypeUpdates {
                func_type_updates: &mut closure_func_type_updates,
                type_updates: &mut closure_type_updates,
            };
            for nid in nested_ids {
                closures_index = self.build_lexical_env(nid, outer_sig_id, &refs, closures_index, &mut updates);
            }
        }
        self.update_closure_field_types(&closure_func_type_updates);
        self.update_closure_return_types_from(&closure_type_updates, state.method_mark.max(1));
        self.update_closure_value_types_from(&closure_func_type_updates, state.value_mark);
        self.reorganize_captured_globals_from(state.method_mark);
    }

    /// TS's `BodyBuilder.handleGlobalAndClosure` / `reorganizeGlobalAndLocal` removes the
    /// method's globals from its locals once closure captures have been injected. Nested
    /// methods keep closure captures as locals and drop them from `captured_globals`;
    /// every other captured global stays a global and is no longer listed as a local.
    fn reorganize_captured_globals_from(&mut self, start: usize) {
        let count = self.registry.method_sig_canonicalizer.size();
        for id in start..count {
            let Some(method) = self.registry.method_sig_canonicalizer.get_model(id).cloned() else {
                continue;
            };
            let Some(captured) = method.captured_globals.as_deref().cloned() else {
                continue;
            };
            let Some(body) = method.get_body() else {
                continue;
            };
            let closure_names: std::collections::HashSet<String> = method
                .get_signature(&self.registry)
                .and_then(|signature| signature.method_sub_signature.parameters.first())
                .and_then(|parameter| match self.registry.type_canonicalizer.get(parameter.type_id) {
                    Some(crate::base::r#type::TypeData::LexicalEnv { closures, .. }) => Some(closures.iter().map(|(name, _)| name.clone()).collect()),
                    _ => None,
                })
                .unwrap_or_default();
            let mut locals = body.get_locals().clone();
            for name in captured.keys().filter(|name| !closure_names.contains(name.as_str())) {
                locals.shift_remove(&self.ir_arena.strings, name.as_str());
            }
            locals.shrink_to_fit();
            let mut remaining = captured;
            remaining.retain(|name, _| !closure_names.contains(name.as_str()));
            remaining.shrink_to_fit();
            if locals.len() == body.get_locals().len() && remaining.len() == method.captured_globals.as_deref().map_or(0, |captured| captured.len()) {
                continue;
            }
            let mut new_body = body.clone();
            new_body.locals = locals;
            let mut updated = method.clone();
            updated.set_body(new_body);
            updated.captured_globals = (!remaining.is_empty()).then(|| Box::new(remaining));
            self.registry.register_method(id as u32, updated);
        }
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

    fn update_closure_value_types_from(&mut self, updates: &std::collections::HashMap<i32, u32>, start: usize) {
        if updates.is_empty() {
            return;
        }
        let count = self.ir_arena.values.len();
        let mut changes: Vec<(usize, u32)> = Vec::new();
        for idx in start..count {
            let type_id = match &self.ir_arena.values[idx] {
                crate::base::ir::ValueData::Local(l) => Some(l.type_id),
                crate::base::ir::ValueData::NewArrayExpr { base_type_id, .. } => Some(*base_type_id),
                _ => None,
            };
            let Some(tid) = type_id else {
                continue;
            };
            let new_tid = self.map_closure_type(tid, updates);
            if new_tid != tid {
                changes.push((idx, new_tid));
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

    fn update_closure_return_types_from(&mut self, closure_type_updates: &std::collections::HashMap<i32, u32>, start: usize) {
        if closure_type_updates.is_empty() {
            return;
        }
        let method_count = self.registry.method_sig_canonicalizer.size();
        for id in start.max(1)..method_count {
            let (sig_id, cfg_id) = match self.registry.method_sig_canonicalizer.get_model(id) {
                Some(m) => match (m.get_method_sig_id(), m.get_body().and_then(|b| b.get_cfg())) {
                    (Some(s), Some(c)) => (s, c as usize),
                    _ => continue,
                },
                None => continue,
            };
            let Some(cfg) = self.cfgs.get(cfg_id) else {
                crate::dfx::build_counters::add("closure.stale_cfg", 1);
                continue;
            };
            let stmt_ids: Vec<_> = cfg.blocks.iter().flat_map(|b| b.stmts.iter().copied()).collect();
            let mut new_return: Option<u32> = None;
            for sid in stmt_ids {
                new_return = self.update_return_value_type_for_stmt(sid, closure_type_updates).or(new_return);
            }
            self.apply_closure_return_type(sig_id, new_return);
        }
    }

    fn update_return_value_type_for_stmt(&mut self, sid: crate::base::ir::StmtId, closure_type_updates: &std::collections::HashMap<i32, u32>) -> Option<u32> {
        let crate::base::ir::StmtKind::Return { op } = self.ir_arena.stmt(sid).kind else {
            return None;
        };
        let crate::base::ir::ValueData::Local(l) = self.ir_arena.value(op) else {
            return None;
        };
        let Some(crate::base::r#type::TypeData::Function { method_sig_id, .. }) = self.registry.type_canonicalizer.get(l.type_id) else {
            return None;
        };
        let &closure_t = closure_type_updates.get(&method_sig_id)?;
        if let crate::base::ir::ValueData::Local(lm) = self.ir_arena.value_mut(op) {
            lm.type_id = closure_t;
        }
        Some(closure_t)
    }

    fn apply_closure_return_type(&mut self, sig_id: u32, closure_t: Option<u32>) {
        let Some(closure_t) = closure_t else {
            return;
        };
        if let Some(sig) = self.registry.method_sig_canonicalizer.get_mut(sig_id as usize) {
            sig.method_sub_signature.return_type_id = closure_t;
        }
    }

    fn install_lexical_env(
        &mut self,
        nested: &mut crate::model::ark_method::ArkMethod,
        closure_name: &str,
        captured: &[(String, u32)],
        parent_id: u32,
        updates: &mut ClosureTypeUpdates<'_>,
    ) -> Option<u32> {
        let nested_sig = nested.get_signature(&self.registry).cloned()?;
        let closure_type_id = self.registry.lexical_env_type_id(&nested_sig, captured.to_vec());
        let closure_local = self.ir_arena.add_named_local(closure_name, closure_type_id);
        let old_id = nested.get_method_sig_id();
        let new_nested_id = self.inject_closure_param(nested, closure_name, closure_type_id, captured)?;
        let old_id = old_id?;
        self.update_outer_call_sites(parent_id, old_id, new_nested_id, closure_local);
        if let Some(new_sig) = self.registry.method_sig_canonicalizer.get(new_nested_id as usize) {
            let new_func_type = self.registry.function_type_id(&new_sig, None);
            updates.func_type_updates.insert(old_id as i32, new_func_type);
            let closure_t = self.registry.closure_type_id(&new_sig, None, closure_type_id);
            updates.type_updates.insert(old_id as i32, closure_t);
        }
        Some(new_nested_id)
    }

    fn build_lexical_env(&mut self, nid: u32, parent_id: u32, refs: &LexicalEnvRefs<'_>, mut index: u32, updates: &mut ClosureTypeUpdates<'_>) -> u32 {
        let mut nested = match self.registry.method_sig_canonicalizer.get_model(nid as usize).cloned() {
            Some(m) => m,
            None => return index,
        };
        let mut all_nested_locals = refs.outer_captured.clone();
        let captured: Vec<(String, u32)> = self.find_closures_used_in_nested(nid, refs.base_locals, &mut all_nested_locals, refs.nested_by_outer);
        let mut current_id = nid;
        if !captured.is_empty() {
            let closure_name = format!("{}{}", crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX, index);
            index += 1;
            if let Some(new_nested_id) = self.install_lexical_env(&mut nested, &closure_name, &captured, parent_id, updates) {
                current_id = new_nested_id;
            }
        }
        let child_ids: Vec<u32> = refs.nested_by_outer.get(&nid).cloned().unwrap_or_default();
        if !child_ids.is_empty() {
            let new_base_locals = nested.get_body().map(|b| b.get_locals().clone()).unwrap_or_default();
            let new_outer_captured = if captured.is_empty() {
                nested.captured_globals.as_deref().cloned().unwrap_or_default()
            } else {
                indexmap::IndexMap::new()
            };
            let child_refs = LexicalEnvRefs {
                base_locals: &new_base_locals,
                outer_captured: &new_outer_captured,
                nested_by_outer: refs.nested_by_outer,
            };
            for cid in child_ids {
                index = self.build_lexical_env(cid, current_id, &child_refs, index, updates);
            }
        }
        index
    }

    fn find_closures_used_in_nested(
        &self,
        nid: u32,
        base_locals: &crate::model::ark_body::LocalMap,
        all_nested_locals: &mut indexmap::IndexMap<crate::base::ir::SharedStr, u32>,
        nested_by_outer: &std::collections::HashMap<u32, Vec<u32>>,
    ) -> Vec<(String, u32)> {
        let nested = match self.registry.method_sig_canonicalizer.get_model(nid as usize) {
            Some(m) => m,
            None => return Vec::new(),
        };
        let mut res: Vec<(String, u32)> = Vec::new();
        if let Some(captured) = nested.captured_globals.as_deref() {
            for (name, _) in captured
                .iter()
                .filter(|(name, _)| !all_nested_locals.contains_key(name.as_str()) && base_locals.contains_key(&self.ir_arena.strings, name.as_str()))
            {
                res.push((name.as_str().to_string(), *base_locals.get(&self.ir_arena.strings, name.as_str()).unwrap()));
            }
        }
        let child_ids: Vec<u32> = nested_by_outer.get(&nid).cloned().unwrap_or_default();
        if !child_ids.is_empty() {
            let nested_locals = nested.get_body().map(|b| b.get_locals().clone()).unwrap_or_default();
            for cid in child_ids {
                all_nested_locals.extend(nested_locals.iter(&self.ir_arena.strings).map(|(name, value)| (crate::base::ir::SharedStr::from(name), *value)));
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
            let Some(new_type) = mapped(&self.registry, type_id) else {
                continue;
            };
            if let Some(fs) = self.registry.field_sig_canonicalizer.get_mut(id) {
                fs.type_id = new_type;
            }
        }
        let temp_count = self.registry.temp_field_sig_canonicalizer.total_registered();
        for id in 0..temp_count {
            let type_id = match self.registry.temp_field_sig_canonicalizer.get(id) {
                Some(s) => s.type_id,
                None => continue,
            };
            let Some(new_type) = mapped(&self.registry, type_id) else {
                continue;
            };
            if let Some(fs) = self.registry.temp_field_sig_canonicalizer.get_mut(id) {
                fs.type_id = new_type;
            }
        }
    }

    fn inject_closure_param(&mut self, nested: &mut crate::model::ark_method::ArkMethod, closure_name: &str, closure_type_id: u32, captured: &[(String, u32)]) -> Option<u32> {
        self.add_closure_parameter_to_signature(nested, closure_name, closure_type_id)?;
        let body = nested.get_body()?.clone();
        let cfg_id = body.get_cfg()? as usize;
        let closure_local = self.ir_arena.add_named_local(closure_name, closure_type_id);
        let param_ref = self.ir_arena.add_value(crate::base::ir::ValueData::ParameterRef {
            index: 0,
            param_type_id: closure_type_id,
        });
        let param_assign = self.ir_arena.add_stmt(crate::base::ir::StmtKind::Assign {
            left: closure_local,
            right: param_ref,
        });
        let (captured_locals, closure_reads) = self.bind_closure_captures(&body, closure_local, captured);
        self.rewrite_closure_start_block(cfg_id, param_assign, &closure_reads)?;
        self.finish_closure_body(nested, &body, cfg_id, closure_local, captured_locals)
    }

    fn add_closure_parameter_to_signature(&mut self, nested: &mut crate::model::ark_method::ArkMethod, closure_name: &str, closure_type_id: u32) -> Option<()> {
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
        new_sub.parameters.insert(0, closure_param.clone());
        let new_sig = crate::model::ark_signature::MethodSignature::new(old_sig.declaring_class_sig_id, new_sub, old_sig.declaring_class_temp_sig_id);
        if let Some(declare_signatures) = nested.get_declare_signatures(&self.registry) {
            let declare_signatures: Vec<crate::model::ark_signature::MethodSignature> = declare_signatures
                .into_iter()
                .map(|signature| {
                    let mut sub = signature.method_sub_signature.clone();
                    sub.parameters.insert(0, closure_param.clone());
                    crate::model::ark_signature::MethodSignature::new(signature.declaring_class_sig_id, sub, signature.declaring_class_temp_sig_id)
                })
                .collect();
            nested.set_declare_signatures(&mut self.registry, declare_signatures);
        }
        nested.set_implementation_signature(&mut self.registry, new_sig);
        Some(())
    }

    fn bind_closure_captures(
        &mut self,
        body: &crate::model::ark_body::ArkBody,
        closure_local: crate::base::ir::ValueId,
        captured: &[(String, u32)],
    ) -> (Vec<(String, crate::base::ir::ValueId)>, Vec<crate::base::ir::StmtId>) {
        let mut closure_reads = Vec::new();
        let mut captured_locals: Vec<(String, crate::base::ir::ValueId)> = Vec::new();
        for (name, captured_local_id) in captured {
            // The lexical-env `closures` payload stays a captured-local value id (PTA and
            // JSON serialize/consume it as a local); the closure field and the captured local
            // still need that outer local's declared type.
            let type_id = match self.ir_arena.value(crate::base::ir::ValueId::from(*captured_local_id)) {
                crate::base::ir::ValueData::Local(local) => local.type_id,
                _ => continue,
            };
            let local: crate::base::ir::ValueId = match body.get_locals().get(&self.ir_arena.strings, name.as_str()) {
                Some(&lid) => {
                    let lid = crate::base::ir::ValueId::from(lid);
                    self.set_local_type_id(lid, type_id);
                    lid
                }
                None => self.ir_arena.add_named_local(name, type_id),
            };
            captured_locals.push((name.clone(), local));
            let field_name_id = self.ir_arena.strings.intern(name);
            let closure_ref = self.ir_arena.add_value(crate::base::ir::ValueData::ClosureFieldRef {
                base: closure_local,
                field_name_id,
                type_id,
            });
            closure_reads.push(self.ir_arena.add_stmt(crate::base::ir::StmtKind::Assign { left: local, right: closure_ref }));
        }
        (captured_locals, closure_reads)
    }

    fn set_local_type_id(&mut self, lid: crate::base::ir::ValueId, type_id: u32) {
        if let crate::base::ir::ValueData::Local(l) = self.ir_arena.value_mut(lid) {
            l.type_id = type_id;
        }
    }

    fn rewrite_closure_start_block(&mut self, cfg_id: usize, param_assign: crate::base::ir::StmtId, closure_reads: &[crate::base::ir::StmtId]) -> Option<()> {
        let Some(cfg) = self.cfgs.get_mut(cfg_id) else {
            crate::dfx::build_counters::add("scene.stale_cfg", 1);
            return None;
        };
        let starting_block = cfg.get_starting_block(&self.ir_arena)?;
        let existing = cfg.blocks[starting_block.get() as usize].stmts.clone();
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
            if !is_param {
                break;
            }
            if let Some(r) = right {
                increment_parameter_ref_index(&mut self.ir_arena, r);
            }
            leading_params.push(s);
            rest_idx = i + 1;
        }
        let mut combined = vec![param_assign];
        combined.extend(leading_params);
        combined.extend(closure_reads.iter().copied());
        combined.extend(existing[rest_idx..].iter().copied());
        cfg.blocks[starting_block.get() as usize].stmts = combined.clone().into();
        cfg.update_stmt_to_block(&mut self.ir_arena, starting_block, &combined);
        if let Some(&first) = combined.first() {
            cfg.set_starting_stmt(first);
        }
        Some(())
    }

    fn finish_closure_body(
        &mut self,
        nested: &mut crate::model::ark_method::ArkMethod,
        body: &crate::model::ark_body::ArkBody,
        cfg_id: usize,
        closure_local: crate::base::ir::ValueId,
        captured_locals: Vec<(String, crate::base::ir::ValueId)>,
    ) -> Option<u32> {
        let mut new_locals = body.get_locals().clone();
        if let crate::base::ir::ValueData::Local(local) = self.ir_arena.value(closure_local) {
            new_locals.insert(local.name_id, closure_local.get());
        }
        for (name, lid) in captured_locals {
            let name_id = match self.ir_arena.value(lid) {
                crate::base::ir::ValueData::Local(local) => Some(local.name_id),
                _ => None,
            };
            let name_id = match name_id {
                Some(name_id) => name_id,
                None => self.ir_arena.strings.intern(&name),
            };
            new_locals.insert(name_id, lid.into());
        }
        new_locals.shrink_to_fit();
        let new_body = crate::model::ark_body::ArkBody::new(new_locals, cfg_id as u32);
        nested.set_body(new_body);
        let new_id = nested.get_method_sig_id()?;
        self.registry.register_method(new_id, nested.clone());
        let class_id = nested.get_declaring_class_id();
        if class_id <= 0 {
            return Some(new_id);
        }
        let Some(mut cls) = self.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() else {
            return Some(new_id);
        };
        let name = nested.get_name(&self.registry);
        let is_static = nested.is_static();
        let index = std::sync::Arc::make_mut(if is_static { &mut cls.static_method_name_index } else { &mut cls.method_name_index });
        let typed = crate::base::ids::MethodId::new(new_id).expect("method id is valid");
        index.replace_ids_if_absent(&name, typed);
        self.registry.register_class(class_id, cls);
        Some(new_id)
    }

    fn update_outer_call_sites(&mut self, outer_sig_id: u32, old_nested_id: u32, new_nested_id: u32, closure_local: crate::base::ir::ValueId) {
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
        let Some(cfg) = self.cfgs.get(cfg_id) else {
            crate::dfx::build_counters::add("closure.stale_cfg", 1);
            return;
        };
        let stmt_ids: Vec<_> = cfg.blocks.iter().flat_map(|b| b.stmts.iter().copied()).collect();
        let nested_name = self
            .registry
            .method_sig_canonicalizer
            .get_model(old_nested_id as usize)
            .map(|m| m.get_name(&self.registry))
            .unwrap_or_default();
        let mut assigned_from_nested: std::collections::HashSet<String> = std::collections::HashSet::new();
        for &sid in &stmt_ids {
            let crate::base::ir::StmtKind::Assign { left, right } = &self.ir_arena.stmt(sid).kind else {
                continue;
            };
            let right_name = match self.ir_arena.value(*right) {
                crate::base::ir::ValueData::Local(l) => crate::base::ir::local_str(&self.ir_arena.strings, l),
                _ => "",
            };
            if right_name != nested_name {
                continue;
            }
            let crate::base::ir::ValueData::Local(l) = self.ir_arena.value(*left) else {
                continue;
            };
            assigned_from_nested.insert(crate::base::ir::local_str(&self.ir_arena.strings, l).to_string());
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
                        crate::base::ir::ValueData::Local(l) => crate::base::ir::local_str(&self.ir_arena.strings, l).to_string(),
                        _ => String::new(),
                    });
                    ptr_func_match || sig_match || name_chain_match
                }
                crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } | crate::base::ir::ValueData::StaticInvokeExpr { invoke } => invoke.method_sig_id == old_nested_id as i32,
                _ => false,
            };
            if !matches {
                continue;
            }
            let old_args = match self.ir_arena.value(iv) {
                crate::base::ir::ValueData::PtrInvokeExpr { invoke, .. } | crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } | crate::base::ir::ValueData::StaticInvokeExpr { invoke } => {
                    Some(invoke.args)
                }
                _ => None,
            };
            let Some(old_args) = old_args else {
                continue;
            };
            let mut args = Vec::with_capacity(old_args.len as usize + 1);
            args.push(closure_local);
            args.extend_from_slice(self.ir_arena.invoke_args(old_args));
            let new_args = self.ir_arena.intern_invoke_args(&args);
            if let crate::base::ir::ValueData::PtrInvokeExpr { invoke, .. } | crate::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } | crate::base::ir::ValueData::StaticInvokeExpr { invoke } =
                self.ir_arena.value_mut(iv)
            {
                invoke.method_sig_id = new_nested_id as i32;
                invoke.temp_method_sig_id = None;
                invoke.args = new_args;
            }
        }
        let closure_name_id = match self.ir_arena.value(closure_local) {
            crate::base::ir::ValueData::Local(l) => l.name_id,
            _ => return,
        };
        let mut new_locals = body.get_locals().clone();
        new_locals.insert(closure_name_id, closure_local.get());
        new_locals.shrink_to_fit();
        let new_body = crate::model::ark_body::ArkBody::new(new_locals, cfg_id as u32);
        let mut outer_mut = outer;
        outer_mut.set_body(new_body);
        self.registry.register_method(outer_sig_id, outer_mut);
    }
}

fn increment_parameter_ref_index(arena: &mut crate::base::ir::IrArena, value: crate::base::ir::ValueId) {
    if let crate::base::ir::ValueData::ParameterRef { index, .. } = arena.value_mut(value) {
        *index += 1;
    }
}
