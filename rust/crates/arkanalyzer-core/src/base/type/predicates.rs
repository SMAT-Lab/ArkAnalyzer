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

use super::model::TypeData;
use crate::base::names::source::PROMISE;
use crate::base::names::synthetic::TEMP_TYPE_MASK;
use crate::registry::Registry;

/// TS's `TypeQueryExpr` is unclear only while its operand or generic arguments are unresolved.
/// A query whose op text already carries a concrete signature (`@file: ...`) is clear and belongs
/// in the formal table, which keeps union/intersection member ordering aligned with TS.
pub(crate) fn type_query_is_unclear(op_name: &str, generic_type_ids: &Option<Vec<u32>>) -> bool {
    !op_name.contains(": ") || generic_type_ids.as_ref().map(|ids| ids.iter().any(|&id| is_unclear(id))).unwrap_or(false)
}

impl TypeData {
    #[doc(alias = "isUnclear")]
    pub fn is_unclear(&self, reg: &Registry) -> bool {
        match self {
            TypeData::Unknown | TypeData::UnclearReference { .. } | TypeData::Generic { .. } => true,
            TypeData::Union { type_ids, .. } | TypeData::Intersection { type_ids } | TypeData::Tuple { type_ids, .. } => type_ids.iter().any(|&id| is_unclear(id)),
            TypeData::Array { base_type_id, .. } => is_unclear(*base_type_id),
            TypeData::Keyof { op_type_id } => is_unclear(*op_type_id),
            TypeData::TypeQuery { op_name, generic_type_ids, .. } => type_query_is_unclear(op_name, generic_type_ids),
            TypeData::AliasType { original_type_id, .. } => is_unclear(*original_type_id),
            TypeData::AnnotationNamespace { .. } => false,
            TypeData::Class {
                class_sig_id,
                temp_sig_id,
                real_generic_type_ids,
                ..
            } => {
                if temp_sig_id.is_some() || *class_sig_id == 0 {
                    return true;
                }
                *class_sig_id > 0
                    && reg
                        .class_sig_canonicalizer
                        .get(*class_sig_id as usize)
                        .is_some_and(|sig| sig.get_class_name() == PROMISE && real_generic_type_ids.is_none())
            }
            _ => false,
        }
    }
}

#[doc(alias = "isUnclear")]
pub fn is_unclear(type_id: u32) -> bool {
    type_id == 0 || (type_id & TEMP_TYPE_MASK) != 0
}

pub fn should_be_replaced(curr_type_id: u32, new_type_id: u32) -> bool {
    if !is_unclear(curr_type_id) {
        return false;
    }
    !is_unclear(new_type_id)
}
