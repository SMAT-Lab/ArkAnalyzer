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

use crate::base::decorator::Decorator;
use crate::model::ark_metadata::{ArkMetadata, ArkMetadataKind, ArkMetadataType, CommentItem, JsDocBlock};
use crate::utils::lazy_collections::LazyVec;

pub mod modifier_type {
    pub const PRIVATE: u32 = 1;
    pub const PROTECTED: u32 = 1 << 1;
    pub const PUBLIC: u32 = 1 << 2;
    pub const EXPORT: u32 = 1 << 3;
    pub const STATIC: u32 = 1 << 4;
    pub const ABSTRACT: u32 = 1 << 5;
    pub const ASYNC: u32 = 1 << 6;
    pub const CONST: u32 = 1 << 7;
    pub const ACCESSOR: u32 = 1 << 8;
    pub const DEFAULT: u32 = 1 << 9;
    pub const IN: u32 = 1 << 10;
    pub const READONLY: u32 = 1 << 11;
    pub const OUT: u32 = 1 << 12;
    pub const OVERRIDE: u32 = 1 << 13;
    pub const DECLARE: u32 = 1 << 14;
    pub const TYPE: u32 = 1 << 15;
    pub const LAZY: u32 = 1 << 16;
    pub const AUTO: u32 = 1 << 20;
    pub const EXTERN: u32 = 1 << 21;
    pub const FRIEND: u32 = 1 << 22;
    pub const VIRTUAL: u32 = 1 << 23;
    pub const PURE_VIRTUAL: u32 = 1 << 24;
    pub const INLINE: u32 = 1 << 25;
    pub const MUTABLE: u32 = 1 << 26;
    pub const EXPLICIT: u32 = 1 << 27;
    pub const CONSTEXPR: u32 = 1 << 28;
    pub const VOLATILE: u32 = 1 << 29;
    pub const NOEXCEPT: u32 = 1 << 30;
}

pub const MODIFIER_TYPE_MASK: u32 = 0xffff;
pub const CLASS_SPECIFIC_TAG_SHIFT: u32 = 16;

pub mod base_model_tag {
    pub const GENERATED: u32 = 1;
    pub const ASTERISK_TOKEN: u32 = 1 << 1;
    pub const QUESTION_TOKEN: u32 = 1 << 2;
    pub const EXCLAMATION_TOKEN: u32 = 1 << 3;
}

const MODIFIER_TYPE_STRINGS: [&str; 15] = [
    "private",
    "protected",
    "public",
    "export",
    "static",
    "abstract",
    "async",
    "const",
    "accessor",
    "default",
    "in",
    "readonly",
    "out",
    "override",
    "declare",
];

pub fn modifier_kind2_enum(kind: u16) -> u32 {
    match kind {
        127 => modifier_type::ABSTRACT,
        128 => modifier_type::ACCESSOR,
        133 => modifier_type::ASYNC,
        86 => modifier_type::CONST,
        137 => modifier_type::DECLARE,
        89 => modifier_type::DEFAULT,
        94 => modifier_type::EXPORT,
        102 => modifier_type::IN,
        122 => modifier_type::PRIVATE,
        123 => modifier_type::PROTECTED,
        124 => modifier_type::PUBLIC,
        147 => modifier_type::READONLY,
        146 => modifier_type::OUT,
        163 => modifier_type::OVERRIDE,
        125 => modifier_type::STATIC,
        155 => modifier_type::TYPE,
        156 => modifier_type::LAZY,
        _ => 0,
    }
}

pub fn modifiers2string_array(mut modifiers: u32) -> Vec<String> {
    let mut strs = Vec::new();
    for s in MODIFIER_TYPE_STRINGS {
        if modifiers & 0x01 != 0 {
            strs.push(s.to_string());
        }
        modifiers >>= 1;
    }
    strs
}

pub const COMPONENT_DECORATORS: [&str; 4] = ["Reusable", "Component", "ComponentV2", "CustomDialog"];
pub const ENTRY_DECORATOR: &str = "Entry";
pub const BUILDER_DECORATOR: &str = "Builder";
pub const BUILDER_PARAM_DECORATOR: &str = "BuilderParam";

const COMPONENT_MEMBER_DECORATORS: [&str; 15] = [
    "State",
    "Prop",
    "Link",
    "StorageProp",
    "StorageLink",
    "Provide",
    "Consume",
    "ObjectLink",
    "LocalStorageLink",
    "LocalStorageProp",
    "Local",
    "Param",
    "Event",
    "Provider",
    "Consumer",
];

#[derive(Clone, Debug, Default)]
pub struct BaseModel {
    pub modifiers: u32,
    pub tags: u32,
    pub decorators: LazyVec<Decorator>,
    pub metadata: Option<Box<ArkMetadata>>,
}

impl BaseModel {
    #[doc(alias = "getMetadata")]
    pub fn get_metadata(&self, kind: ArkMetadataKind) -> Option<&ArkMetadataType> {
        self.metadata.as_deref().and_then(|m| m.get(kind))
    }

    /// Returns the leading comments recorded for this model.
    #[doc(alias = "getComments")]
    pub fn get_comments(&self) -> Vec<CommentItem> {
        match self.get_metadata(ArkMetadataKind::LeadingComments) {
            Some(ArkMetadataType::Comments(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    /// Returns the trailing comments recorded for this model.
    #[doc(alias = "getTrailingComments")]
    pub fn get_trailing_comments(&self) -> Vec<CommentItem> {
        match self.get_metadata(ArkMetadataKind::TrailingComments) {
            Some(ArkMetadataType::Comments(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    /// Returns the parsed JSDoc blocks recorded for this model.
    #[doc(alias = "getJsdoc")]
    pub fn get_jsdoc(&self) -> Vec<JsDocBlock> {
        match self.get_metadata(ArkMetadataKind::JsDoc) {
            Some(ArkMetadataType::JsDoc(blocks)) => blocks.clone(),
            _ => Vec::new(),
        }
    }

    #[doc(alias = "setMetadata")]
    pub fn set_metadata(&mut self, kind: ArkMetadataKind, value: ArkMetadataType) {
        self.metadata.get_or_insert_with(|| Box::new(ArkMetadata::new())).set(kind, value);
    }

    #[doc(alias = "getModifiers")]
    pub fn get_modifiers(&self) -> u32 {
        self.modifiers
    }

    #[doc(alias = "setModifiers")]
    pub fn set_modifiers(&mut self, modifiers: u32) {
        if modifiers != 0 {
            self.modifiers = modifiers;
        }
    }

    pub fn add_modifier(&mut self, modifier: u32) {
        self.modifiers |= modifier;
    }

    pub fn remove_modifier(&mut self, modifier: u32) {
        self.modifiers &= MODIFIER_TYPE_MASK ^ modifier;
    }

    pub fn contains_modifier(&self, modifier: u32) -> bool {
        (self.modifiers & modifier) == modifier
    }

    #[doc(alias = "isStatic")]
    pub fn is_static(&self) -> bool {
        self.contains_modifier(modifier_type::STATIC)
    }
    #[doc(alias = "isProtected")]
    pub fn is_protected(&self) -> bool {
        self.contains_modifier(modifier_type::PROTECTED)
    }
    #[doc(alias = "isPrivate")]
    pub fn is_private(&self) -> bool {
        self.contains_modifier(modifier_type::PRIVATE)
    }
    #[doc(alias = "isPublic")]
    pub fn is_public(&self) -> bool {
        self.contains_modifier(modifier_type::PUBLIC)
    }
    #[doc(alias = "isReadonly")]
    pub fn is_readonly(&self) -> bool {
        self.contains_modifier(modifier_type::READONLY)
    }
    #[doc(alias = "isAbstract")]
    pub fn is_abstract(&self) -> bool {
        self.contains_modifier(modifier_type::ABSTRACT)
    }
    #[doc(alias = "isExport")]
    pub fn is_export(&self) -> bool {
        self.contains_modifier(modifier_type::EXPORT)
    }
    #[doc(alias = "isDefault")]
    pub fn is_default(&self) -> bool {
        self.contains_modifier(modifier_type::DEFAULT)
    }
    #[doc(alias = "isDeclare")]
    pub fn is_declare(&self) -> bool {
        self.contains_modifier(modifier_type::DECLARE)
    }

    #[doc(alias = "getTags")]
    pub fn get_tags(&self) -> u32 {
        self.tags
    }
    #[doc(alias = "setTags")]
    pub fn set_tags(&mut self, tags: u32) {
        self.tags = tags;
    }
    pub fn add_tag(&mut self, tag: u32) {
        self.tags |= tag;
    }
    pub fn remove_tag(&mut self, tag: u32) {
        self.tags &= !tag;
    }
    pub fn contains_tag(&self, tag: u32) -> bool {
        (self.tags & tag) == tag
    }
    #[doc(alias = "setTagValue")]
    pub fn set_tag_value(&mut self, mask: u32, shift: u32, value: u32) {
        self.tags = (self.tags & !mask) | (value << shift);
    }
    #[doc(alias = "getTagValue")]
    pub fn get_tag_value(&self, mask: u32, shift: u32) -> u32 {
        (self.tags & mask) >> shift
    }

    #[doc(alias = "getDecorators")]
    pub fn get_decorators(&self) -> &[Decorator] {
        self.decorators.as_slice()
    }
    pub fn add_decorator(&mut self, decorator: Decorator) {
        self.decorators.push(decorator);
    }
    #[doc(alias = "setDecorators")]
    pub fn set_decorators(&mut self, decorators: Vec<Decorator>) {
        self.decorators = decorators.into();
    }
    pub fn remove_decorator(&mut self, kind: &str) {
        self.decorators.retain(|d| d.get_kind() != kind);
    }
    #[doc(alias = "hasDecorator")]
    pub fn has_decorator(&self, kind: &str) -> bool {
        self.decorators.iter().any(|d| d.get_kind() == kind)
    }
    #[doc(alias = "hasDecoratorIn")]
    pub fn has_decorator_in(&self, kinds: &[&str]) -> bool {
        self.decorators.iter().any(|d| kinds.contains(&d.get_kind()))
    }
    #[doc(alias = "hasBuilderDecorator")]
    pub fn has_builder_decorator(&self) -> bool {
        self.has_decorator(BUILDER_DECORATOR)
    }
    #[doc(alias = "hasBuilderParamDecorator")]
    pub fn has_builder_param_decorator(&self) -> bool {
        self.has_decorator(BUILDER_PARAM_DECORATOR)
    }
    #[doc(alias = "hasEntryDecorator")]
    pub fn has_entry_decorator(&self) -> bool {
        self.has_decorator(ENTRY_DECORATOR)
    }
    #[doc(alias = "hasComponentDecorator")]
    pub fn has_component_decorator(&self) -> bool {
        self.has_decorator_in(&COMPONENT_DECORATORS)
    }
    #[doc(alias = "getStateDecorators")]
    pub fn get_state_decorators(&self) -> Vec<&Decorator> {
        self.decorators.iter().filter(|d| COMPONENT_MEMBER_DECORATORS.contains(&d.get_kind())).collect()
    }
}
