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

use std::sync::{Arc, Mutex};

use arkanalyzer::Scene;

pub type SharedScene = Arc<Mutex<Scene>>;

pub fn with_scene<T>(scene: &SharedScene, f: impl FnOnce(&mut Scene) -> napi::Result<T>) -> napi::Result<T> {
    let mut guard = scene.lock().map_err(|_| crate::error::lock_poisoned())?;
    f(&mut guard)
}

pub fn with_scene_ref<T>(scene: &SharedScene, f: impl FnOnce(&Scene) -> napi::Result<T>) -> napi::Result<T> {
    let guard = scene.lock().map_err(|_| crate::error::lock_poisoned())?;
    f(&guard)
}

pub fn stmt_text(scene: &mut Scene, stmt_id: u32) -> String {
    let string_type = scene.registry.string_type_id();
    scene.ir_arena.stmt_to_string(&scene.registry, stmt_id.into(), string_type)
}

pub fn value_text(scene: &mut Scene, value_id: u32) -> String {
    let string_type = scene.registry.string_type_id();
    scene.ir_arena.value_to_string(&scene.registry, value_id.into(), string_type)
}

pub fn stmt_kind_name(stmt_id: u32, scene: &Scene) -> String {
    use arkanalyzer::base::ir::StmtKind;
    match &scene.ir_arena.stmt(stmt_id.into()).kind {
        StmtKind::Assign { .. } => "AssignStmt",
        StmtKind::Invoke { .. } => "InvokeStmt",
        StmtKind::If { .. } => "IfStmt",
        StmtKind::Return { .. } => "ReturnStmt",
        StmtKind::ReturnVoid => "ReturnVoidStmt",
        StmtKind::Throw { .. } => "ThrowStmt",
        StmtKind::Dummy { .. } => "DummyStmt",
        StmtKind::AliasTypeDefine(_) => "AliasTypeDefineStmt",
    }
    .to_string()
}

pub fn value_kind_name(value_id: u32, scene: &Scene) -> String {
    use arkanalyzer::base::ir::ValueData;
    match scene.ir_arena.value(value_id.into()) {
        ValueData::Local(_) => "Local",
        ValueData::Constant(_) => "Constant",
        ValueData::ParameterRef { .. } => "ParameterRef",
        ValueData::ThisRef { .. } => "ThisRef",
        ValueData::CaughtExceptionRef { .. } => "CaughtExceptionRef",
        ValueData::ArrayRef { .. } => "ArrayRef",
        ValueData::InstanceFieldRef { .. } => "InstanceFieldRef",
        ValueData::StaticFieldRef { .. } => "StaticFieldRef",
        ValueData::ClosureFieldRef { .. } => "ClosureFieldRef",
        ValueData::GlobalRef { .. } => "GlobalRef",
        ValueData::InstanceInvokeExpr { .. } => "InstanceCallExpr",
        ValueData::StaticInvokeExpr { .. } => "StaticCallExpr",
        ValueData::PtrInvokeExpr { .. } => "PtrCallExpr",
        ValueData::ConditionExpr { .. } => "ConditionExpr",
        ValueData::NormalBinopExpr { .. } => "BinopExpr",
        ValueData::NewExpr { .. } => "NewExpr",
        ValueData::NewArrayExpr { .. } => "NewArrayExpr",
        ValueData::DeleteExpr { .. } => "DeleteExpr",
        ValueData::AwaitExpr { .. } => "AwaitExpr",
        ValueData::YieldExpr { .. } => "YieldExpr",
        ValueData::TypeOfExpr { .. } => "TypeOfExpr",
        ValueData::InstanceOfExpr { .. } => "InstanceOfExpr",
        ValueData::CastExpr { .. } => "CastExpr",
        ValueData::PhiExpr(_) => "PhiExpr",
        ValueData::UnopExpr { .. } => "UnopExpr",
    }
    .to_string()
}
