use crate::base::position::FullPosition;
use crate::common::registry::Registry;
use crate::model::ark_base_model::{BaseModel, CLASS_SPECIFIC_TAG_SHIFT};
use crate::model::ark_field::ArkField;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, FieldSignature};
use indexmap::IndexMap;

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
    pub source_code: Option<String>,
    pub origin_full_position: Option<FullPosition>,
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub class_sig_id: i32,
    pub default_method_sig_id: Option<u32>,
    pub instance_init_method_sig_id: Option<u32>,
    pub static_init_method_sig_id: Option<u32>,
    pub heritage_classes: IndexMap<String, Option<HeritageClassWithInfo>>,
    pub generic_type_ids: Option<Vec<u32>>,
    pub real_type_ids: Option<Vec<u32>>,
    pub method_name_index: IndexMap<String, Vec<crate::base::ids::MethodId>>,
    pub static_method_name_index: IndexMap<String, Vec<crate::base::ids::MethodId>>,
    pub extended_class_sig_ids: Vec<u32>,
    pub top_field_sig_ids: Vec<u32>,
    pub top_static_field_sig_ids: Vec<u32>,
    pub anonymous_method_number: u32,
    pub index_signature_number: u32,
    pub parameter_property_defaults: IndexMap<String, u32>,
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
            method_name_index: IndexMap::new(),
            static_method_name_index: IndexMap::new(),
            extended_class_sig_ids: Vec::new(),
            top_field_sig_ids: Vec::new(),
            top_static_field_sig_ids: Vec::new(),
            anonymous_method_number: 0,
            index_signature_number: 0,
            parameter_property_defaults: IndexMap::new(),
        }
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

    pub fn get_category(&self) -> u32 {
        self.base.get_tag_value(CLASS_CATEGORY_MASK, CLASS_CATEGORY_SHIFT)
    }
    pub fn set_category(&mut self, category: u32) {
        self.base.set_tag_value(CLASS_CATEGORY_MASK, CLASS_CATEGORY_SHIFT, category);
    }
    pub fn set_modifiers(&mut self, modifiers: u32) {
        self.base.set_modifiers(modifiers);
    }
    pub fn set_decorators(&mut self, decorators: Vec<crate::base::decorator::Decorator>) {
        self.base.set_decorators(decorators);
    }

    pub fn get_class_sig_id(&self) -> i32 {
        self.class_sig_id
    }
    pub fn get_id(&self) -> i32 {
        self.class_sig_id
    }
    pub fn get_declaring_file_id(&self) -> i32 {
        self.declaring_file_id
    }
    pub fn get_declaring_namespace_sig_id(&self) -> Option<i32> {
        self.declaring_namespace_sig_id
    }

    pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a crate::model::ark_signature::ClassSignature {
        if self.class_sig_id >= 0 {
            if let Some(sig) = reg.class_sig_canonicalizer.get_ref(self.class_sig_id as usize) {
                return sig;
            }
        }
        reg.class_sig_canonicalizer.get_ref(0).unwrap()
    }

    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).class_name.clone()
    }

    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        reg.file_sig_canonicalizer.get_model(self.declaring_file_id.max(0) as usize).cloned()
    }

    pub fn get_declaring_ark_namespace(&self, reg: &Registry) -> Option<crate::model::ark_namespace::ArkNamespace> {
        let id = self.declaring_namespace_sig_id?;
        reg.namespace_sig_canonicalizer.get_model(id.max(0) as usize).cloned()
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
        if let Some(code) = &self.source_code {
            return Some(code.clone());
        }
        let file = self.get_declaring_ark_file(reg)?;
        crate::model::ark_file::slice_file_source(&file, self.origin_full_position.as_ref()?)
    }

    pub fn get_language(&self, reg: &Registry) -> i32 {
        reg.file_sig_canonicalizer
            .get_model(self.declaring_file_id.max(0) as usize)
            .map(|file| file.get_language())
            .unwrap_or(-1)
    }

    pub fn is_default_ark_class(&self, reg: &Registry) -> bool {
        self.get_name(reg) == crate::common::consts::DEFAULT_ARK_CLASS_NAME
    }
    pub fn is_declare(&self) -> bool {
        self.base.contains_modifier(crate::model::ark_base_model::modifier_type::DECLARE)
    }

    pub fn get_origin_full_position(&self) -> Option<FullPosition> {
        self.origin_full_position
    }
    pub fn set_origin_full_position(&mut self, position: FullPosition) {
        self.origin_full_position = Some(position);
    }

    pub fn get_generic_type_ids(&self) -> Option<&[u32]> {
        self.generic_type_ids.as_deref()
    }
    pub fn get_real_type_ids(&self) -> Option<&[u32]> {
        self.real_type_ids.as_deref()
    }
    pub fn set_generic_type_ids(&mut self, ids: Option<Vec<u32>>) {
        self.generic_type_ids = ids;
    }
    pub fn set_real_type_ids(&mut self, ids: Option<Vec<u32>>) {
        self.real_type_ids = ids;
    }

    pub fn get_top_field_sig_ids(&self) -> &[u32] {
        &self.top_field_sig_ids
    }
    pub fn get_top_static_field_sig_ids(&self) -> &[u32] {
        &self.top_static_field_sig_ids
    }
    pub fn get_extended_class_sig_ids(&self) -> &[u32] {
        &self.extended_class_sig_ids
    }

    pub fn set_signature(&mut self, reg: &mut Registry, class_sig: &ClassSignature) {
        let existing = reg.class_sig_canonicalizer.get_existing_id(class_sig);
        self.class_sig_id = if existing >= 0 {
            existing as i32
        } else {
            reg.class_sig_canonicalizer.get_or_create_id(class_sig) as i32
        };
    }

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
        if let Some(declares) = method.get_declare_sig_ids() {
            for &declare_id in declares {
                if declare_id > 0 && declare_id != id {
                    let mut should_set = true;
                    if let Some(existing) = reg.method_sig_canonicalizer.get_model(declare_id as usize) {
                        if existing.get_body().is_some() && method.get_body().is_none() {
                            should_set = false;
                        }
                    }
                    if should_set {
                        reg.method_sig_canonicalizer.set_model(declare_id as usize, method.clone());
                    }
                }
            }
        }
        let name = method.get_name(reg);
        let method_id = crate::base::ids::MethodId::new(id);
        if method.is_static() {
            self.static_method_name_index.insert(name, vec![method_id]);
        } else {
            self.method_name_index.insert(name, vec![method_id]);
        }
    }

    /// Removes `method` from this class and from the registry, mirroring `ArkClass.removeMethod`.
    pub fn remove_method(&mut self, reg: &mut Registry, method: &ArkMethod) -> bool {
        let Some(id) = method.get_method_sig_id() else {
            return false;
        };
        let name = method.get_name(reg);
        let index = if method.is_static() { &mut self.static_method_name_index } else { &mut self.method_name_index };
        let mut removed = false;
        if let Some(ids) = index.get_mut(&name) {
            if let Some(position) = ids.iter().position(|candidate| candidate.get() == id) {
                ids.remove(position);
                removed = true;
                if ids.is_empty() {
                    index.shift_remove(&name);
                }
            }
        }
        if removed {
            reg.method_sig_canonicalizer.remove_model(id as usize);
        }
        removed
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
        for ids in self.method_name_index.values_mut() {
            ids.shrink_to_fit();
        }
        for ids in self.static_method_name_index.values_mut() {
            ids.shrink_to_fit();
        }
    }

    pub fn get_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod> {
        let ids = self.method_name_index.get(name)?;
        for &id in ids {
            if let Some(m) = reg.method_sig_canonicalizer.get_model(id.get() as usize) {
                return Some(m.clone());
            }
        }
        None
    }

    pub fn get_static_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod> {
        let ids = self.static_method_name_index.get(name)?;
        for &id in ids {
            if let Some(m) = reg.method_sig_canonicalizer.get_model(id.get() as usize) {
                return Some(m.clone());
            }
        }
        None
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

    pub fn get_field_with_name(&self, reg: &mut Registry, name: &str) -> Option<ArkField> {
        for &field_id in &self.top_field_sig_ids {
            if let Some(field) = reg.field_sig_canonicalizer.get_model(field_id as usize) {
                if field.get_name(reg) == name {
                    return Some(field.clone());
                }
            }
        }
        let probe = FieldSignature::new_class(name, self.class_sig_id, reg.unknown_type_id(), false, None);
        let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
        if id >= 0 { reg.field_sig_canonicalizer.get_model(id as usize).cloned() } else { None }
    }

    pub fn get_static_field_with_name(&self, reg: &mut Registry, name: &str) -> Option<ArkField> {
        for &field_id in &self.top_static_field_sig_ids {
            if let Some(field) = reg.field_sig_canonicalizer.get_model(field_id as usize) {
                if field.get_name(reg) == name {
                    return Some(field.clone());
                }
            }
        }
        let probe = FieldSignature::new_class(name, self.class_sig_id, reg.unknown_type_id(), true, None);
        let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
        if id >= 0 { reg.field_sig_canonicalizer.get_model(id as usize).cloned() } else { None }
    }

    pub fn get_fields(&self, reg: &Registry) -> Vec<ArkField> {
        let mut result = Vec::new();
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

    pub fn get_methods(&self, reg: &Registry, generated: bool) -> Vec<ArkMethod> {
        let mut ids: indexmap::IndexSet<crate::base::ids::MethodId> = indexmap::IndexSet::new();
        for entry in self.method_name_index.values() {
            for &id in entry {
                ids.insert(id);
            }
        }
        for entry in self.static_method_name_index.values() {
            for &id in entry {
                ids.insert(id);
            }
        }
        let mut result = Vec::new();
        for id in ids {
            if let Some(m) = reg.method_sig_canonicalizer.get_model(id.get() as usize) {
                if generated || !m.is_generated() {
                    result.push(m.clone());
                }
            }
        }
        result
    }

    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }
    pub fn get_decorators(&self) -> Vec<crate::base::decorator::Decorator> {
        self.base.get_decorators().to_vec()
    }
    pub fn has_component_decorator(&self) -> bool {
        self.base.has_component_decorator()
    }
    pub fn get_super_class_name(&self) -> String {
        let name = self.heritage_classes.keys().next().cloned().unwrap_or_default();
        if name.is_empty() && self.get_category() == class_category::STRUCT {
            "CustomComponent".to_string()
        } else {
            name
        }
    }
    pub fn get_implemented_interface_names(&self) -> Vec<String> {
        if self.get_category() == class_category::INTERFACE {
            return Vec::new();
        }
        self.heritage_classes.keys().skip(1).cloned().collect()
    }
}
