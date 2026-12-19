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

use super::model::FieldNodeData;
use super::model::FuncNodeData;
use super::model::LocalNodeData;
use super::model::PagNodeData;
use super::model::PagNodeKind;
use super::model::PagValue;
use super::model::ThisRefNodeData;

/// Dispatches the node kind for a value, mirroring `handleLocalNode`, `createFieldNode`
/// and `handleNewExprNode`.
pub fn classify_node_kind(value: &PagValue, is_function_type: bool, is_global_this: bool, is_collection_class: bool) -> PagNodeKind {
    match value {
        PagValue::Local { .. } => {
            if is_function_type {
                PagNodeKind::Function
            } else if is_global_this {
                PagNodeKind::GlobalThis
            } else {
                PagNodeKind::LocalVar
            }
        }
        PagValue::InstanceField { .. } | PagValue::StaticField { .. } => {
            if is_function_type {
                PagNodeKind::Function
            } else {
                PagNodeKind::RefVar
            }
        }
        PagValue::ArrayRef { .. } => PagNodeKind::LocalVar,
        PagValue::NewExpr { .. } | PagValue::SyntheticNewExpr { .. } => {
            let _ = is_collection_class;
            PagNodeKind::HeapObj
        }
        PagValue::NewArrayExpr { .. } => PagNodeKind::HeapObj,
        PagValue::Parameter { .. } => PagNodeKind::Param,
        PagValue::ThisRef { .. } => PagNodeKind::ThisRef,
        PagValue::Constant { .. } => PagNodeKind::LocalVar,
        PagValue::Function { .. } => PagNodeKind::Function,
        PagValue::GlobalThis { .. } => PagNodeKind::GlobalThis,
        PagValue::ClosureField { .. } => PagNodeKind::RefVar,
        PagValue::ExportInfo { .. } => PagNodeKind::ExportInfo,
    }
}

pub fn initial_data_for(kind: PagNodeKind) -> PagNodeData {
    match kind {
        PagNodeKind::LocalVar => PagNodeData::Local(LocalNodeData::default()),
        PagNodeKind::HeapObj => PagNodeData::NewExpr(FieldNodeData::default()),
        PagNodeKind::ThisRef => PagNodeData::ThisRef(ThisRefNodeData::default()),
        PagNodeKind::Function => PagNodeData::Func(FuncNodeData::default()),
        PagNodeKind::GlobalThis => PagNodeData::GlobalThis(FieldNodeData::default()),
        _ => PagNodeData::Plain,
    }
}
