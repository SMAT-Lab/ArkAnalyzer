use crate::base::position::FullPosition;
use crate::model::ark_base_model::{BaseModel, CLASS_SPECIFIC_TAG_SHIFT, modifier_type};

pub mod export_type {
    pub const NAME_SPACE: u32 = 0;
    pub const CLASS: u32 = 1;
    pub const METHOD: u32 = 2;
    pub const LOCAL: u32 = 3;
    pub const TYPE: u32 = 4;
    pub const UNKNOWN: u32 = 9;
}

pub const EXPORT_TYPE_SHIFT: u32 = CLASS_SPECIFIC_TAG_SHIFT;
pub const EXPORT_TYPE_MASK: u32 = 0xF << EXPORT_TYPE_SHIFT;

#[derive(Clone, Debug)]
pub enum ExportRef {
    Namespace(u32),
    Class(u32),
    Method(u32),
    Local(String),
}

#[derive(Clone, Debug, Default)]
pub struct ExportInfo {
    pub base: BaseModel,
    pub name_before_as: Option<String>,
    pub export_clause_name: String,
    pub ark_export: Option<ExportRef>,
    pub export_from: Option<String>,
    pub origin_full_position: FullPosition,
    pub source_code: Option<String>,
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<u32>,
}

impl ExportInfo {
    pub fn get_from(&self) -> Option<&str> {
        self.export_from.as_deref()
    }
    pub fn get_origin_name(&self) -> String {
        self.name_before_as.clone().unwrap_or_else(|| self.export_clause_name.clone())
    }
    pub fn get_export_clause_name(&self) -> &str {
        &self.export_clause_name
    }
    pub fn set_export_clause_type(&mut self, t: u32) {
        self.base.set_tag_value(EXPORT_TYPE_MASK, EXPORT_TYPE_SHIFT, t);
    }
    pub fn get_export_clause_type(&self) -> u32 {
        self.base.get_tag_value(EXPORT_TYPE_MASK, EXPORT_TYPE_SHIFT)
    }
    pub fn get_name_before_as(&self) -> Option<&str> {
        self.name_before_as.as_deref()
    }
    pub fn is_default(&self) -> bool {
        if self.export_from.is_some() {
            return self.name_before_as.as_deref() == Some(crate::common::ts_const::DEFAULT);
        }
        self.base.contains_modifier(modifier_type::DEFAULT)
    }
    pub fn get_origin_full_position(&self) -> FullPosition {
        self.origin_full_position
    }
}
