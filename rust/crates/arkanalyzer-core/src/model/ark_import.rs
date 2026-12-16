use crate::base::position::FullPosition;
use crate::model::ark_base_model::{BaseModel, CLASS_SPECIFIC_TAG_SHIFT};
use crate::model::ark_export::ExportInfo;

pub mod import_type {
    pub const NONE_IMPORT: u32 = 0;
    pub const IDENTIFIER_IMPORT: u32 = 1;
    pub const NAMED_IMPORTS_IMPORT: u32 = 2;
    pub const NAMESPACE_IMPORT: u32 = 3;
    pub const EQUALS_IMPORT: u32 = 4;
    pub const TYPE_ALIAS_IMPORT: u32 = 5;
}

pub const IMPORT_TYPE_SHIFT: u32 = CLASS_SPECIFIC_TAG_SHIFT;
pub const IMPORT_TYPE_MASK: u32 = 0x7 << IMPORT_TYPE_SHIFT;

#[derive(Clone, Debug, Default)]
pub struct ImportInfo {
    pub base: BaseModel,
    pub import_clause_name: String,
    pub import_from: Option<String>,
    pub name_before_as: Option<String>,
    pub declaring_file_id: i32,
    pub origin_full_position: FullPosition,
    pub item_origin_full_position: Option<FullPosition>,
    pub source_code: Option<String>,
    pub lazy_export_info: Option<Box<ExportInfo>>,
}

impl ImportInfo {
    pub fn get_origin_name(&self) -> String {
        self.name_before_as.clone().unwrap_or_else(|| self.import_clause_name.clone())
    }
    pub fn get_import_clause_name(&self) -> &str {
        &self.import_clause_name
    }
    pub fn set_import_type_tag(&mut self, t: u32) {
        self.base.set_tag_value(IMPORT_TYPE_MASK, IMPORT_TYPE_SHIFT, t);
    }
    pub fn get_import_type_tag(&self) -> u32 {
        self.base.get_tag_value(IMPORT_TYPE_MASK, IMPORT_TYPE_SHIFT)
    }
    pub fn get_import_type(&self) -> &'static str {
        match self.get_import_type_tag() {
            import_type::IDENTIFIER_IMPORT => "Identifier",
            import_type::NAMED_IMPORTS_IMPORT => "NamedImports",
            import_type::NAMESPACE_IMPORT => "NamespaceImport",
            import_type::EQUALS_IMPORT => "EqualsImport",
            import_type::TYPE_ALIAS_IMPORT => "TypeAlias",
            _ => "",
        }
    }
    pub fn get_origin_full_position(&self) -> &FullPosition {
        &self.origin_full_position
    }

    pub fn get_item_origin_full_position(&self) -> Option<&FullPosition> {
        self.item_origin_full_position.as_ref()
    }

    pub fn get_origin_ts_position(&self) -> Option<(u32, u32)> {
        let position = self.item_origin_full_position.as_ref().unwrap_or(&self.origin_full_position);
        Some((position.get_first_line() as u32, position.get_first_col() as u32))
    }

    pub fn get_source_code(&self) -> Option<&str> {
        self.source_code.as_deref()
    }

    pub fn get_from(&self) -> Option<&str> {
        self.import_from.as_deref()
    }
    pub fn get_name_before_as(&self) -> Option<&str> {
        self.name_before_as.as_deref()
    }
    pub fn is_default(&self) -> bool {
        if self.name_before_as.as_deref() == Some("default") {
            return true;
        }
        self.get_import_type_tag() == import_type::IDENTIFIER_IMPORT
    }
}
