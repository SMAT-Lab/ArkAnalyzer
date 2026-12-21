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

use super::model::AssignStmtShape;
use super::model::StmtOperand;
use crate::graph::pta::pag::PagEdgeKind;

pub fn stmt_is_create_address_obj(shape: &AssignStmtShape) -> bool {
    let left = &shape.left;
    let right = &shape.right;
    if matches!(right, StmtOperand::NewExpr | StmtOperand::NewArrayExpr) {
        return true;
    }
    let local_left = left.is_local();
    let function_local = right.is_local() && right.is_function_type() && !right.has_declaring_stmt();
    let function_field = right.is_field_ref() && right.is_function_type();
    if local_left && (function_local || function_field) {
        return true;
    }
    right.is_local() && right.is_global_this() && !right.has_declaring_stmt()
}

pub fn stmt_is_copy_kind(shape: &AssignStmtShape) -> bool {
    let left = &shape.left;
    let right = &shape.right;
    let from_local_like = left.is_local() && (right.is_local() || matches!(right, StmtOperand::Parameter | StmtOperand::ThisRef | StmtOperand::ClosureField { .. }) || right.is_static_field());
    let to_static_field = left.is_static_field() && right.is_local();
    from_local_like || to_static_field
}

pub fn stmt_is_write_kind(shape: &AssignStmtShape) -> bool {
    shape.right.is_local() && (shape.left.is_instance_field() || shape.left.is_array_ref())
}

pub fn stmt_is_read_kind(shape: &AssignStmtShape) -> bool {
    shape.left.is_local() && (shape.right.is_instance_field() || shape.right.is_array_ref())
}

#[doc(alias = "getEdgeKindForAssignStmt")]
pub fn get_edge_kind_for_assign_stmt(shape: &AssignStmtShape) -> PagEdgeKind {
    if stmt_is_create_address_obj(shape) {
        return PagEdgeKind::Address;
    }
    if stmt_is_copy_kind(shape) {
        return PagEdgeKind::Copy;
    }
    if stmt_is_read_kind(shape) {
        return PagEdgeKind::Load;
    }
    if stmt_is_write_kind(shape) {
        return PagEdgeKind::Write;
    }
    PagEdgeKind::Unknown
}
