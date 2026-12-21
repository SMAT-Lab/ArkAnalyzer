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

use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::graph::pta::ir_adapter::IrAdapter;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag_builder::FuncStmt;
use crate::graph::pta::pag_builder::ReturnValue;
use crate::scene::Scene;

fn method_cfg_stmts(scene: &Scene, func_id: u32) -> Vec<u32> {
    let Some(method) = scene.get_method(func_id) else {
        return Vec::new();
    };
    let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
        return Vec::new();
    };
    scene.cfgs.get(cfg_id as usize).map(cfg_stmt_ids).unwrap_or_default()
}

pub(super) fn cfg_stmt_ids(cfg: &crate::graph::cfg::Cfg) -> Vec<u32> {
    cfg.iter_stmts().map(|stmt| stmt.get()).collect()
}

pub fn method_func_stmts(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<FuncStmt> {
    let mut stmts = Vec::new();
    for stmt in method_cfg_stmts(scene, func_id) {
        match scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) {
            Some(StmtKind::Assign { right, .. }) => {
                if let Some(info) = adapter.assign_stmt_info(stmt.into()) {
                    stmts.push(FuncStmt::Assign(info));
                } else if matches!(
                    scene.ir_arena.values.get(right.get() as usize),
                    Some(ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. })
                ) {
                    stmts.push(FuncStmt::Invoke { stmt });
                }
            }
            Some(StmtKind::Invoke { .. }) => stmts.push(FuncStmt::Invoke { stmt }),
            _ => {}
        }
    }
    stmts
}

pub fn method_param_values(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<PagValue> {
    let mut params: Vec<(u32, PagValue)> = Vec::new();
    for stmt in method_cfg_stmts(scene, func_id) {
        let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        if let Some(ValueData::ParameterRef { index, .. }) = scene.ir_arena.values.get(right.get() as usize) {
            if let Some(value) = adapter.pag_value(*right) {
                params.push((*index, value));
            }
        }
    }
    params.sort_by_key(|(index, _)| *index);
    params.into_iter().map(|(_, value)| value).collect()
}

pub fn method_return_values(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<PagValue> {
    method_return_values_with_stmts(scene, adapter, func_id).into_iter().map(|ret| ret.value).collect()
}

pub fn method_return_values_with_stmts(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<ReturnValue> {
    let mut returns = Vec::new();
    for stmt in method_cfg_stmts(scene, func_id) {
        let Some(StmtKind::Return { op }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        let (Some(value), Some(kind)) = (adapter.pag_value(*op), adapter.node_kind(*op)) else {
            continue;
        };
        returns.push(ReturnValue {
            value,
            kind,
            stmt,
            is_constant: matches!(scene.ir_arena.values.get(op.get() as usize), Some(ValueData::Constant(_))),
            is_expression: false,
        });
    }
    returns
}
