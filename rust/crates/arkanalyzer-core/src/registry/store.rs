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

#![allow(clippy::type_complexity)]

use crate::base::ids::ClassId;
use crate::base::ids::NamespaceId;
use crate::base::ids::TypeId;
use crate::base::names::synthetic::UNKNOWN_CLASS_NAME;
use crate::base::names::synthetic::UNKNOWN_FIELD_NAME;
use crate::base::names::synthetic::UNKNOWN_FILE_NAME;
use crate::base::names::synthetic::UNKNOWN_METHOD_NAME;
use crate::base::names::synthetic::UNKNOWN_NAMESPACE_NAME;
use crate::base::names::synthetic::UNKNOWN_PROJECT_NAME;
use crate::base::r#type::LiteralValue;
use crate::base::r#type::TypeData;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::FileSignature;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::model::ark_signature::NamespaceSignature;
use crate::registry::signature_canonicalizer::SignatureModelCanonicalizer;
use crate::registry::temp_signature_canonicalizer::TempSignatureCanonicalizer;
use crate::registry::type_canonicalizer::TypeCanonicalizer;
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

static REGISTRY_IDENTITY: AtomicU64 = AtomicU64::new(1);

const ARCHIVED_CLASS_METHOD_NONE: u32 = u32::MAX;

/// Compact by-class method-id index kept after class name maps are released for archive.
#[derive(Default)]
pub struct ArchivedClassMethodIds {
    pub(super) spans: Vec<(u32, u32, u32, u32)>,
    pub(super) nonstatic: Vec<u32>,
    pub(super) static_ids: Vec<u32>,
}

impl ArchivedClassMethodIds {
    pub fn record(&mut self, class_id: usize, nonstatic: &[u32], static_ids: &[u32]) {
        if class_id >= self.spans.len() {
            self.spans.resize(
                class_id + 1,
                (ARCHIVED_CLASS_METHOD_NONE, ARCHIVED_CLASS_METHOD_NONE, ARCHIVED_CLASS_METHOD_NONE, ARCHIVED_CLASS_METHOD_NONE),
            );
        }
        let nonstatic_start = self.nonstatic.len() as u32;
        self.nonstatic.extend_from_slice(nonstatic);
        let nonstatic_end = self.nonstatic.len() as u32;
        let static_start = self.static_ids.len() as u32;
        self.static_ids.extend_from_slice(static_ids);
        let static_end = self.static_ids.len() as u32;
        self.spans[class_id] = (nonstatic_start, nonstatic_end, static_start, static_end);
    }
    pub fn ids(&self, class_id: i32) -> (&[u32], &[u32]) {
        let Ok(index) = usize::try_from(class_id) else {
            return (&[], &[]);
        };
        let Some(&(nonstatic_start, nonstatic_end, static_start, static_end)) = self.spans.get(index) else {
            return (&[], &[]);
        };
        if nonstatic_start == ARCHIVED_CLASS_METHOD_NONE {
            return (&[], &[]);
        }
        (
            &self.nonstatic[nonstatic_start as usize..nonstatic_end as usize],
            &self.static_ids[static_start as usize..static_end as usize],
        )
    }
    pub fn shrink_to_fit(&mut self) {
        self.spans.shrink_to_fit();
        self.nonstatic.shrink_to_fit();
        self.static_ids.shrink_to_fit();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SdkGlobal {
    Class(i32),
    Method(u32),
    Namespace(i32),
    TypeAlias(u32),
}

pub struct Registry {
    pub file_sig_canonicalizer: SignatureModelCanonicalizer<FileSignature, ArkFile>,
    pub class_sig_canonicalizer: SignatureModelCanonicalizer<ClassSignature, ArkClass>,
    pub namespace_sig_canonicalizer: SignatureModelCanonicalizer<NamespaceSignature, ArkNamespace>,
    pub field_sig_canonicalizer: SignatureModelCanonicalizer<FieldSignature, ArkField>,
    pub method_sig_canonicalizer: SignatureModelCanonicalizer<MethodSignature, ArkMethod>,
    pub temp_class_sig_canonicalizer: TempSignatureCanonicalizer<ClassSignature>,
    pub temp_method_sig_canonicalizer: TempSignatureCanonicalizer<MethodSignature>,
    pub temp_field_sig_canonicalizer: TempSignatureCanonicalizer<FieldSignature>,
    pub archived_class_methods: ArchivedClassMethodIds,
    pub type_canonicalizer: TypeCanonicalizer,
    pub builtin_class_type_cache: HashMap<String, u32>,
    pub class_type_id_cache: HashMap<ClassId, TypeId>,
    pub type_alias_defs: HashMap<String, TypeId>,
    pub class_ns_name_index: HashMap<(NamespaceId, String), Vec<ClassId>>,
    pub class_sig_name_index: HashMap<String, Vec<i32>>,
    /// First class id per anonymous-class prefix ("Name$" and deeper), for find_class_signature_by_prefix.
    pub anonymous_class_prefix_index: HashMap<String, i32>,
    pub namespace_name_index: HashMap<String, Vec<i32>>,
    /// File-name suffixes (full name or after any `/`) -> lowest file signature id, for import scans.
    pub file_name_suffix_index: HashMap<String, i32>,
    pub file_scope_types: HashMap<i32, HashMap<String, u32>>,
    pub namespace_var_types: HashMap<(String, String), u32>,
    pub custom_component_map: indexmap::IndexMap<String, ClassSignature>,
    pub abort_project_file: bool,
    pub sdk_global_map: indexmap::IndexMap<String, Vec<SdkGlobal>>,
    pub emit_block_order: bool,
    pub module_name2path_map: indexmap::IndexMap<String, String>,
    pub module_name2main_map: indexmap::IndexMap<String, String>,
    pub implicit_builder_methods: std::collections::HashSet<u32>,
    pub defer_class_bodies: bool,
    pub deferred_class_bodies: Vec<(i32, u32, Vec<(arkanalyzer_parser::ast::NodeId, ArkMethod)>, Vec<(arkanalyzer_parser::ast::NodeId, ArkMethod, u32)>)>,
    pub defer_function_bodies: bool,
    pub building_project_file: bool,
    pub deferred_function_bodies: Vec<(arkanalyzer_parser::ast::NodeId, ArkMethod)>,
    pub pending_ns_class_ids: indexmap::IndexMap<i32, Vec<u32>>,
    pub pending_ns_anon_numbers: indexmap::IndexMap<i32, u32>,
    /// Chronological order in which classes were attached to each file. TS adds type-literal
    /// and anonymous classes to the file while the enclosing class/body is still being built,
    /// so this log preserves that order when the builder's local ArkFile is merged with the
    /// registry copy at the end of a file build.
    pub file_class_add_order: HashMap<i32, Vec<u32>>,
    /// TS builds an anonymous class's `%instInit` transformer before the anonymous class is
    /// registered, so that method's `this` local keeps the enclosing class type while its
    /// ThisRef is the anonymous class type. Record the enclosing type by init-method id and
    /// restore it after inference (later passes normalize the local to the anonymous class).
    pub anon_init_this_types: HashMap<u32, u32>,
    /// The builder-time type of an enum member field (usually NumberType / StringType),
    /// kept before `resolve_enum_member_field_types` upgrades the field signature to
    /// EnumValueType. TS's EnumValueType carries its constant, whose type drives member
    /// lookup (`e.toString()` -> Number.toString / String.toString).
    pub enum_field_declared_types: HashMap<i32, u32>,
    first_project_file_sig_id: i32,
    identity: u64,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    pub(crate) fn identity(&self) -> u64 {
        self.identity
    }

    pub fn new() -> Self {
        let mut reg = Self {
            file_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            class_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            namespace_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            field_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            method_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            temp_class_sig_canonicalizer: TempSignatureCanonicalizer::new(),
            temp_method_sig_canonicalizer: TempSignatureCanonicalizer::new(),
            temp_field_sig_canonicalizer: TempSignatureCanonicalizer::new(),
            archived_class_methods: ArchivedClassMethodIds::default(),
            type_canonicalizer: TypeCanonicalizer::new(TypeData::Unknown),
            builtin_class_type_cache: HashMap::new(),
            class_type_id_cache: HashMap::new(),
            type_alias_defs: HashMap::new(),
            class_ns_name_index: HashMap::new(),
            class_sig_name_index: HashMap::new(),
            anonymous_class_prefix_index: HashMap::new(),
            namespace_name_index: HashMap::new(),
            file_name_suffix_index: HashMap::new(),
            file_scope_types: HashMap::new(),
            namespace_var_types: HashMap::new(),
            custom_component_map: indexmap::IndexMap::new(),
            abort_project_file: false,
            sdk_global_map: indexmap::IndexMap::new(),
            emit_block_order: false,
            module_name2path_map: indexmap::IndexMap::new(),
            module_name2main_map: indexmap::IndexMap::new(),
            implicit_builder_methods: std::collections::HashSet::new(),
            defer_class_bodies: false,
            deferred_class_bodies: Vec::new(),
            defer_function_bodies: false,
            building_project_file: false,
            deferred_function_bodies: Vec::new(),
            pending_ns_class_ids: indexmap::IndexMap::new(),
            pending_ns_anon_numbers: indexmap::IndexMap::new(),
            file_class_add_order: HashMap::new(),
            anon_init_this_types: HashMap::new(),
            enum_field_declared_types: HashMap::new(),
            first_project_file_sig_id: -1,
            identity: REGISTRY_IDENTITY.fetch_add(1, Ordering::Relaxed),
        };
        reg.intern_defaults();
        reg
    }

    fn intern_defaults(&mut self) {
        self.file_sig_canonicalizer.get_or_create_id(&FileSignature::new(UNKNOWN_PROJECT_NAME, UNKNOWN_FILE_NAME));
        self.class_sig_canonicalizer.get_or_create_id(&ClassSignature::new(UNKNOWN_CLASS_NAME, 0, None));
        self.namespace_sig_canonicalizer.get_or_create_id(&NamespaceSignature::new(UNKNOWN_NAMESPACE_NAME, 0, None));
        self.field_sig_canonicalizer.get_or_create_id(&FieldSignature::new_class(UNKNOWN_FIELD_NAME, 0, 0, false, None));
        self.method_sig_canonicalizer
            .get_or_create_id(&MethodSignature::new(0, MethodSubSignature::new(UNKNOWN_METHOD_NAME, Vec::new(), 0, false), None));
        self.type_canonicalizer.get_or_create_id(&TypeData::Any, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Boolean, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Number, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::String, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Null, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Void, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Never, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Literal { literal: LiteralValue::Bool(true) }, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Literal { literal: LiteralValue::Bool(false) }, false);
    }

    pub fn mark_project_file_boundary(&mut self) {
        if self.first_project_file_sig_id != -1 {
            return;
        }
        self.first_project_file_sig_id = self.file_sig_canonicalizer.size() as i32;
    }

    pub fn first_project_file_sig_id(&self) -> i32 {
        self.first_project_file_sig_id
    }

    pub fn register_class(&mut self, class_sig_id: i32, cls: ArkClass) {
        if class_sig_id <= 0 {
            return;
        }
        let name = cls.get_name(self);
        let name_entry = self.class_sig_name_index.entry(name.clone()).or_default();
        if !name_entry.contains(&class_sig_id) {
            name_entry.push(class_sig_id);
        }
        if name.contains(crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER) {
            let delimiter = crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER;
            let mut start = 0usize;
            while let Some(offset) = name[start..].find(delimiter) {
                let end = start + offset + delimiter.len();
                self.anonymous_class_prefix_index
                    .entry(name[..end].to_string())
                    .and_modify(|existing| *existing = (*existing).min(class_sig_id))
                    .or_insert(class_sig_id);
                start = end;
            }
        }
        if let Some(namespace_id) = cls.get_declaring_namespace_sig_id() {
            let entry = self
                .class_ns_name_index
                .entry((NamespaceId::new(namespace_id as u32).expect("namespace id is valid"), name))
                .or_default();
            let class_id = ClassId::new(class_sig_id as u32).expect("class id is valid");
            if !entry.contains(&class_id) {
                entry.push(class_id);
            }
        }
        self.class_sig_canonicalizer.set_model(class_sig_id as usize, cls);
    }

    pub fn register_file(&mut self, file_sig_id: i32, file: ArkFile) {
        if file_sig_id <= 0 {
            return;
        }
        if let Some(signature) = self.file_sig_canonicalizer.get(file_sig_id as usize) {
            let name = signature.file_name;
            let mut start = 0usize;
            loop {
                let suffix = &name[start..];
                self.file_name_suffix_index
                    .entry(suffix.to_string())
                    .and_modify(|existing| *existing = (*existing).min(file_sig_id))
                    .or_insert(file_sig_id);
                match name[start..].find('/') {
                    Some(offset) => start += offset + 1,
                    None => break,
                }
            }
        }
        self.file_sig_canonicalizer.set_model(file_sig_id as usize, file);
    }

    pub fn record_file_class_add(&mut self, file_id: i32, class_id: i32) {
        if file_id > 0 && class_id > 0 {
            let order = self.file_class_add_order.entry(file_id).or_default();
            let class_id = class_id as u32;
            if !order.contains(&class_id) {
                order.push(class_id);
            }
        }
    }

    pub fn register_field(&mut self, field_sig_id: i32, field: ArkField) {
        if field_sig_id > 0 {
            self.field_sig_canonicalizer.set_model(field_sig_id as usize, field);
        }
    }

    pub fn register_method(&mut self, method_sig_id: u32, method: ArkMethod) {
        if method_sig_id > 0 {
            self.method_sig_canonicalizer.set_model(method_sig_id as usize, method);
        }
    }

    pub fn register_namespace(&mut self, namespace_sig_id: i32, ns: ArkNamespace) {
        if namespace_sig_id > 0 {
            let name = ns.get_name(self);
            let entry = self.namespace_name_index.entry(name).or_default();
            if !entry.contains(&namespace_sig_id) {
                entry.push(namespace_sig_id);
            }
            self.namespace_sig_canonicalizer.set_model(namespace_sig_id as usize, ns);
        }
    }

    pub fn next_anonymous_class_number(&mut self, file_id: i32, ns_id: Option<i32>) -> u32 {
        if let Some(ns_id) = ns_id
            && ns_id >= 0
        {
            if let Some(mut ns) = self.namespace_sig_canonicalizer.get_model(ns_id as usize).cloned() {
                let n = ns.anonymous_class_number;
                ns.anonymous_class_number += 1;
                self.register_namespace(ns_id, ns);
                return n;
            }
            let slot = self.pending_ns_anon_numbers.entry(ns_id).or_insert(0);
            let n = *slot;
            *slot += 1;
            return n;
        }
        if file_id > 0 {
            if let Some(mut file) = self.file_sig_canonicalizer.get_model(file_id as usize).cloned() {
                let n = file.anonymous_class_number;
                file.anonymous_class_number += 1;
                self.register_file(file_id, file);
                return n;
            }
        }
        0
    }

    pub fn register_custom_component(&mut self, cls: &ArkClass) {
        if !cls.has_component_decorator() {
            return;
        }
        let name = cls.get_name(self);
        if name.is_empty() || name.starts_with('%') {
            return;
        }
        let sig = cls.get_signature(self).clone();
        self.custom_component_map.insert(name, sig);
    }
}
