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
    pub(super) fn update_or_add_default_constructors(&mut self) {
        self.update_or_add_default_constructors_scoped(None);
    }

    fn update_or_add_default_constructors_scoped(&mut self, scope: Option<&std::collections::HashSet<u32>>) {
        let class_count = self.registry.class_sig_canonicalizer.size();
        for id in 0..class_count {
            if scope.is_some_and(|scope| !scope.contains(&(id as u32))) {
                continue;
            }
            self.update_or_add_default_constructor_class(id);
        }
    }

    pub(super) fn update_or_add_default_constructors_for(&mut self, class_ids: &[u32]) {
        for &id in class_ids {
            self.update_or_add_default_constructor_class(id as usize);
        }
    }

    fn update_or_add_default_constructor_class(&mut self, id: usize) {
        let mut cls = match self.registry.class_sig_canonicalizer.get_model(id).cloned() {
            Some(c) => c,
            None => return,
        };
        let file_id = cls.get_declaring_file_id();
        let is_library = if file_id >= 0 {
            self.registry.file_sig_canonicalizer.get_model(file_id as usize).map(|f| !f.is_project_file()).unwrap_or(true)
        } else {
            true
        };
        let mut super_visited = std::collections::HashSet::new();
        crate::frontend::arkts::builder::ark_method_builder::ensure_super_constructors(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &cls, &mut super_visited);
        if crate::frontend::arkts::builder::ark_method_builder::need_default_constructor(&self.registry, &cls, is_library) {
            crate::frontend::arkts::builder::ark_method_builder::build_default_constructor(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &mut cls);
            self.registry.register_class(cls.get_class_sig_id(), cls.clone());
        }
        if cls.is_default_ark_class(&self.registry) {
            return;
        }
        if let Some(ctor) = cls.get_method_with_name(&self.registry, crate::base::names::source::CONSTRUCTOR_NAME) {
            crate::frontend::arkts::builder::ark_method_builder::replace_super_2_constructor(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ctor, &cls);
            crate::frontend::arkts::builder::ark_method_builder::add_init_in_constructor(&mut self.registry, &mut self.ir_arena, &mut self.cfgs, &ctor, &cls);
        }
    }
}
