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

use super::checks::register_builtin;
use super::models::{ArkClassValidator, ArkFileValidator, ArkMethodValidator};
use super::summary::SceneSummary;
use crate::base::ids::{StmtId, ValueId};
use crate::dfx::logger::Logger;
use crate::model::ark_method::ArkMethod;
use crate::pass::dispatcher::{Dispatch, Dispatcher, MethodDispatcher, StmtPass, StmtTy, ValuePass, ValueTy, stmt_matches, value_matches};
use crate::pass::scene_pass_mgr::{PassProps, ScenePassMgr, SceneProps};
use crate::pass::visitor::{FallAction, MethodCtx};
use crate::scene::Scene;
use std::cell::RefCell;
use std::rc::Rc;

type SharedStmtPass = Rc<RefCell<StmtPass>>;
type SharedValuePass = Rc<RefCell<ValuePass>>;

/// Extra statement/value checks registered on top of the built-in validators.
#[derive(Clone, Default)]
pub struct ValidatorRegistry {
    stmts: Rc<RefCell<Vec<(StmtTy, SharedStmtPass)>>>,
    values: Rc<RefCell<Vec<(ValueTy, SharedValuePass)>>>,
}

impl ValidatorRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stmt(&self, ty: StmtTy, pass: StmtPass) {
        self.stmts.borrow_mut().push((ty, Rc::new(RefCell::new(pass))));
    }

    pub fn value(&self, ty: ValueTy, pass: ValuePass) {
        self.values.borrow_mut().push((ty, Rc::new(RefCell::new(pass))));
    }
}

struct ValidatorDispatcher {
    inner: Dispatcher,
    extra_stmts: Vec<(StmtTy, SharedStmtPass)>,
    extra_values: Vec<(ValueTy, SharedValuePass)>,
    cache: std::collections::HashSet<ValueId>,
}

impl ValidatorDispatcher {
    fn new(registry: &ValidatorRegistry) -> Self {
        let mut dispatch = Dispatch::new();
        register_builtin(&mut dispatch);
        Self {
            inner: Dispatcher::new(dispatch).with_fall_action(FallAction::Continue),
            extra_stmts: registry.stmts.borrow().clone(),
            extra_values: registry.values.borrow().clone(),
            cache: std::collections::HashSet::new(),
        }
    }

    fn run_extra_stmt(&self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx) {
        let kind = scene.ir_arena.stmt(stmt).kind.clone();
        for (ty, pass) in &self.extra_stmts {
            if stmt_matches(&kind, *ty) {
                pass.borrow_mut()(stmt, ctx, method, scene);
            }
        }
    }

    fn run_extra_value(&mut self, scene: &Scene, method: &ArkMethod, value: ValueId, ctx: &MethodCtx) {
        if !self.cache.insert(value) {
            return;
        }
        for (ty, pass) in &self.extra_values {
            if value_matches(scene, value, *ty) {
                pass.borrow_mut()(value, ctx, method, scene);
            }
        }
        let mut uses = Vec::new();
        scene.ir_arena.value_uses(value, &mut uses);
        for nested in uses {
            self.run_extra_value(scene, method, nested, ctx);
        }
    }
}

impl MethodDispatcher for ValidatorDispatcher {
    fn dispatch_stmt(&mut self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx) {
        self.inner.dispatch_stmt(scene, method, stmt, ctx);
        self.run_extra_stmt(scene, method, stmt, ctx);
        let mut uses = Vec::new();
        scene.ir_arena.stmt_uses(stmt, &mut uses);
        for value in uses {
            self.run_extra_value(scene, method, value, ctx);
        }
    }
}

/// Built-in Scene checker using [`ScenePassMgr`].
pub struct SceneValidator {
    extra: ValidatorRegistry,
}

impl Default for SceneValidator {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneValidator {
    pub fn new() -> Self {
        Self { extra: ValidatorRegistry::new() }
    }

    pub fn registry(&self) -> &ValidatorRegistry {
        &self.extra
    }

    pub fn validate(&mut self, scene: &Scene) -> SceneSummary {
        let extra = self.extra.clone();
        let mut mgr = ScenePassMgr::new(SceneProps {
            passes: Some(PassProps {
                file: vec![Box::new(|| Box::new(ArkFileValidator))],
                klass: vec![Box::new(|| Box::new(ArkClassValidator))],
                method: vec![Box::new(|| Box::new(ArkMethodValidator))],
            }),
            selectors: None,
            dispatcher: Some(Box::new(move || Box::new(ValidatorDispatcher::new(&extra)))),
        });
        mgr.scene_context().set(SceneSummary::default());
        mgr.run(scene);
        Logger::new("SceneValidator").info("validate");
        mgr.scene_context().remove::<SceneSummary>().unwrap_or_default()
    }
}
