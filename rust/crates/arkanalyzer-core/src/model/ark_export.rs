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
    Local(SharedStr),
}

#[derive(Clone, Debug, Default)]
pub struct ExportInfo {
    pub base: BaseModel,
    pub name_before_as: Option<SharedStr>,
    pub export_clause_name: SharedStr,
    pub ark_export: Option<ExportRef>,
    pub export_from: Option<SharedStr>,
    pub origin_full_position: FullPosition,
    pub source_code: Option<SharedStr>,
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<u32>,
}

impl ExportInfo {
    #[doc(alias = "getFrom")]
    pub fn get_from(&self) -> Option<&str> {
        self.export_from.as_deref()
    }
    #[doc(alias = "getOriginName")]
    pub fn get_origin_name(&self) -> String {
        self.name_before_as.as_deref().unwrap_or(self.export_clause_name.as_str()).to_string()
    }
    #[doc(alias = "getExportClauseName")]
    pub fn get_export_clause_name(&self) -> &str {
        self.export_clause_name.as_str()
    }
    #[doc(alias = "setExportClauseType")]
    pub fn set_export_clause_type(&mut self, t: u32) {
        self.base.set_tag_value(EXPORT_TYPE_MASK, EXPORT_TYPE_SHIFT, t);
    }
    #[doc(alias = "getExportClauseType")]
    pub fn get_export_clause_type(&self) -> u32 {
        self.base.get_tag_value(EXPORT_TYPE_MASK, EXPORT_TYPE_SHIFT)
    }
    #[doc(alias = "getNameBeforeAs")]
    pub fn get_name_before_as(&self) -> Option<&str> {
        self.name_before_as.as_deref()
    }
    #[doc(alias = "isDefault")]
    pub fn is_default(&self) -> bool {
        if self.export_from.is_some() {
            return self.name_before_as.as_deref() == Some(crate::base::names::source::DEFAULT);
        }
        self.base.contains_modifier(modifier_type::DEFAULT)
    }
    #[doc(alias = "getOriginFullPosition")]
    pub fn get_origin_full_position(&self) -> FullPosition {
        self.origin_full_position
    }
}
