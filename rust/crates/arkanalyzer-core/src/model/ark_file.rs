use std::sync::Arc;

use crate::common::registry::Registry;
use crate::common::ts_const::ALL;
use crate::model::ark_export::ExportInfo;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_namespace::ArkNamespace;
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
    pub import_infos: Arc<IndexMap<String, ImportInfo>>,
    pub export_infos: Arc<IndexMap<String, ExportInfo>>,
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

    pub fn get_file_sig_id(&self) -> i32 {
        self.file_sig_id
    }
    pub fn get_id(&self) -> i32 {
        self.file_sig_id
    }
    pub fn get_default_class_id(&self) -> i32 {
        self.default_class_id
    }
    pub fn is_project_file(&self) -> bool {
        self.project_file
    }
    pub fn get_language(&self) -> i32 {
        self.language
    }

    pub fn get_file_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::FileSignature {
        reg.file_sig_canonicalizer.get_ref(self.file_sig_id as usize).unwrap()
    }

    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_file_signature(reg).file_name.clone()
    }
    pub fn get_project_name(&self, reg: &Registry) -> String {
        self.get_file_signature(reg).project_name.clone()
    }

    pub fn get_top_class_sig_ids(&self) -> &IndexSet<u32> {
        self.top_class_sig_ids.as_ref()
    }
    pub fn get_top_namespace_sig_ids(&self) -> &[u32] {
        &self.top_namespace_sig_ids
    }

    pub fn set_default_class_id(&mut self, id: i32) {
        self.default_class_id = id;
    }
    pub fn set_language(&mut self, language: i32) {
        self.language = language;
    }
    pub fn add_ark_class(&mut self, cls: &crate::model::ark_class::ArkClass) {
        let id = cls.get_class_sig_id();
        if id >= 0 {
            Arc::make_mut(&mut self.top_class_sig_ids).insert(id as u32);
        }
    }
    pub fn get_default_class(&self, reg: &Registry) -> Option<crate::model::ark_class::ArkClass> {
        if self.default_class_id >= 0 {
            reg.class_sig_canonicalizer.get_model(self.default_class_id as usize).cloned()
        } else {
            None
        }
    }

    pub fn set_file_signature(&mut self, reg: &mut Registry, sig: &crate::model::ark_signature::FileSignature) {
        let existing = reg.file_sig_canonicalizer.get_existing_id(sig) as i32;
        self.file_sig_id = if existing >= 0 { existing } else { reg.file_sig_canonicalizer.get_or_create_id(sig) as i32 };
        if existing < 0 || reg.file_sig_canonicalizer.get_model(existing as usize).is_none() {
            reg.register_file(self.file_sig_id, self.clone());
        }
    }

    pub fn set_file_path(&mut self, path: &str) {
        self.absolute_file_path = path.to_string();
    }
    pub fn get_absolute_file_path(&self) -> &str {
        &self.absolute_file_path
    }
    pub fn set_project_dir(&mut self, dir: &str) {
        self.project_dir = dir.to_string();
    }
    pub fn get_project_dir(&self) -> &str {
        &self.project_dir
    }
    pub fn set_project_file(&mut self, v: bool) {
        self.project_file = v;
    }
    pub fn set_source_code(&mut self, code: &str) {
        self.source_code = Some(code.to_string());
    }
    pub fn get_source_code(&self) -> Option<&str> {
        self.source_code.as_deref()
    }

    /// Mirrors `ArkFile.getCode()`; source text is retained during the build.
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
    pub fn set_line_starts(&mut self, starts: Vec<u32>) {
        self.line_starts = Some(starts);
    }
    pub fn get_line_starts(&self) -> Option<&[u32]> {
        self.line_starts.as_deref()
    }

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
        Arc::make_mut(&mut self.import_infos).insert(info.get_import_clause_name().to_string(), info);
    }
    pub fn get_import_infos(&self) -> Vec<ImportInfo> {
        self.import_infos.values().cloned().collect()
    }

    pub fn add_export_info(&mut self, info: ExportInfo) {
        Arc::make_mut(&mut self.export_infos).insert(info.get_export_clause_name().to_string(), info);
    }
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

    pub fn get_namespaces(&self, reg: &Registry) -> Vec<ArkNamespace> {
        self.top_namespace_sig_ids
            .iter()
            .filter_map(|&id| reg.namespace_sig_canonicalizer.get_model(id as usize).cloned())
            .collect()
    }
}

/// Slices the retained source text of `file` using a model's origin position.
pub fn slice_file_source(file: &ArkFile, position: &crate::base::position::FullPosition) -> Option<String> {
    let source = file.load_code()?;
    let line_starts = file.get_line_starts()?;
    let text: Vec<u16> = source.encode_utf16().collect();
    crate::base::position::slice_source_by_full_position(&text, line_starts, position)
}
