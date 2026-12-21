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

use std::sync::Arc;

use crate::base::ir::SharedStr;
use crate::base::names::source::ALL;
use crate::model::ark_class::ArkClass;
use crate::model::ark_export::ExportInfo;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_namespace::ArkNamespace;
use crate::registry::Registry;
use indexmap::{IndexMap, IndexSet};

pub mod language {
    pub const TYPESCRIPT: i32 = 0;
    pub const ARKTS1_1: i32 = 1;
    pub const ARKTS1_2: i32 = 2;
    pub const JAVASCRIPT: i32 = 3;
    pub const CXX: i32 = 4;
    pub const ABC: i32 = 5;
    pub const UNKNOWN: i32 = -1;
}

#[derive(Clone, Debug)]
pub struct ArkFile {
    pub language: i32,
    pub absolute_file_path: String,
    pub project_dir: String,
    pub source_code: Option<String>,
    pub line_starts: Option<Vec<u32>>,
    pub file_sig_id: i32,
    pub default_class_id: i32,
    pub project_file: bool,
    pub top_class_sig_ids: Arc<IndexSet<u32>>,
    pub top_namespace_sig_ids: Vec<u32>,
    pub anonymous_class_number: u32,
    pub anonymous_namespace_number: u32,
    pub oh_package_json5_path: Vec<String>,
    pub import_infos: Arc<IndexMap<SharedStr, ImportInfo>>,
    pub export_infos: Arc<IndexMap<SharedStr, ExportInfo>>,
}

impl ArkFile {
    pub fn new(language: i32) -> Self {
        Self {
            language,
            absolute_file_path: String::new(),
            project_dir: String::new(),
            source_code: None,
            line_starts: None,
            file_sig_id: 0,
            default_class_id: -1,
            project_file: false,
            top_class_sig_ids: Arc::new(IndexSet::new()),
            top_namespace_sig_ids: Vec::new(),
            anonymous_class_number: 0,
            anonymous_namespace_number: 0,
            oh_package_json5_path: Vec::new(),
            import_infos: Arc::new(IndexMap::new()),
            export_infos: Arc::new(IndexMap::new()),
        }
    }

    #[doc(alias = "getFileSigID")]
    pub fn get_file_sig_id(&self) -> i32 {
        self.file_sig_id
    }
    #[doc(alias = "getID")]
    pub fn get_id(&self) -> i32 {
        self.file_sig_id
    }
    #[doc(alias = "getDefaultClassID")]
    pub fn get_default_class_id(&self) -> i32 {
        self.default_class_id
    }
    #[doc(alias = "isProjectFile")]
    pub fn is_project_file(&self) -> bool {
        self.project_file
    }
    #[doc(alias = "getLanguage")]
    pub fn get_language(&self) -> i32 {
        self.language
    }

    #[doc(alias = "getFileSignature")]
    pub fn get_file_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::FileSignature {
        reg.file_sig_canonicalizer.get_ref(self.file_sig_id as usize).unwrap()
    }

    #[doc(alias = "getName")]
    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_file_signature(reg).file_name.clone()
    }
    #[doc(alias = "getProjectName")]
    pub fn get_project_name(&self, reg: &Registry) -> String {
        self.get_file_signature(reg).project_name.clone()
    }

    #[doc(alias = "getTopClassSigIDs")]
    pub fn get_top_class_sig_ids(&self) -> &IndexSet<u32> {
        self.top_class_sig_ids.as_ref()
    }
    #[doc(alias = "getTopNamespaceSigIDs")]
    pub fn get_top_namespace_sig_ids(&self) -> &[u32] {
        &self.top_namespace_sig_ids
    }

    #[doc(alias = "setDefaultClassID")]
    pub fn set_default_class_id(&mut self, id: i32) {
        self.default_class_id = id;
    }
    #[doc(alias = "setLanguage")]
    pub fn set_language(&mut self, language: i32) {
        self.language = language;
    }
    pub fn add_ark_class(&mut self, cls: &crate::model::ark_class::ArkClass) {
        let id = cls.get_class_sig_id();
        if id >= 0 {
            Arc::make_mut(&mut self.top_class_sig_ids).insert(id as u32);
        }
    }
    #[doc(alias = "getDefaultClass")]
    pub fn get_default_class(&self, reg: &Registry) -> Option<crate::model::ark_class::ArkClass> {
        if self.default_class_id >= 0 {
            reg.class_sig_canonicalizer.get_model(self.default_class_id as usize).cloned()
        } else {
            None
        }
    }

    #[doc(alias = "setFileSignature")]
    pub fn set_file_signature(&mut self, reg: &mut Registry, sig: &crate::model::ark_signature::FileSignature) {
        let existing = reg.file_sig_canonicalizer.get_existing_id(sig) as i32;
        self.file_sig_id = if existing >= 0 { existing } else { reg.file_sig_canonicalizer.get_or_create_id(sig) as i32 };
        if existing < 0 || reg.file_sig_canonicalizer.get_model(existing as usize).is_none() {
            reg.register_file(self.file_sig_id, self.clone());
        }
    }

    #[doc(alias = "setFilePath")]
    pub fn set_file_path(&mut self, path: &str) {
        self.absolute_file_path = path.to_string();
    }
    #[doc(alias = "getAbsoluteFilePath")]
    pub fn get_absolute_file_path(&self) -> &str {
        &self.absolute_file_path
    }
    #[doc(alias = "setProjectDir")]
    pub fn set_project_dir(&mut self, dir: &str) {
        self.project_dir = dir.to_string();
    }
    #[doc(alias = "getProjectDir")]
    pub fn get_project_dir(&self) -> &str {
        &self.project_dir
    }
    #[doc(alias = "setProjectFile")]
    pub fn set_project_file(&mut self, v: bool) {
        self.project_file = v;
    }
    #[doc(alias = "setSourceCode")]
    pub fn set_source_code(&mut self, code: &str) {
        self.source_code = Some(code.to_string());
    }
    #[doc(alias = "getSourceCode")]
    pub fn get_source_code(&self) -> Option<&str> {
        self.source_code.as_deref()
    }

    /// Mirrors `ArkFile.getCode()`; source text is retained during the build.
    #[doc(alias = "getCode")]
    pub fn get_code(&self) -> Option<&str> {
        self.get_source_code()
    }

    /// Returns the source text, re-reading it from disk when the build did not retain it.
    pub fn load_code(&self) -> Option<String> {
        if let Some(code) = &self.source_code {
            return Some(code.clone());
        }
        if self.absolute_file_path.is_empty() {
            return None;
        }
        std::fs::read_to_string(&self.absolute_file_path).ok()
    }

    pub fn clear_source_code(&mut self) {
        self.source_code = None;
    }
    #[doc(alias = "setLineStarts")]
    pub fn set_line_starts(&mut self, starts: Vec<u32>) {
        self.line_starts = Some(starts);
    }
    #[doc(alias = "getLineStarts")]
    pub fn get_line_starts(&self) -> Option<&[u32]> {
        self.line_starts.as_deref()
    }

    #[doc(alias = "getClasses")]
    pub fn get_classes(&self, reg: &Registry) -> Vec<crate::model::ark_class::ArkClass> {
        let mut result = Vec::new();
        for &id in self.top_class_sig_ids.iter() {
            if let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) {
                result.push(c.clone());
            }
        }
        result
    }

    pub fn add_import_info(&mut self, info: ImportInfo) {
        Arc::make_mut(&mut self.import_infos).insert(info.import_clause_name.clone(), info);
    }
    #[doc(alias = "getImportInfos")]
    pub fn get_import_infos(&self) -> Vec<ImportInfo> {
        self.import_infos.values().cloned().collect()
    }

    #[doc(alias = "getImportInfo")]
    pub fn get_import_info(&self, name: &str) -> Option<&ImportInfo> {
        self.import_infos.get(name)
    }

    #[doc(alias = "getExportInfo")]
    pub fn get_export_info(&self, name: &str) -> Option<&ExportInfo> {
        self.export_infos.get(name).filter(|info| name != ALL || info.get_from().is_some())
    }

    pub fn add_export_info(&mut self, info: ExportInfo) {
        Arc::make_mut(&mut self.export_infos).insert(info.export_clause_name.clone(), info);
    }
    #[doc(alias = "getExportInfos")]
    pub fn get_export_infos(&self) -> Vec<ExportInfo> {
        self.export_infos.iter().filter(|(k, v)| k.as_str() != ALL || v.get_from().is_some()).map(|(_, v)| v.clone()).collect()
    }

    pub fn add_namespace(&mut self, ns_sig_id: i32) {
        if ns_sig_id >= 0 && !self.top_namespace_sig_ids.contains(&(ns_sig_id as u32)) {
            self.top_namespace_sig_ids.push(ns_sig_id as u32);
        }
    }
    /// Trims the file-side indexes once the model is no longer mutated.
    pub fn compact_occupied_memory(&mut self) {
        self.top_namespace_sig_ids.shrink_to_fit();
    }

    #[doc(alias = "getNamespaces")]
    pub fn get_namespaces(&self, reg: &Registry) -> Vec<ArkNamespace> {
        self.top_namespace_sig_ids
            .iter()
            .filter_map(|&id| reg.namespace_sig_canonicalizer.get_model(id as usize).cloned())
            .collect()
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
        for class in self.get_classes(reg) {
            if class.get_name(reg) == class_name {
                return Some(class);
            }
        }
        for namespace in self.get_namespaces(reg) {
            if let Some(class) = find_class_in_namespace(&namespace, reg, class_name) {
                return Some(class);
            }
        }
        None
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

    #[doc(alias = "getSourceTextByFullPosition")]
    pub fn get_source_text_by_full_position(&self, position: &crate::base::position::FullPosition) -> Option<String> {
        slice_file_source(self, position)
    }

    #[doc(alias = "getImportInfoBy")]
    pub fn get_import_info_by(&self, name: &str) -> Option<&ImportInfo> {
        self.get_import_info(name)
    }

    #[doc(alias = "getExportInfoBy")]
    pub fn get_export_info_by(&self, reg: &Registry, name: &str) -> Option<ExportInfo> {
        let mut parts = name.split('.');
        let first = parts.next()?;
        let mut info = self.get_export_info(first)?.clone();
        for part in parts {
            let Some(crate::model::ark_export::ExportRef::Namespace(id)) = info.ark_export else {
                return None;
            };
            let namespace = reg.namespace_sig_canonicalizer.get_model(id as usize)?;
            info = namespace.export_infos.get(part)?.clone();
        }
        Some(info)
    }
}

fn find_class_in_namespace(namespace: &ArkNamespace, reg: &Registry, class_name: &str) -> Option<ArkClass> {
    if let Some(class) = namespace.get_class_with_name(reg, class_name) {
        return Some(class);
    }
    for child in namespace.get_namespaces(reg) {
        if let Some(class) = find_class_in_namespace(&child, reg, class_name) {
            return Some(class);
        }
    }
    None
}

/// Slices the retained source text of `file` using a model's origin position.
pub fn slice_file_source(file: &ArkFile, position: &crate::base::position::FullPosition) -> Option<String> {
    let source = file.load_code()?;
    let line_starts = file.get_line_starts()?;
    let text: Vec<u16> = source.encode_utf16().collect();
    crate::base::position::slice_source_by_full_position(&text, line_starts, position)
}
