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

use crate::base::ir::SharedStr;
use crate::base::names::source::ALL;
use crate::base::position::FullPosition;
use crate::model::ark_base_model::BaseModel;
use crate::model::ark_class::ArkClass;
use crate::model::ark_export::ExportInfo;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;
use indexmap::IndexMap;

#[derive(Clone, Debug)]
pub struct ArkNamespace {
    pub base: BaseModel,
    pub source_codes: Option<Vec<String>>,
    pub origin_full_positions: Vec<FullPosition>,
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub namespace_sig_id: i32,
    pub export_infos: IndexMap<SharedStr, ExportInfo>,
    pub default_class_sig_id: i32,
    pub top_class_sig_ids: Vec<u32>,
    pub top_namespace_sig_ids: Vec<u32>,
    pub anonymous_class_number: u32,
    pub anonymous_namespace_number: u32,
}

impl Default for ArkNamespace {
    fn default() -> Self {
        Self {
            base: BaseModel::default(),
            source_codes: None,
            origin_full_positions: Vec::new(),
            declaring_file_id: -1,
            declaring_namespace_sig_id: None,
            namespace_sig_id: -1,
            export_infos: IndexMap::new(),
            default_class_sig_id: -1,
            top_class_sig_ids: Vec::new(),
            top_namespace_sig_ids: Vec::new(),
            anonymous_class_number: 0,
            anonymous_namespace_number: 0,
        }
    }
}

impl ArkNamespace {
    pub fn new(declaring_file_id: i32, declaring_namespace_sig_id: Option<i32>) -> Self {
        Self {
            declaring_file_id,
            declaring_namespace_sig_id,
            ..Self::default()
        }
    }

    #[doc(alias = "getNamespaceSigID")]
    pub fn get_namespace_sig_id(&self) -> i32 {
        self.namespace_sig_id
    }
    #[doc(alias = "getID")]
    pub fn get_id(&self) -> i32 {
        self.namespace_sig_id
    }
    #[doc(alias = "getDeclaringFileID")]
    pub fn get_declaring_file_id(&self) -> i32 {
        self.declaring_file_id
    }
    #[doc(alias = "getDeclaringNamespaceSigID")]
    pub fn get_declaring_namespace_sig_id(&self) -> Option<i32> {
        self.declaring_namespace_sig_id
    }
    #[doc(alias = "getDefaultClassSigID")]
    pub fn get_default_class_sig_id(&self) -> i32 {
        self.default_class_sig_id
    }

    #[doc(alias = "getSignature")]
    pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::NamespaceSignature {
        if self.namespace_sig_id >= 0 {
            if let Some(sig) = reg.namespace_sig_canonicalizer.get_ref(self.namespace_sig_id as usize) {
                return sig;
            }
        }
        reg.namespace_sig_canonicalizer.get_ref(0).unwrap()
    }

    #[doc(alias = "getName")]
    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).namespace_name.clone()
    }

    #[doc(alias = "getDeclaringArkFile")]
    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        reg.file_sig_canonicalizer.get_model(self.declaring_file_id.max(0) as usize).cloned()
    }

    #[doc(alias = "getCodes")]
    pub fn get_codes(&self) -> &[String] {
        self.source_codes.as_deref().unwrap_or(&[])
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
        if let Some(code) = self.get_codes().first() {
            return Some(code.clone());
        }
        let file = self.get_declaring_ark_file(reg)?;
        crate::model::ark_file::slice_file_source(&file, self.origin_full_positions.first()?)
    }

    #[doc(alias = "getTopClassSigIDs")]
    pub fn get_top_class_sig_ids(&self) -> &[u32] {
        &self.top_class_sig_ids
    }
    #[doc(alias = "getTopNamespaceSigIDs")]
    pub fn get_top_namespace_sig_ids(&self) -> &[u32] {
        &self.top_namespace_sig_ids
    }

    pub fn add_ark_class(&mut self, cls: &ArkClass) {
        let id = cls.get_class_sig_id();
        if id >= 0 && !self.top_class_sig_ids.contains(&(id as u32)) {
            self.top_class_sig_ids.push(id as u32);
        }
    }
    #[doc(alias = "getClasses")]
    pub fn get_classes(&self, reg: &Registry) -> Vec<ArkClass> {
        self.top_class_sig_ids.iter().filter_map(|&id| reg.class_sig_canonicalizer.get_model(id as usize).cloned()).collect()
    }
    #[doc(alias = "getDefaultClass")]
    pub fn get_default_class(&self, reg: &Registry) -> Option<ArkClass> {
        if self.default_class_sig_id >= 0 {
            reg.class_sig_canonicalizer.get_model(self.default_class_sig_id as usize).cloned()
        } else {
            None
        }
    }

    pub fn add_namespace(&mut self, ns_sig_id: i32) {
        if ns_sig_id >= 0 && !self.top_namespace_sig_ids.contains(&(ns_sig_id as u32)) {
            self.top_namespace_sig_ids.push(ns_sig_id as u32);
        }
    }
    #[doc(alias = "getNamespaces")]
    pub fn get_namespaces(&self, reg: &Registry) -> Vec<ArkNamespace> {
        self.top_namespace_sig_ids
            .iter()
            .filter_map(|&id| reg.namespace_sig_canonicalizer.get_model(id as usize).cloned())
            .collect()
    }

    pub fn add_export_info(&mut self, info: ExportInfo) {
        self.export_infos.insert(info.export_clause_name.clone(), info);
    }
    #[doc(alias = "getExportInfos")]
    pub fn get_export_infos(&self) -> Vec<ExportInfo> {
        self.export_infos.iter().filter(|(k, v)| k.as_str() != ALL || v.get_from().is_some()).map(|(_, v)| v.clone()).collect()
    }

    #[doc(alias = "getModifiers")]
    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }
    #[doc(alias = "setModifiers")]
    pub fn set_modifiers(&mut self, modifiers: u32) {
        self.base.set_modifiers(modifiers);
    }
    #[doc(alias = "isExported")]
    pub fn is_exported(&self) -> bool {
        self.base.is_export()
    }
    #[doc(alias = "getTopClassCount")]
    pub fn get_top_class_count(&self) -> usize {
        self.top_class_sig_ids.len()
    }

    #[doc(alias = "hasTopClassWithID")]
    pub fn has_top_class_with_id(&self, id: u32) -> bool {
        self.top_class_sig_ids.contains(&id)
    }

    #[doc(alias = "getTopClassByID")]
    pub fn get_top_class_by_id(&self, reg: &Registry, id: u32) -> Option<ArkClass> {
        if !self.has_top_class_with_id(id) {
            return None;
        }
        reg.class_sig_canonicalizer.get_model(id as usize).cloned()
    }

    #[doc(alias = "getClass")]
    pub fn get_class(&self, reg: &Registry, class_sig_id: i32) -> Option<ArkClass> {
        if class_sig_id < 0 || !self.has_top_class_with_id(class_sig_id as u32) {
            return None;
        }
        reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned()
    }

    #[doc(alias = "getClassWithName")]
    pub fn get_class_with_name(&self, reg: &Registry, class_name: &str) -> Option<ArkClass> {
        self.get_classes(reg).into_iter().find(|class| class.get_name(reg) == class_name)
    }

    #[doc(alias = "getTopNamespaceCount")]
    pub fn get_top_namespace_count(&self) -> usize {
        self.top_namespace_sig_ids.len()
    }

    #[doc(alias = "hasTopNamespaceWithID")]
    pub fn has_top_namespace_with_id(&self, id: u32) -> bool {
        self.top_namespace_sig_ids.contains(&id)
    }

    #[doc(alias = "getTopNamespaceByID")]
    pub fn get_top_namespace_by_id(&self, reg: &Registry, id: u32) -> Option<ArkNamespace> {
        if !self.has_top_namespace_with_id(id) {
            return None;
        }
        reg.namespace_sig_canonicalizer.get_model(id as usize).cloned()
    }

    #[doc(alias = "getNamespace")]
    pub fn get_namespace(&self, reg: &Registry, namespace_sig_id: i32) -> Option<ArkNamespace> {
        if namespace_sig_id < 0 || !self.has_top_namespace_with_id(namespace_sig_id as u32) {
            return None;
        }
        reg.namespace_sig_canonicalizer.get_model(namespace_sig_id as usize).cloned()
    }

    #[doc(alias = "getNamespaceWithName")]
    pub fn get_namespace_with_name(&self, reg: &Registry, namespace_name: &str) -> Option<ArkNamespace> {
        self.get_namespaces(reg).into_iter().find(|namespace| namespace.get_name(reg) == namespace_name)
    }

    #[doc(alias = "getExportInfoBy")]
    pub fn get_export_info_by(&self, name: &str) -> Option<&ExportInfo> {
        self.export_infos.get(name)
    }

    #[doc(alias = "getLine")]
    pub fn get_line(&self) -> i32 {
        self.origin_full_positions.first().map(|position| position.get_first_line()).unwrap_or(0)
    }

    #[doc(alias = "getColumn")]
    pub fn get_column(&self) -> i32 {
        self.origin_full_positions.first().map(|position| position.get_first_col()).unwrap_or(0)
    }

    #[doc(alias = "getLineColPairs")]
    pub fn get_line_col_pairs(&self) -> Vec<(i32, i32)> {
        self.origin_full_positions.iter().map(|position| (position.get_first_line(), position.get_first_col())).collect()
    }

    #[doc(alias = "getAllMethodsUnderThisNamespace")]
    pub fn get_all_methods_under_this_namespace(&self, reg: &Registry) -> Vec<ArkMethod> {
        let mut methods = Vec::new();
        for class in self.get_classes(reg) {
            methods.extend(class.get_methods(reg, false));
        }
        for namespace in self.get_namespaces(reg) {
            methods.extend(namespace.get_all_methods_under_this_namespace(reg));
        }
        methods
    }

    #[doc(alias = "getAllClassesUnderThisNamespace")]
    pub fn get_all_classes_under_this_namespace(&self, reg: &Registry) -> Vec<ArkClass> {
        let mut classes = self.get_classes(reg);
        for namespace in self.get_namespaces(reg) {
            classes.extend(namespace.get_all_classes_under_this_namespace(reg));
        }
        classes
    }

    #[doc(alias = "getAllNamespacesUnderThisNamespace")]
    pub fn get_all_namespaces_under_this_namespace(&self, reg: &Registry) -> Vec<ArkNamespace> {
        let top = self.get_namespaces(reg);
        let mut descendants = Vec::new();
        for namespace in &top {
            descendants.extend(namespace.get_all_namespaces_under_this_namespace(reg));
        }
        let mut namespaces = top;
        namespaces.extend(descendants);
        namespaces
    }
}
