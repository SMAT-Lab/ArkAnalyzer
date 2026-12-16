use crate::base::position::FullPosition;
use crate::common::registry::Registry;
use crate::common::ts_const::ALL;
use crate::model::ark_base_model::BaseModel;
use crate::model::ark_class::ArkClass;
use crate::model::ark_export::ExportInfo;
use indexmap::IndexMap;

#[derive(Clone, Debug)]
pub struct ArkNamespace {
    pub base: BaseModel,
    pub source_codes: Option<Vec<String>>,
    pub origin_full_positions: Vec<FullPosition>,
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub namespace_sig_id: i32,
    pub export_infos: IndexMap<String, ExportInfo>,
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

    pub fn get_namespace_sig_id(&self) -> i32 {
        self.namespace_sig_id
    }
    pub fn get_id(&self) -> i32 {
        self.namespace_sig_id
    }
    pub fn get_declaring_file_id(&self) -> i32 {
        self.declaring_file_id
    }
    pub fn get_declaring_namespace_sig_id(&self) -> Option<i32> {
        self.declaring_namespace_sig_id
    }
    pub fn get_default_class_sig_id(&self) -> i32 {
        self.default_class_sig_id
    }

    pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::NamespaceSignature {
        if self.namespace_sig_id >= 0 {
            if let Some(sig) = reg.namespace_sig_canonicalizer.get_ref(self.namespace_sig_id as usize) {
                return sig;
            }
        }
        reg.namespace_sig_canonicalizer.get_ref(0).unwrap()
    }

    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).namespace_name.clone()
    }

    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        reg.file_sig_canonicalizer.get_model(self.declaring_file_id.max(0) as usize).cloned()
    }

    pub fn get_codes(&self) -> &[String] {
        self.source_codes.as_deref().unwrap_or(&[])
    }

    pub fn get_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_comments()
    }

    pub fn get_trailing_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_trailing_comments()
    }

    pub fn get_jsdoc(&self) -> Vec<crate::model::ark_metadata::JsDocBlock> {
        self.base.get_jsdoc()
    }

    pub fn get_code(&self, reg: &Registry) -> Option<String> {
        if let Some(code) = self.get_codes().first() {
            return Some(code.clone());
        }
        let file = self.get_declaring_ark_file(reg)?;
        crate::model::ark_file::slice_file_source(&file, self.origin_full_positions.first()?)
    }

    pub fn get_top_class_sig_ids(&self) -> &[u32] {
        &self.top_class_sig_ids
    }
    pub fn get_top_namespace_sig_ids(&self) -> &[u32] {
        &self.top_namespace_sig_ids
    }

    pub fn add_ark_class(&mut self, cls: &ArkClass) {
        let id = cls.get_class_sig_id();
        if id >= 0 && !self.top_class_sig_ids.contains(&(id as u32)) {
            self.top_class_sig_ids.push(id as u32);
        }
    }
    pub fn get_classes(&self, reg: &Registry) -> Vec<ArkClass> {
        self.top_class_sig_ids.iter().filter_map(|&id| reg.class_sig_canonicalizer.get_model(id as usize).cloned()).collect()
    }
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
    pub fn get_namespaces(&self, reg: &Registry) -> Vec<ArkNamespace> {
        self.top_namespace_sig_ids
            .iter()
            .filter_map(|&id| reg.namespace_sig_canonicalizer.get_model(id as usize).cloned())
            .collect()
    }

    pub fn add_export_info(&mut self, info: ExportInfo) {
        self.export_infos.insert(info.get_export_clause_name().to_string(), info);
    }
    pub fn get_export_infos(&self) -> Vec<ExportInfo> {
        self.export_infos.iter().filter(|(k, v)| k.as_str() != ALL || v.get_from().is_some()).map(|(_, v)| v.clone()).collect()
    }

    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }
    pub fn set_modifiers(&mut self, modifiers: u32) {
        self.base.set_modifiers(modifiers);
    }
    pub fn is_exported(&self) -> bool {
        self.base.is_export()
    }
}
