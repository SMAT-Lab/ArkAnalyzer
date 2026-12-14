use crate::base::decorator::Decorator;
use crate::base::position::FullPosition;
use crate::common::registry::Registry;
use crate::model::ark_base_model::{BaseModel, CLASS_SPECIFIC_TAG_SHIFT, base_model_tag, modifier_type};
use crate::model::ark_signature::FieldSignature;

pub mod field_category {
    pub const PROPERTY_DECLARATION: u32 = 0;
    pub const PROPERTY_ASSIGNMENT: u32 = 1;
    pub const SHORT_HAND_PROPERTY_ASSIGNMENT: u32 = 2;
    pub const SPREAD_ASSIGNMENT: u32 = 3;
    pub const PROPERTY_SIGNATURE: u32 = 4;
    pub const ENUM_MEMBER: u32 = 5;
    pub const INDEX_SIGNATURE: u32 = 6;
    pub const GET_ACCESSOR: u32 = 7;
    pub const PARAMETER_PROPERTY: u32 = 8;
}

pub const FIELD_CATEGORY_SHIFT: u32 = CLASS_SPECIFIC_TAG_SHIFT;
pub const FIELD_CATEGORY_MASK: u32 = 0xf << FIELD_CATEGORY_SHIFT;

#[derive(Clone, Debug)]
pub struct ArkField {
    pub base: BaseModel,
    pub declaring_class_id: i32,
    pub field_sig_id: i32,
    pub origin_full_position: FullPosition,
    pub source_code: Option<String>,
    pub initializer: Vec<u32>,
}

impl Default for ArkField {
    fn default() -> Self {
        Self {
            base: BaseModel::default(),
            declaring_class_id: -1,
            field_sig_id: -1,
            origin_full_position: FullPosition::DEFAULT,
            source_code: None,
            initializer: Vec::new(),
        }
    }
}

impl ArkField {
    pub fn new(declaring_class_id: i32) -> Self {
        Self {
            declaring_class_id,
            ..Self::default()
        }
    }

    pub fn get_category(&self) -> u32 {
        self.base.get_tag_value(FIELD_CATEGORY_MASK, FIELD_CATEGORY_SHIFT)
    }
    pub fn set_category(&mut self, category: u32) {
        self.base.set_tag_value(FIELD_CATEGORY_MASK, FIELD_CATEGORY_SHIFT, category);
    }

    pub fn get_field_sig_id(&self) -> i32 {
        self.field_sig_id
    }
    pub fn get_id(&self) -> i32 {
        self.field_sig_id
    }
    pub fn get_declaring_class_id(&self) -> i32 {
        self.declaring_class_id
    }

    pub fn get_declaring_ark_class(&self, reg: &Registry) -> Option<crate::model::ark_class::ArkClass> {
        reg.class_sig_canonicalizer.get_model(self.declaring_class_id.max(0) as usize).cloned()
    }

    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        self.get_declaring_ark_class(reg)?.get_declaring_ark_file(reg)
    }

    pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::FieldSignature {
        if self.field_sig_id >= 0 {
            if let Some(sig) = reg.field_sig_canonicalizer.get_ref(self.field_sig_id as usize) {
                return sig;
            }
        }
        reg.field_sig_canonicalizer.get_ref(0).unwrap()
    }

    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).field_name.clone()
    }

    pub fn get_language(&self, reg: &Registry) -> i32 {
        reg.class_sig_canonicalizer
            .get_model(self.declaring_class_id.max(0) as usize)
            .map(|class| class.get_language(reg))
            .unwrap_or(-1)
    }
    pub fn get_type_id(&self, reg: &Registry) -> u32 {
        self.get_signature(reg).type_id
    }
    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }
    pub fn get_decorators(&self) -> Vec<crate::base::decorator::Decorator> {
        self.base.get_decorators().to_vec()
    }

    pub fn set_signature(&mut self, reg: &mut Registry, field_sig: &FieldSignature) {
        let existing = reg.field_sig_canonicalizer.get_existing_id(field_sig);
        self.field_sig_id = if existing >= 0 {
            existing as i32
        } else {
            reg.field_sig_canonicalizer.get_or_create_id(field_sig) as i32
        };
        if existing < 0 || reg.field_sig_canonicalizer.get_model(self.field_sig_id as usize).is_none() {
            reg.register_field(self.field_sig_id, self.clone());
        }
    }

    pub fn is_static(&self) -> bool {
        self.base.is_static()
    }
    pub fn add_modifier(&mut self, modifier: u32) {
        self.base.add_modifier(modifier);
    }
    pub fn set_decorators(&mut self, decorators: Vec<Decorator>) {
        self.base.set_decorators(decorators);
    }

    pub fn set_question_token(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::QUESTION_TOKEN);
        } else {
            self.base.remove_tag(base_model_tag::QUESTION_TOKEN);
        }
    }
    pub fn set_exclamation_token(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::EXCLAMATION_TOKEN);
        } else {
            self.base.remove_tag(base_model_tag::EXCLAMATION_TOKEN);
        }
    }
    pub fn get_question_token(&self) -> bool {
        self.base.contains_tag(base_model_tag::QUESTION_TOKEN)
    }
    pub fn get_exclamation_token(&self) -> bool {
        self.base.contains_tag(base_model_tag::EXCLAMATION_TOKEN)
    }

    pub fn set_origin_full_position(&mut self, position: FullPosition) {
        self.origin_full_position = position;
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

    pub fn get_code(&self) -> Option<&str> {
        self.source_code.as_deref()
    }

    pub fn set_source_code(&mut self, source_code: Option<String>) {
        self.source_code = source_code;
    }

    pub fn get_origin_full_position(&self) -> FullPosition {
        self.origin_full_position
    }

    pub fn get_initializer(&self) -> &[u32] {
        &self.initializer
    }
    pub fn set_initializer(&mut self, initializer: Vec<u32>) {
        self.initializer = initializer;
    }

    pub fn is_public(&self, reg: &Registry) -> bool {
        let class_category = if self.declaring_class_id >= 0 {
            reg.class_sig_canonicalizer.get_model(self.declaring_class_id as usize).map(|c| c.get_category())
        } else {
            None
        };
        if !self.base.contains_modifier(modifier_type::PUBLIC)
            && !self.base.contains_modifier(modifier_type::PRIVATE)
            && !self.base.contains_modifier(modifier_type::PROTECTED)
            && matches!(
                class_category,
                Some(crate::model::ark_class::class_category::CLASS | crate::model::ark_class::class_category::INTERFACE | crate::model::ark_class::class_category::OBJECT)
            )
        {
            return true;
        }
        self.base.contains_modifier(modifier_type::PUBLIC)
    }

    pub fn clear_all_references(&mut self) {
        self.initializer.clear();
        self.declaring_class_id = -1;
        self.source_code = None;
    }
}
