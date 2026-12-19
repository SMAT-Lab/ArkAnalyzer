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

use crate::base::position::FullPosition;
use crate::model::ark_base_model::{BaseModel, CLASS_SPECIFIC_TAG_SHIFT};
use crate::model::ark_field::ArkField;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, FieldSignature};
use crate::model::method_name_index::MethodNameIndex;
use crate::registry::Registry;
use indexmap::IndexMap;
use std::sync::Arc;

pub mod class_category {
    pub const CLASS: u32 = 0;
    pub const STRUCT: u32 = 1;
    pub const INTERFACE: u32 = 2;
    pub const ENUM: u32 = 3;
    pub const TYPE_LITERAL: u32 = 4;
    pub const OBJECT: u32 = 5;
    pub const UNION: u32 = 6;
}

pub const CLASS_CATEGORY_SHIFT: u32 = CLASS_SPECIFIC_TAG_SHIFT;
pub const CLASS_CATEGORY_MASK: u32 = 0x7 << CLASS_CATEGORY_SHIFT;

#[derive(Clone, Debug)]
pub struct HeritageClassWithInfo {
    pub base_class_sig_id: Option<i32>,
    pub is_virtual: bool,
    pub access: String,
}

#[derive(Clone, Debug)]
pub struct ArkClass {
    pub base: BaseModel,
    pub source_code: Option<Box<String>>,
    pub origin_full_position: Option<FullPosition>,
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub class_sig_id: i32,
    pub default_method_sig_id: Option<u32>,
    pub instance_init_method_sig_id: Option<u32>,
    pub static_init_method_sig_id: Option<u32>,
    pub heritage_classes: IndexMap<String, Option<HeritageClassWithInfo>>,
    pub generic_type_ids: Option<Box<Vec<u32>>>,
    pub real_type_ids: Option<Box<Vec<u32>>>,
    pub method_name_index: Arc<MethodNameIndex>,
    pub static_method_name_index: Arc<MethodNameIndex>,
    pub extended_class_sig_ids: Vec<u32>,
    pub top_field_sig_ids: Vec<u32>,
    pub top_static_field_sig_ids: Vec<u32>,
    pub anonymous_method_number: u32,
    pub index_signature_number: u32,
    pub parameter_property_defaults: Option<Box<IndexMap<String, u32>>>,
}

impl Default for ArkClass {
    fn default() -> Self {
        Self {
            base: BaseModel::default(),
            source_code: None,
            origin_full_position: None,
            declaring_file_id: -1,
            declaring_namespace_sig_id: None,
            class_sig_id: -1,
            default_method_sig_id: None,
            instance_init_method_sig_id: None,
            static_init_method_sig_id: None,
            heritage_classes: IndexMap::new(),
            generic_type_ids: None,
            real_type_ids: None,
            method_name_index: MethodNameIndex::shared_empty(),
            static_method_name_index: MethodNameIndex::shared_empty(),
            extended_class_sig_ids: Vec::new(),
            top_field_sig_ids: Vec::new(),
            top_static_field_sig_ids: Vec::new(),
            anonymous_method_number: 0,
            index_signature_number: 0,
            parameter_property_defaults: None,
        }
    }
}

fn archived_method_by_name<'a>(reg: &'a Registry, ids: &[u32], name: &str) -> Option<&'a ArkMethod> {
    for &raw in ids {
        let matches = reg
            .method_sig_canonicalizer
            .get_ref(raw as usize)
            .is_some_and(|signature| signature.method_sub_signature.method_name == name);
        if matches {
            if let Some(method) = reg.method_sig_canonicalizer.get_model(raw as usize) {
                return Some(method);
            }
        }
    }
    None
}

fn find_indexed_method<'a>(index: &MethodNameIndex, reg: &'a Registry, name: &str) -> Option<&'a ArkMethod> {
    index.get(name)?.iter().find_map(|id| reg.method_sig_canonicalizer.get_model(id.get() as usize))
}

fn push_unique_method_id(ids: &mut Vec<crate::base::ids::MethodId>, id: crate::base::ids::MethodId) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}

fn push_unique_method_ids(ids: &mut Vec<crate::base::ids::MethodId>, entry: &[crate::base::ids::MethodId]) {
    for &id in entry {
        push_unique_method_id(ids, id);
    }
}

fn push_index_method_ids(ids: &mut Vec<crate::base::ids::MethodId>, index: &Arc<MethodNameIndex>) {
    for entry in index.values() {
        push_unique_method_ids(ids, entry);
    }
}

fn find_field_in_ids<'a>(reg: &'a Registry, ids: &[u32], name: &str) -> Option<&'a ArkField> {
    ids.iter()
        .filter_map(|&field_id| reg.field_sig_canonicalizer.get_model(field_id as usize))
        .find(|field| field.get_signature(reg).field_name == name)
}

fn find_field_ref_in_ids<'a>(reg: &'a Registry, ids: &[u32], name: &str) -> Option<&'a ArkField> {
    ids.iter().find_map(|&field_id| {
        let signature = reg.field_sig_canonicalizer.get_ref(field_id as usize)?;
        if signature.field_name != name {
            return None;
        }
        reg.field_sig_canonicalizer.get_model(field_id as usize)
    })
}

fn should_update_declare_method(reg: &Registry, declare_id: u32, method: &ArkMethod) -> bool {
    match reg.method_sig_canonicalizer.get_model(declare_id as usize) {
        Some(existing) => !(existing.get_body().is_some() && method.get_body().is_none()),
        None => true,
    }
}

impl ArkClass {
    pub fn new(declaring_file_id: i32, declaring_namespace_sig_id: Option<i32>) -> Self {
        Self {
            declaring_file_id,
            declaring_namespace_sig_id,
            ..Self::default()
        }
    }

    #[doc(alias = "getCategory")]
    pub fn get_category(&self) -> u32 {
        self.base.get_tag_value(CLASS_CATEGORY_MASK, CLASS_CATEGORY_SHIFT)
    }
    #[doc(alias = "setCategory")]
    pub fn set_category(&mut self, category: u32) {
        self.base.set_tag_value(CLASS_CATEGORY_MASK, CLASS_CATEGORY_SHIFT, category);
    }
    #[doc(alias = "setModifiers")]
    pub fn set_modifiers(&mut self, modifiers: u32) {
        self.base.set_modifiers(modifiers);
    }
    #[doc(alias = "setDecorators")]
    pub fn set_decorators(&mut self, decorators: Vec<crate::base::decorator::Decorator>) {
        self.base.set_decorators(decorators);
    }

    #[doc(alias = "getClassSigID")]
    pub fn get_class_sig_id(&self) -> i32 {
        self.class_sig_id
    }
    #[doc(alias = "getID")]
    pub fn get_id(&self) -> i32 {
        self.class_sig_id
    }
    #[doc(alias = "getDeclaringFileID")]
    pub fn get_declaring_file_id(&self) -> i32 {
        self.declaring_file_id
    }
    #[doc(alias = "getDeclaringNamespaceSigID")]
    pub fn get_declaring_namespace_sig_id(&self) -> Option<i32> {
        self.declaring_namespace_sig_id
    }

    #[doc(alias = "getSignature")]
    pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::ClassSignature {
        if self.class_sig_id >= 0 {
            if let Some(sig) = reg.class_sig_canonicalizer.get_ref(self.class_sig_id as usize) {
                return sig;
            }
        }
        reg.class_sig_canonicalizer.get_ref(0).unwrap()
    }

    #[doc(alias = "getName")]
    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).class_name.clone()
    }

    #[doc(alias = "getDeclaringArkFile")]
    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        reg.file_sig_canonicalizer.get_model(self.declaring_file_id.max(0) as usize).cloned()
    }

    #[doc(alias = "getDeclaringArkNamespace")]
    pub fn get_declaring_ark_namespace(&self, reg: &Registry) -> Option<crate::model::ark_namespace::ArkNamespace> {
        let id = self.declaring_namespace_sig_id?;
        reg.namespace_sig_canonicalizer.get_model(id.max(0) as usize).cloned()
    }

    #[doc(alias = "getComments")]
    pub fn get_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_comments()
    }

    #[doc(alias = "getTrailingComments")]
    pub fn get_trailing_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_trailing_comments()
    }

    #[doc(alias = "getJsdoc")]
    pub fn get_jsdoc(&self) -> Vec<crate::model::ark_metadata::JsDocBlock> {
        self.base.get_jsdoc()
    }

    #[doc(alias = "getCode")]
    pub fn get_code(&self, reg: &Registry) -> Option<String> {
        if let Some(code) = &self.source_code {
            return Some(code.as_ref().clone());
        }
        let file = self.get_declaring_ark_file(reg)?;
        crate::model::ark_file::slice_file_source(&file, self.origin_full_position.as_ref()?)
    }

    #[doc(alias = "getLanguage")]
    pub fn get_language(&self, reg: &Registry) -> i32 {
        reg.file_sig_canonicalizer
            .get_model(self.declaring_file_id.max(0) as usize)
            .map(|file| file.get_language())
            .unwrap_or(-1)
    }

    #[doc(alias = "isDefaultArkClass")]
    pub fn is_default_ark_class(&self, reg: &Registry) -> bool {
        self.get_signature(reg).class_name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME
    }
    #[doc(alias = "isDeclare")]
    pub fn is_declare(&self) -> bool {
        self.base.contains_modifier(crate::model::ark_base_model::modifier_type::DECLARE)
    }

    #[doc(alias = "getOriginFullPosition")]
    pub fn get_origin_full_position(&self) -> Option<FullPosition> {
        self.origin_full_position
    }
    #[doc(alias = "setOriginFullPosition")]
    pub fn set_origin_full_position(&mut self, position: FullPosition) {
        self.origin_full_position = Some(position);
    }

    #[doc(alias = "getGenericTypeIDs")]
    pub fn get_generic_type_ids(&self) -> Option<&[u32]> {
        self.generic_type_ids.as_deref().map(|ids| ids.as_slice())
    }
    #[doc(alias = "getRealTypeIDs")]
    pub fn get_real_type_ids(&self) -> Option<&[u32]> {
        self.real_type_ids.as_deref().map(|ids| ids.as_slice())
    }
    #[doc(alias = "setGenericTypeIDs")]
    pub fn set_generic_type_ids(&mut self, ids: Option<Vec<u32>>) {
        self.generic_type_ids = ids.map(Box::new);
    }
    #[doc(alias = "setRealTypeIDs")]
    pub fn set_real_type_ids(&mut self, ids: Option<Vec<u32>>) {
        self.real_type_ids = ids.map(Box::new);
    }

    #[doc(alias = "getTopFieldSigIDs")]
    pub fn get_top_field_sig_ids(&self) -> &[u32] {
        &self.top_field_sig_ids
    }
    #[doc(alias = "getTopStaticFieldSigIDs")]
    pub fn get_top_static_field_sig_ids(&self) -> &[u32] {
        &self.top_static_field_sig_ids
    }
    #[doc(alias = "getExtendedClassSigIDs")]
    pub fn get_extended_class_sig_ids(&self) -> &[u32] {
        &self.extended_class_sig_ids
    }

    #[doc(alias = "setSignature")]
    pub fn set_signature(&mut self, reg: &mut Registry, class_sig: &ClassSignature) {
        let existing = reg.class_sig_canonicalizer.get_existing_id(class_sig);
        self.class_sig_id = if existing >= 0 {
            existing as i32
        } else {
            reg.class_sig_canonicalizer.get_or_create_id(class_sig) as i32
        };
    }

    #[doc(alias = "getAnonymousMethodNumber")]
    pub fn get_anonymous_method_number(&mut self) -> u32 {
        let n = self.anonymous_method_number;
        self.anonymous_method_number += 1;
        n
    }

    pub fn add_method(&mut self, reg: &mut Registry, method: &ArkMethod) {
        let id = method.get_method_sig_id().or_else(|| method.get_declare_sig_ids().and_then(|v| v.first().copied()));
        let id = match id {
            Some(id) if id > 0 => id,
            _ => return,
        };
        reg.method_sig_canonicalizer.set_model(id as usize, method.clone());
        let declares = method.get_declare_sig_ids().unwrap_or(&[]);
        for &declare_id in declares {
            if declare_id == 0 || declare_id == id || !should_update_declare_method(reg, declare_id, method) {
                continue;
            }
            reg.method_sig_canonicalizer.set_model(declare_id as usize, method.clone());
        }
        let name = method.get_name(reg);
        let method_id = crate::base::ids::MethodId::new(id).expect("method id is valid");
        if method.is_static() {
            Arc::make_mut(&mut self.static_method_name_index).insert(name, method_id);
        } else {
            Arc::make_mut(&mut self.method_name_index).insert(name, method_id);
        }
    }

    /// Removes `method` from this class and from the registry, mirroring `ArkClass.removeMethod`.
    pub fn remove_method(&mut self, reg: &mut Registry, method: &ArkMethod) -> bool {
        let Some(id) = method.get_method_sig_id() else {
            return false;
        };
        let Some(method_id) = crate::base::ids::MethodId::new(id) else {
            return false;
        };
        let name = method.get_name(reg);
        let index = Arc::make_mut(if method.is_static() { &mut self.static_method_name_index } else { &mut self.method_name_index });
        if !index.remove_id(&name, method_id) {
            return false;
        }
        reg.method_sig_canonicalizer.remove_model(id as usize);
        true
    }

    /// Removes `field` from this class and from the registry, mirroring `ArkClass.removeField`.
    pub fn remove_field(&mut self, reg: &mut Registry, field: &ArkField) -> bool {
        let id = field.get_field_sig_id();
        if id < 0 {
            return false;
        }
        let id = id as u32;
        let list = if field.is_static() { &mut self.top_static_field_sig_ids } else { &mut self.top_field_sig_ids };
        let Some(position) = list.iter().position(|candidate| *candidate == id) else {
            return false;
        };
        list.remove(position);
        reg.field_sig_canonicalizer.remove_model(id as usize);
        true
    }

    /// Trims the class-side indexes once the model is no longer mutated.
    pub fn compact_occupied_memory(&mut self) {
        self.top_field_sig_ids.shrink_to_fit();
        self.top_static_field_sig_ids.shrink_to_fit();
        self.extended_class_sig_ids.shrink_to_fit();
        if !self.method_name_index.is_empty() {
            Arc::make_mut(&mut self.method_name_index).shrink_to_fit();
        }
        if !self.static_method_name_index.is_empty() {
            Arc::make_mut(&mut self.static_method_name_index).shrink_to_fit();
        }
    }

    #[doc(alias = "getMethodNameIndex")]
    pub fn get_method_name_index(&self) -> &MethodNameIndex {
        &self.method_name_index
    }

    #[doc(alias = "getStaticMethodNameIndex")]
    pub fn get_static_method_name_index(&self) -> &MethodNameIndex {
        &self.static_method_name_index
    }

    #[doc(alias = "getMethodWithName")]
    pub fn get_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod> {
        if let Some(m) = find_indexed_method(&self.method_name_index, reg, name) {
            return Some(m.clone());
        }
        archived_method_by_name(reg, reg.archived_class_methods.ids(self.class_sig_id).0, name).cloned()
    }

    #[doc(alias = "getMethodRefWithName")]
    pub fn get_method_ref_with_name<'a>(&self, reg: &'a Registry, name: &str) -> Option<&'a ArkMethod> {
        find_indexed_method(&self.method_name_index, reg, name).or_else(|| archived_method_by_name(reg, reg.archived_class_methods.ids(self.class_sig_id).0, name))
    }

    #[doc(alias = "getStaticMethodRefWithName")]
    pub fn get_static_method_ref_with_name<'a>(&self, reg: &'a Registry, name: &str) -> Option<&'a ArkMethod> {
        find_indexed_method(&self.static_method_name_index, reg, name).or_else(|| archived_method_by_name(reg, reg.archived_class_methods.ids(self.class_sig_id).1, name))
    }

    #[doc(alias = "getStaticMethodWithName")]
    pub fn get_static_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod> {
        if let Some(m) = find_indexed_method(&self.static_method_name_index, reg, name) {
            return Some(m.clone());
        }
        archived_method_by_name(reg, reg.archived_class_methods.ids(self.class_sig_id).1, name).cloned()
    }

    pub fn add_field(&mut self, field: &ArkField) {
        let id = field.get_field_sig_id();
        if id < 0 {
            return;
        }
        let id = id as u32;
        if field.is_static() {
            if !self.top_static_field_sig_ids.contains(&id) {
                self.top_static_field_sig_ids.push(id);
            }
        } else if !self.top_field_sig_ids.contains(&id) {
            self.top_field_sig_ids.push(id);
        }
    }

    #[doc(alias = "getFieldWithName")]
    pub fn get_field_with_name(&self, reg: &mut Registry, name: &str) -> Option<ArkField> {
        if let Some(field) = find_field_in_ids(reg, &self.top_field_sig_ids, name) {
            return Some(field.clone());
        }
        let probe = FieldSignature::new_class(name, self.class_sig_id, reg.unknown_type_id(), false, None);
        let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
        if id >= 0 { reg.field_sig_canonicalizer.get_model(id as usize).cloned() } else { None }
    }

    #[doc(alias = "getFieldRefWithName")]
    pub fn get_field_ref_with_name<'a>(&self, reg: &'a Registry, name: &str) -> Option<&'a ArkField> {
        if let Some(field) = find_field_ref_in_ids(reg, &self.top_field_sig_ids, name) {
            return Some(field);
        }
        let probe = FieldSignature::new_class(name, self.class_sig_id, reg.unknown_type_id(), false, None);
        let id = reg.field_sig_canonicalizer.find_existing_id(&probe);
        if id >= 0 { reg.field_sig_canonicalizer.get_model(id as usize) } else { None }
    }

    #[doc(alias = "getStaticFieldWithName")]
    pub fn get_static_field_with_name(&self, reg: &mut Registry, name: &str) -> Option<ArkField> {
        if let Some(field) = find_field_in_ids(reg, &self.top_static_field_sig_ids, name) {
            return Some(field.clone());
        }
        let probe = FieldSignature::new_class(name, self.class_sig_id, reg.unknown_type_id(), true, None);
        let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
        if id >= 0 { reg.field_sig_canonicalizer.get_model(id as usize).cloned() } else { None }
    }

    #[doc(alias = "getFields")]
    pub fn get_fields(&self, reg: &Registry) -> Vec<ArkField> {
        let mut result = Vec::with_capacity(self.top_static_field_sig_ids.len() + self.top_field_sig_ids.len());
        for &id in &self.top_static_field_sig_ids {
            if let Some(f) = reg.field_sig_canonicalizer.get_model(id as usize) {
                result.push(f.clone());
            }
        }
        for &id in &self.top_field_sig_ids {
            if let Some(f) = reg.field_sig_canonicalizer.get_model(id as usize) {
                result.push(f.clone());
            }
        }
        result
    }

    #[doc(alias = "getMethodIDs")]
    pub fn get_method_ids(&self, reg: &Registry, generated: bool) -> Vec<crate::base::ids::MethodId> {
        let mut ids: Vec<crate::base::ids::MethodId> = Vec::with_capacity(self.method_name_index.len() + self.static_method_name_index.len());
        push_index_method_ids(&mut ids, &self.method_name_index);
        push_index_method_ids(&mut ids, &self.static_method_name_index);
        let (archived_nonstatic, archived_static) = reg.archived_class_methods.ids(self.class_sig_id);
        for &raw in archived_nonstatic.iter().chain(archived_static.iter()) {
            if let Some(id) = crate::base::ids::MethodId::new(raw) {
                push_unique_method_id(&mut ids, id);
            }
        }
        ids.retain(|id| match reg.method_sig_canonicalizer.get_model(id.get() as usize) {
            Some(m) => generated || !m.is_generated(),
            None => false,
        });
        ids
    }

    #[doc(alias = "getMethods")]
    pub fn get_methods(&self, reg: &Registry, generated: bool) -> Vec<ArkMethod> {
        let ids = self.get_method_ids(reg, generated);
        let mut methods = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(method) = reg.method_sig_canonicalizer.get_model(id.get() as usize) {
                methods.push(method.clone());
            }
        }
        methods
    }

    /// Method ids whose signature name is `name`, in the same order as [`Self::get_method_ids`].
    #[doc(alias = "getMethodIdsWithName")]
    pub fn get_method_ids_with_name(&self, reg: &Registry, name: &str, generated: bool) -> Vec<crate::base::ids::MethodId> {
        let mut ids: Vec<crate::base::ids::MethodId> = Vec::new();
        for entry in [self.method_name_index.get(name), self.static_method_name_index.get(name)].into_iter().flatten() {
            push_unique_method_ids(&mut ids, entry);
        }
        let (archived_nonstatic, archived_static) = reg.archived_class_methods.ids(self.class_sig_id);
        for &raw in archived_nonstatic.iter().chain(archived_static.iter()) {
            let Some(id) = crate::base::ids::MethodId::new(raw) else {
                continue;
            };
            if ids.contains(&id) {
                continue;
            }
            let matches = reg
                .method_sig_canonicalizer
                .get_model(raw as usize)
                .and_then(|method| method.get_signature(reg))
                .is_some_and(|signature| signature.method_sub_signature.method_name == name);
            if matches {
                ids.push(id);
            }
        }
        ids.retain(|id| match reg.method_sig_canonicalizer.get_model(id.get() as usize) {
            Some(m) => generated || !m.is_generated(),
            None => false,
        });
        ids
    }

    #[doc(alias = "getModifiers")]
    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }
    #[doc(alias = "getDecorators")]
    pub fn get_decorators(&self) -> Vec<crate::base::decorator::Decorator> {
        self.base.get_decorators().to_vec()
    }
    #[doc(alias = "hasComponentDecorator")]
    pub fn has_component_decorator(&self) -> bool {
        self.base.has_component_decorator()
    }
    #[doc(alias = "getSuperClassName")]
    pub fn get_super_class_name(&self) -> String {
        let name = self.heritage_classes.keys().next().cloned().unwrap_or_default();
        if name.is_empty() && self.get_category() == class_category::STRUCT {
            "CustomComponent".to_string()
        } else {
            name
        }
    }
    #[doc(alias = "getImplementedInterfaceNames")]
    pub fn get_implemented_interface_names(&self) -> Vec<String> {
        if self.get_category() == class_category::INTERFACE {
            return Vec::new();
        }
        self.heritage_classes.keys().skip(1).cloned().collect()
    }

    #[doc(alias = "isAnonymousClass")]
    pub fn is_anonymous_class(&self, reg: &Registry) -> bool {
        self.get_name(reg).starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX)
    }

    #[doc(alias = "hasImplementedInterface")]
    pub fn has_implemented_interface(&self, interface_name: &str) -> bool {
        self.heritage_classes.contains_key(interface_name) && self.get_super_class_name() != interface_name
    }

    #[doc(alias = "getMethodsWithName")]
    pub fn get_methods_with_name(&self, reg: &Registry, name: &str) -> Vec<ArkMethod> {
        self.methods_with_name(reg, name, Some(false))
    }

    #[doc(alias = "getStaticMethodsWithName")]
    pub fn get_static_methods_with_name(&self, reg: &Registry, name: &str) -> Vec<ArkMethod> {
        self.methods_with_name(reg, name, Some(true))
    }

    #[doc(alias = "getAllMethodsWithName")]
    pub fn get_all_methods_with_name(&self, reg: &Registry, name: &str) -> Vec<ArkMethod> {
        self.methods_with_name(reg, name, None)
    }

    fn methods_with_name(&self, reg: &Registry, name: &str, static_filter: Option<bool>) -> Vec<ArkMethod> {
        let ids = self.get_method_ids_with_name(reg, name, true);
        let mut methods = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(method) = reg.method_sig_canonicalizer.get_model(id.get() as usize) else {
                continue;
            };
            if static_filter.is_some_and(|want_static| method.is_static() != want_static) {
                continue;
            }
            methods.push(method.clone());
        }
        methods
    }

    #[doc(alias = "getGenericsTypes")]
    pub fn get_generics_types(&self, reg: &Registry) -> Option<Vec<crate::base::r#type::TypeData>> {
        let ids = self.get_generic_type_ids()?;
        Some(ids.iter().filter_map(|&id| reg.type_canonicalizer.get(id)).collect())
    }

    #[doc(alias = "getRealTypes")]
    pub fn get_real_types(&self, reg: &Registry) -> Option<Vec<crate::base::r#type::TypeData>> {
        let ids = self.get_real_type_ids()?;
        Some(ids.iter().filter_map(|&id| reg.type_canonicalizer.get(id)).collect())
    }

    #[doc(alias = "getViewTree")]
    pub fn get_view_tree(&self, scene: &crate::scene::Scene) -> crate::graph::viewtree::ViewTree {
        crate::graph::viewtree::build_view_tree(scene, self)
    }

    #[doc(alias = "hasViewTree")]
    pub fn has_view_tree(&self, scene: &crate::scene::Scene) -> bool {
        self.get_view_tree(scene).get_root().is_some()
    }
}
