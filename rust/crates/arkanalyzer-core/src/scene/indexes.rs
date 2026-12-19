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
use crate::base::r#type::TypeData;

/// One name's ids: the common single-id case stays inline, the rest sit in one boxed slice.
pub struct NameIds<I> {
    inner: NameIdsInner<I>,
}

enum NameIdsInner<I> {
    One(I),
    Many(Box<[I]>),
}

impl<I: Copy> NameIds<I> {
    fn from_vec(ids: Vec<I>) -> Self {
        if ids.len() == 1 {
            Self { inner: NameIdsInner::One(ids[0]) }
        } else {
            Self {
                inner: NameIdsInner::Many(ids.into_boxed_slice()),
            }
        }
    }

    pub fn as_slice(&self) -> &[I] {
        match &self.inner {
            NameIdsInner::One(id) => std::slice::from_ref(id),
            NameIdsInner::Many(ids) => ids,
        }
    }

    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    pub(crate) fn heap_bytes(&self) -> u64 {
        match &self.inner {
            NameIdsInner::One(_) => 0,
            NameIdsInner::Many(ids) => (ids.len() * std::mem::size_of::<I>()) as u64,
        }
    }
}

impl Scene {
    /// Rebuilds the name to class-id index used by the inference passes.
    pub fn rebuild_local_name_index(&mut self) -> usize {
        self.local_name_index.clear();
        for (id, value) in self.ir_arena.values.iter().enumerate() {
            let crate::base::ir::ValueData::Local(local) = value else {
                continue;
            };
            // First id wins. A repeated name is already in the map; only the first one allocates.
            self.local_name_index.entry(crate::base::ir::local_str(&self.ir_arena.strings, local).to_string()).or_insert(id as u32);
        }
        self.local_name_index.len()
    }

    pub fn rebuild_class_name_index(&mut self) -> usize {
        self.class_name_index = std::collections::HashMap::new();
        self.anonymous_class_names.clear();
        self.anonymous_class_prefix_index.clear();
        self.class_name_index_until = 0;
        self.extend_class_name_index()
    }

    fn extend_class_name_index(&mut self) -> usize {
        let class_count = self.registry.class_sig_canonicalizer.size();
        if self.class_name_index_until == class_count {
            return self.class_name_index.len();
        }
        self.class_name_index = std::collections::HashMap::new();
        let mut buckets: std::collections::HashMap<Box<str>, Vec<crate::base::ids::ClassId>> = std::collections::HashMap::new();
        let mut anonymous_class_names: Vec<crate::base::ids::ClassId> = Vec::new();
        let mut anonymous_class_prefix_index: std::collections::HashMap<String, crate::base::ids::ClassId> = std::collections::HashMap::new();
        for id in 0..class_count {
            let Some(class) = self.registry.class_sig_canonicalizer.get_model(id) else {
                continue;
            };
            let name = class.get_signature(&self.registry).class_name.clone();
            let class_id = crate::base::ids::ClassId::new(id as u32).expect("class id is valid");
            index_anonymous_class(&name, class_id, &mut anonymous_class_names, &mut anonymous_class_prefix_index);
            if let Some(ids) = buckets.get_mut(name.as_str()) {
                ids.push(class_id);
            } else {
                buckets.insert(name.into_boxed_str(), vec![class_id]);
            }
        }
        self.class_name_index = buckets.into_iter().map(|(name, ids)| (name, NameIds::from_vec(ids))).collect();
        self.anonymous_class_names = anonymous_class_names;
        self.anonymous_class_prefix_index = anonymous_class_prefix_index;
        self.class_name_index_until = class_count;
        self.class_name_index.len()
    }

    pub(super) fn ensure_class_name_index(&mut self, late_model: bool) -> usize {
        let class_count = self.registry.class_sig_canonicalizer.size();
        if late_model || self.class_name_index_until > class_count {
            return self.rebuild_class_name_index();
        }
        self.extend_class_name_index()
    }

    /// Rebuilds the method-name to signature-id index used by the inference passes.
    pub fn rebuild_method_name_index(&mut self) -> usize {
        self.method_name_index = std::collections::HashMap::new();
        self.method_name_index_until = 0;
        self.extend_method_name_index()
    }

    fn extend_method_name_index(&mut self) -> usize {
        let method_count = self.registry.method_sig_canonicalizer.size();
        if self.method_name_index_until == method_count {
            return self.method_name_index.len();
        }
        self.method_name_index = std::collections::HashMap::new();
        let mut buckets: std::collections::HashMap<Box<str>, Vec<crate::base::ids::MethodId>> = std::collections::HashMap::new();
        for id in 0..method_count {
            let Some(signature) = self.registry.method_sig_canonicalizer.get_ref(id) else {
                continue;
            };
            let method_id = crate::base::ids::MethodId::new(id as u32).expect("method id is valid");
            let name = signature.method_sub_signature.method_name.as_str();
            if let Some(ids) = buckets.get_mut(name) {
                ids.push(method_id);
            } else {
                buckets.insert(Box::from(name), vec![method_id]);
            }
        }
        self.method_name_index = buckets.into_iter().map(|(name, ids)| (name, NameIds::from_vec(ids))).collect();
        self.method_name_index_until = method_count;
        self.method_name_index.len()
    }

    pub(super) fn ensure_method_name_index(&mut self, late_model: bool) -> usize {
        let method_count = self.registry.method_sig_canonicalizer.size();
        if late_model || self.method_name_index_until > method_count {
            return self.rebuild_method_name_index();
        }
        self.extend_method_name_index()
    }

    pub fn method_ids_by_name(&self, name: &str) -> Option<&[crate::base::ids::MethodId]> {
        self.method_name_index.get(name).map(NameIds::as_slice)
    }

    /// Rebuilds the alias-name to type-id index used during inference.
    pub fn rebuild_type_alias_index(&mut self) -> usize {
        self.type_alias_index = self.registry.type_alias_defs.clone();
        for id in 0..self.registry.type_canonicalizer.size() as u32 {
            if let Some(TypeData::AliasType { alias_name, .. }) = self.registry.type_canonicalizer.get(id) {
                self.type_alias_index.entry(alias_name).or_insert(crate::base::ids::TypeId::new(id).expect("type id is valid"));
            }
        }
        self.file_type_alias_index.clear();
        self.qualified_type_alias_index.clear();
        let mut add_alias = |alias_name: &str, alias_id: u32, method_sig_id: u32| {
            let class = self
                .registry
                .method_sig_canonicalizer
                .get_ref(method_sig_id as usize)
                .and_then(|signature| self.registry.class_sig_canonicalizer.get_ref(signature.declaring_class_sig_id.max(0) as usize))
                .map(|class| (class.declaring_file_sig_id, class.declaring_namespace_sig_id));
            let Some((file_id, namespace_id)) = class else {
                return;
            };
            if file_id > 0 {
                self.file_type_alias_index.entry(file_id).or_default().entry(alias_name.to_string()).or_insert(alias_id);
            }
            let Some(namespace_id) = namespace_id else {
                return;
            };
            let parts = namespace_prefix_parts(&self.registry, namespace_id);
            if !parts.is_empty() {
                self.qualified_type_alias_index.entry(format!("{}.{}", parts.join("."), alias_name)).or_insert(alias_id);
            }
        };
        for index in self.ir_arena.stmts.iter().filter_map(|stmt| match &stmt.kind {
            crate::base::ir::StmtKind::AliasTypeDefine(index) => Some(*index),
            _ => None,
        }) {
            let data = &self.ir_arena.alias_type_defines[index as usize];
            if let Some(TypeData::AliasType { alias_name, method_sig_id, .. }) = self.registry.type_canonicalizer.get(data.alias_type_id) {
                add_alias(&alias_name, data.alias_type_id, method_sig_id);
            }
        }
        for (name, id) in &self.registry.type_alias_defs {
            if let Some(TypeData::AliasType { method_sig_id, .. }) = self.registry.type_canonicalizer.get(id.get()) {
                add_alias(name, id.get(), method_sig_id);
            }
        }
        self.type_alias_index.len()
    }

    pub fn type_alias_id(&self, name: &str) -> Option<crate::base::ids::TypeId> {
        self.type_alias_index.get(name).copied()
    }

    pub fn class_ids_by_name(&self, name: &str) -> Option<&[crate::base::ids::ClassId]> {
        self.class_name_index.get(name).map(NameIds::as_slice)
    }
}

fn index_anonymous_class(
    name: &str,
    class_id: crate::base::ids::ClassId,
    anonymous_class_names: &mut Vec<crate::base::ids::ClassId>,
    anonymous_class_prefix_index: &mut std::collections::HashMap<String, crate::base::ids::ClassId>,
) {
    let delimiter = crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER;
    if !name.contains(delimiter) {
        return;
    }
    anonymous_class_names.push(class_id);
    let mut start = 0usize;
    while let Some(offset) = name[start..].find(delimiter) {
        let end = start + offset + delimiter.len();
        anonymous_class_prefix_index.entry(name[..end].to_string()).or_insert(class_id);
        start = end;
    }
}

fn namespace_prefix_parts(registry: &crate::registry::Registry, namespace_id: i32) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = Some(namespace_id);
    while let Some(id) = current {
        let Some(namespace) = registry.namespace_sig_canonicalizer.get_ref(id as usize) else {
            break;
        };
        parts.push(namespace.namespace_name.clone());
        current = namespace.declaring_namespace_sig_id;
    }
    parts.reverse();
    parts
}
