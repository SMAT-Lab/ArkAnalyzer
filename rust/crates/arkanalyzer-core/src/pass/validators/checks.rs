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

use super::summary::{MethodReporter, SummaryReporter};
use crate::base::ids::{StmtId, ValueId};
use crate::base::ir::{StmtKind, ValueData, local_str};
use crate::base::names::synthetic::NAME_PREFIX;
use crate::model::ark_method::ArkMethod;
use crate::pass::dispatcher::{StmtTy, ValueTy};
use crate::pass::visitor::MethodCtx;
use crate::scene::Scene;

pub fn register_builtin(dispatch: &mut crate::pass::dispatcher::Dispatch) {
    dispatch.stmt(StmtTy::Assign, Box::new(validate_assign));
    dispatch.value(ValueTy::AbstractInvokeExpr, Box::new(validate_invoke_args));
    dispatch.value(ValueTy::Local, Box::new(validate_local));
}

fn validate_assign(stmt: StmtId, ctx: &MethodCtx, method: &ArkMethod, scene: &Scene) {
    let StmtKind::Assign { left, .. } = scene.ir_arena.stmt(stmt).kind else {
        return;
    };
    let mut reporter = MethodReporter::for_stmt(ctx, scene, method, stmt);
    if !is_local_or_field_ref(scene, left) {
        reporter.error("must assign to local or field_ref");
    }
}

fn validate_invoke_args(value: ValueId, ctx: &MethodCtx, method: &ArkMethod, scene: &Scene) {
    let Some(args) = invoke_args(scene, value) else {
        return;
    };
    let mut reporter = MethodReporter::for_value(ctx, scene, method, value);
    for (index, arg) in args.iter().enumerate() {
        if !is_local_or_constant(scene, *arg) {
            reporter.error(&format!("arg {index} is not local or constant"));
        }
    }
}

fn validate_local(value: ValueId, ctx: &MethodCtx, method: &ArkMethod, scene: &Scene) {
    let ValueData::Local(local) = scene.ir_arena.value(value) else {
        return;
    };
    let name = local_str(&scene.ir_arena.strings, local);
    if name.starts_with(NAME_PREFIX) && local.get_declaring_stmt().is_none() {
        let mut reporter = MethodReporter::for_value(ctx, scene, method, value);
        reporter.info("should have declaring stmt");
    }
}

fn is_local_or_field_ref(scene: &Scene, value: ValueId) -> bool {
    matches!(scene.ir_arena.value(value), ValueData::Local(_) | ValueData::InstanceFieldRef { .. } | ValueData::StaticFieldRef { .. })
}

fn is_local_or_constant(scene: &Scene, value: ValueId) -> bool {
    matches!(scene.ir_arena.value(value), ValueData::Local(_) | ValueData::Constant(_))
}

fn invoke_args(scene: &Scene, value: ValueId) -> Option<Vec<ValueId>> {
    match scene.ir_arena.value(value) {
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => Some(scene.ir_arena.invoke_args_of(invoke).to_vec()),
        _ => None,
    }
}
