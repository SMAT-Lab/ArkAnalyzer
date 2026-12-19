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

impl Scene {
    /// Removes a file from the file registry; returns whether it was present.
    pub fn remove_file(&mut self, file_sig_id: i32) -> bool {
        if file_sig_id < 0 || self.registry.file_sig_canonicalizer.get_live_model(file_sig_id as usize).is_none() {
            return false;
        }
        self.registry.file_sig_canonicalizer.remove_model(file_sig_id as usize);
        self.built_file_order.retain(|&id| id != file_sig_id);
        true
    }

    /// Removes a class from its declaring file and from the class registry.
    pub fn remove_class(&mut self, class_sig_id: i32) -> bool {
        let Some(class) = self.registry.class_sig_canonicalizer.get_live_model(class_sig_id as usize).cloned() else {
            return false;
        };
        if class.declaring_file_id >= 0 {
            if let Some(file) = self.registry.file_sig_canonicalizer.get_model_mut(class.declaring_file_id as usize) {
                std::sync::Arc::make_mut(&mut file.top_class_sig_ids).shift_remove(&(class_sig_id as u32));
            }
        }
        if let Some(namespace_id) = class.declaring_namespace_sig_id {
            let name = class.get_name(&self.registry);
            if let Some(ids) = self
                .registry
                .class_ns_name_index
                .get_mut(&(crate::base::ids::NamespaceId::new(namespace_id as u32).expect("namespace id is valid"), name))
            {
                ids.retain(|id| id.get() != class_sig_id as u32);
            }
        }
        self.registry.class_sig_canonicalizer.remove_model(class_sig_id as usize);
        self.class_name_index.clear();
        self.anonymous_class_names.clear();
        self.anonymous_class_prefix_index.clear();
        self.class_name_index_until = 0;
        true
    }

    /// Removes a method from its declaring class and from the method registry.
    pub fn remove_method(&mut self, method_sig_id: u32) -> bool {
        let Some(method) = self.registry.method_sig_canonicalizer.get_live_model(method_sig_id as usize).cloned() else {
            return false;
        };
        let class_id = method.get_declaring_class_id();
        if class_id < 0 {
            self.registry.method_sig_canonicalizer.remove_model(method_sig_id as usize);
            return true;
        }
        let Some(mut class) = self.registry.class_sig_canonicalizer.get_live_model(class_id as usize).cloned() else {
            return false;
        };
        let removed = class.remove_method(&mut self.registry, &method);
        if removed {
            self.registry.class_sig_canonicalizer.set_model(class_id as usize, class);
            self.method_name_index.clear();
            self.method_name_index_until = 0;
        }
        removed
    }

    /// Removes a field from its declaring class and from the field registry.
    pub fn remove_field(&mut self, field_sig_id: i32) -> bool {
        let Some(field) = self.registry.field_sig_canonicalizer.get_live_model(field_sig_id.max(0) as usize).cloned() else {
            return false;
        };
        let class_id = field.get_declaring_class_id();
        let Some(mut class) = self.registry.class_sig_canonicalizer.get_live_model(class_id as usize).cloned() else {
            return false;
        };
        let removed = class.remove_field(&mut self.registry, &field);
        if removed {
            self.registry.class_sig_canonicalizer.set_model(class_id as usize, class);
        }
        removed
    }

    pub(super) fn attach_body_traps(&mut self) {
        self.attach_body_traps_from(0);
    }

    pub(super) fn attach_body_traps_from(&mut self, start: usize) {
        let mut attached = 0usize;
        for id in start..self.registry.method_sig_canonicalizer.size() {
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
            let traps = cfg.traps.to_vec();
            let Some(method) = self.registry.method_sig_canonicalizer.get_model_mut(id) else {
                continue;
            };
            let Some(body) = method.get_body_mut() else {
                continue;
            };
            body.set_traps(traps);
            attached += 1;
        }
        if attached > 0 {
            self.registry.method_sig_canonicalizer.shrink_to_fit();
        }
    }

    /// Trims model and IR indexes after the scene stops being mutated.
    pub fn compact_occupied_memory(&mut self) {
        for cfg in &mut self.cfgs {
            cfg.blocks.shrink_to_fit();
            cfg.block_order.shrink_to_fit();
        }
        self.cfgs.shrink_to_fit();
        self.ir_arena.values.shrink_to_fit();
        self.ir_arena.stmts.shrink_to_fit();
        self.ir_arena.finalize_operand_positions();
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
        self.registry.archived_class_methods.shrink_to_fit();
        crate::dfx::statistics::release_free_memory();
    }

    #[doc(alias = "buildDefUseChains")]
    pub fn build_def_use_chains(&mut self) {
        for cfg in self.cfgs.iter_mut() {
            cfg.build_def_use_chains(&self.ir_arena, &mut self.registry);
        }
    }

    pub fn clear(&mut self) {
        *self = Scene::new();
    }
}
