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

use super::visitor::{FallAction, MethodCtx};
use crate::base::ids::{StmtId, ValueId};
use crate::base::ir::{StmtKind, ValueData};
use crate::base::r#type::{LiteralValue, TypeData};
use crate::model::ark_method::ArkMethod;
use crate::scene::Scene;
use indexmap::IndexMap;
use std::collections::HashSet;

/// Statement kinds the dispatcher can match, including the catch-all `Stmt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StmtTy {
    Assign,
    Invoke,
    If,
    Return,
    ReturnVoid,
    Throw,
    AliasTypeDefine,
    Stmt,
}

/// Value kinds the dispatcher can match, including abstract TS bases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueTy {
    AliasTypeExpr,
    UnopExpr,
    PhiExpr,
    CastExpr,
    InstanceOfExpr,
    TypeOfExpr,
    NormalBinopExpr,
    ConditionExpr,
    AbstractBinopExpr,
    YieldExpr,
    AwaitExpr,
    DeleteExpr,
    NewArrayExpr,
    NewExpr,
    PtrInvokeExpr,
    StaticInvokeExpr,
    InstanceInvokeExpr,
    AbstractInvokeExpr,
    AbstractExpr,
    ClosureFieldRef,
    GlobalRef,
    CaughtExceptionRef,
    ThisRef,
    ParameterRef,
    StaticFieldRef,
    InstanceFieldRef,
    AbstractFieldRef,
    AbstractRef,
    UndefinedConstant,
    NullConstant,
    StringConstant,
    BigIntConstant,
    NumberConstant,
    BooleanConstant,
    Constant,
    Local,
}

pub type StmtPass = Box<dyn FnMut(StmtId, &MethodCtx, &ArkMethod, &Scene)>;
pub type ValuePass = Box<dyn FnMut(ValueId, &MethodCtx, &ArkMethod, &Scene)>;

/// Dispatch table. Registration order is the match order, same as TS.
#[derive(Default)]
pub struct Dispatch {
    pub stmts: Vec<StmtTy>,
    pub smap: IndexMap<StmtTy, Vec<StmtPass>>,
    pub values: Vec<ValueTy>,
    pub vmap: IndexMap<ValueTy, Vec<ValuePass>>,
}

impl Dispatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stmt(&mut self, ty: StmtTy, pass: StmtPass) {
        if !self.smap.contains_key(&ty) {
            self.stmts.push(ty);
        }
        self.smap.entry(ty).or_default().push(pass);
    }

    pub fn value(&mut self, ty: ValueTy, pass: ValuePass) {
        if !self.vmap.contains_key(&ty) {
            self.values.push(ty);
        }
        self.vmap.entry(ty).or_default().push(pass);
    }
}

/// Walks method statements and nested values, matching registered kinds.
pub struct Dispatcher {
    dispatch: Dispatch,
    fall_action: FallAction,
    cache: HashSet<ValueId>,
}

impl Dispatcher {
    pub fn new(dispatch: Dispatch) -> Self {
        Self {
            dispatch,
            fall_action: FallAction::Break,
            cache: HashSet::new(),
        }
    }

    pub fn with_fall_action(mut self, fall_action: FallAction) -> Self {
        self.fall_action = fall_action;
        self
    }

    pub fn dispatch_stmt(&mut self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx) {
        let kind = scene.ir_arena.stmt(stmt).kind.clone();
        self.run_stmt_passes(scene, method, stmt, ctx, &kind);
        let mut uses = Vec::new();
        scene.ir_arena.stmt_uses(stmt, &mut uses);
        for value in uses {
            self.dispatch_value(scene, method, value, ctx);
        }
    }

    pub fn dispatch_value(&mut self, scene: &Scene, method: &ArkMethod, value: ValueId, ctx: &MethodCtx) {
        if self.dispatch.values.is_empty() || !self.cache.insert(value) {
            return;
        }
        self.run_value_passes(scene, method, value, ctx);
        let mut uses = Vec::new();
        scene.ir_arena.value_uses(value, &mut uses);
        for nested in uses {
            self.dispatch_value(scene, method, nested, ctx);
        }
    }

    fn run_stmt_passes(&mut self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx, kind: &StmtKind) {
        let types = self.dispatch.stmts.clone();
        for ty in types {
            if !stmt_matches(kind, ty) {
                continue;
            }
            self.run_stmt_pass_list(ty, stmt, ctx, method, scene);
            if self.fall_action == FallAction::Break {
                break;
            }
        }
    }

    fn run_value_passes(&mut self, scene: &Scene, method: &ArkMethod, value: ValueId, ctx: &MethodCtx) {
        let types = self.dispatch.values.clone();
        for ty in types {
            if !value_matches(scene, value, ty) {
                continue;
            }
            self.run_value_pass_list(ty, value, ctx, method, scene);
            if self.fall_action == FallAction::Break {
                break;
            }
        }
    }

    fn run_stmt_pass_list(&mut self, ty: StmtTy, stmt: StmtId, ctx: &MethodCtx, method: &ArkMethod, scene: &Scene) {
        let Some(passes) = self.dispatch.smap.get_mut(&ty) else {
            return;
        };
        for pass in passes {
            pass(stmt, ctx, method, scene);
        }
    }

    fn run_value_pass_list(&mut self, ty: ValueTy, value: ValueId, ctx: &MethodCtx, method: &ArkMethod, scene: &Scene) {
        let Some(passes) = self.dispatch.vmap.get_mut(&ty) else {
            return;
        };
        for pass in passes {
            pass(value, ctx, method, scene);
        }
    }
}

/// Per-method dispatcher constructed by [`super::scene_pass_mgr::ScenePassMgr`].
pub trait MethodDispatcher {
    fn dispatch_stmt(&mut self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx);
}

impl MethodDispatcher for Dispatcher {
    fn dispatch_stmt(&mut self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx) {
        Dispatcher::dispatch_stmt(self, scene, method, stmt, ctx);
    }
}

pub fn stmt_matches(kind: &StmtKind, ty: StmtTy) -> bool {
    match ty {
        StmtTy::Stmt => true,
        StmtTy::Assign => matches!(kind, StmtKind::Assign { .. }),
        StmtTy::Invoke => matches!(kind, StmtKind::Invoke { .. }),
        StmtTy::If => matches!(kind, StmtKind::If { .. }),
        StmtTy::Return => matches!(kind, StmtKind::Return { .. }),
        StmtTy::ReturnVoid => matches!(kind, StmtKind::ReturnVoid),
        StmtTy::Throw => matches!(kind, StmtKind::Throw { .. }),
        StmtTy::AliasTypeDefine => matches!(kind, StmtKind::AliasTypeDefine(_)),
    }
}

pub fn value_matches(scene: &Scene, value: ValueId, ty: ValueTy) -> bool {
    let data = scene.ir_arena.value(value);
    match ty {
        ValueTy::Local => matches!(data, ValueData::Local(_)),
        ValueTy::Constant => matches!(data, ValueData::Constant(_)),
        ValueTy::UndefinedConstant => constant_is(scene, data, ConstantKind::Undefined),
        ValueTy::NullConstant => constant_is(scene, data, ConstantKind::Null),
        ValueTy::StringConstant => constant_is(scene, data, ConstantKind::String),
        ValueTy::BigIntConstant => constant_is(scene, data, ConstantKind::BigInt),
        ValueTy::NumberConstant => constant_is(scene, data, ConstantKind::Number),
        ValueTy::BooleanConstant => constant_is(scene, data, ConstantKind::Boolean),
        other => value_matches_ref_or_expr(data, other),
    }
}

fn value_matches_ref_or_expr(data: &ValueData, ty: ValueTy) -> bool {
    match ty {
        ValueTy::AbstractExpr => is_expr(data),
        ValueTy::AbstractRef => is_ref(data),
        ValueTy::AbstractFieldRef => is_field_ref(data),
        ValueTy::AbstractInvokeExpr => is_invoke(data),
        ValueTy::AbstractBinopExpr => is_binop(data),
        ValueTy::AliasTypeExpr => false,
        _ => value_matches_exact(data, ty),
    }
}

fn value_matches_exact(data: &ValueData, ty: ValueTy) -> bool {
    matches!(
        (ty, data),
        (ValueTy::UnopExpr, ValueData::UnopExpr { .. })
            | (ValueTy::PhiExpr, ValueData::PhiExpr(_))
            | (ValueTy::CastExpr, ValueData::CastExpr { .. })
            | (ValueTy::InstanceOfExpr, ValueData::InstanceOfExpr { .. })
            | (ValueTy::TypeOfExpr, ValueData::TypeOfExpr { .. })
            | (ValueTy::NormalBinopExpr, ValueData::NormalBinopExpr { .. })
            | (ValueTy::ConditionExpr, ValueData::ConditionExpr { .. })
            | (ValueTy::YieldExpr, ValueData::YieldExpr { .. })
            | (ValueTy::AwaitExpr, ValueData::AwaitExpr { .. })
            | (ValueTy::DeleteExpr, ValueData::DeleteExpr { .. })
            | (ValueTy::NewArrayExpr, ValueData::NewArrayExpr { .. })
            | (ValueTy::NewExpr, ValueData::NewExpr { .. })
            | (ValueTy::PtrInvokeExpr, ValueData::PtrInvokeExpr { .. })
            | (ValueTy::StaticInvokeExpr, ValueData::StaticInvokeExpr { .. })
            | (ValueTy::InstanceInvokeExpr, ValueData::InstanceInvokeExpr { .. })
            | (ValueTy::ClosureFieldRef, ValueData::ClosureFieldRef { .. })
            | (ValueTy::GlobalRef, ValueData::GlobalRef { .. })
            | (ValueTy::CaughtExceptionRef, ValueData::CaughtExceptionRef { .. })
            | (ValueTy::ThisRef, ValueData::ThisRef { .. })
            | (ValueTy::ParameterRef, ValueData::ParameterRef { .. })
            | (ValueTy::StaticFieldRef, ValueData::StaticFieldRef { .. })
            | (ValueTy::InstanceFieldRef, ValueData::InstanceFieldRef { .. })
    )
}

fn is_expr(data: &ValueData) -> bool {
    matches!(
        data,
        ValueData::UnopExpr { .. }
            | ValueData::PhiExpr(_)
            | ValueData::CastExpr { .. }
            | ValueData::InstanceOfExpr { .. }
            | ValueData::TypeOfExpr { .. }
            | ValueData::NormalBinopExpr { .. }
            | ValueData::ConditionExpr { .. }
            | ValueData::YieldExpr { .. }
            | ValueData::AwaitExpr { .. }
            | ValueData::DeleteExpr { .. }
            | ValueData::NewArrayExpr { .. }
            | ValueData::NewExpr { .. }
            | ValueData::PtrInvokeExpr { .. }
            | ValueData::StaticInvokeExpr { .. }
            | ValueData::InstanceInvokeExpr { .. }
    )
}

fn is_ref(data: &ValueData) -> bool {
    matches!(
        data,
        ValueData::ArrayRef { .. }
            | ValueData::InstanceFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::ParameterRef { .. }
            | ValueData::ThisRef { .. }
            | ValueData::CaughtExceptionRef { .. }
            | ValueData::ClosureFieldRef { .. }
            | ValueData::GlobalRef { .. }
    )
}

fn is_field_ref(data: &ValueData) -> bool {
    matches!(data, ValueData::InstanceFieldRef { .. } | ValueData::StaticFieldRef { .. })
}

fn is_invoke(data: &ValueData) -> bool {
    matches!(data, ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. })
}

fn is_binop(data: &ValueData) -> bool {
    matches!(data, ValueData::NormalBinopExpr { .. } | ValueData::ConditionExpr { .. })
}

#[derive(Clone, Copy)]
enum ConstantKind {
    Undefined,
    Null,
    String,
    BigInt,
    Number,
    Boolean,
}

fn constant_is(scene: &Scene, data: &ValueData, kind: ConstantKind) -> bool {
    let ValueData::Constant(constant) = data else {
        return false;
    };
    matches!(
        (kind, scene.registry.type_canonicalizer.get_ref(constant.get_type_id())),
        (ConstantKind::Undefined, Some(TypeData::Undefined))
            | (ConstantKind::Null, Some(TypeData::Null))
            | (ConstantKind::String, Some(TypeData::String))
            | (ConstantKind::String, Some(TypeData::Literal { literal: LiteralValue::Str(_) }))
            | (ConstantKind::BigInt, Some(TypeData::BigInt))
            | (ConstantKind::Number, Some(TypeData::Number))
            | (ConstantKind::Number, Some(TypeData::Literal { literal: LiteralValue::Number(_) }))
            | (ConstantKind::Boolean, Some(TypeData::Boolean))
            | (ConstantKind::Boolean, Some(TypeData::Literal { literal: LiteralValue::Bool(_) }))
    )
}
