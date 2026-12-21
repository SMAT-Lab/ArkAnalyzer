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

use arkanalyzer_core::base::ids::StmtId;
use arkanalyzer_core::base::ir::StmtKind;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_file::ArkFile;
use arkanalyzer_core::model::ark_method::ArkMethod;
use arkanalyzer_core::pass::validators::{SceneValidator, SummaryLevel};
use arkanalyzer_core::pass::{
    ClassCtx, ClassPass, Dispatch, Dispatcher, FallAction, FileCtx, FilePass, MethodCtx, MethodDispatcher, MethodPass, PassProps, ScenePassMgr, SceneProps, SelectorProps, StmtTy, ValueTy,
};
use arkanalyzer_core::scene::Scene;

const ANONYMOUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/anonymous");
const VALIDATOR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/validator");

#[derive(Default)]
struct Counter {
    file: usize,
    klass: usize,
    method: usize,
    stmt: usize,
    expr: usize,
    r#ref: usize,
    constant: usize,
    local: usize,
}

struct FileCounter;
struct ClassCounter;
struct MethodCounter;

impl FilePass for FileCounter {
    fn run(&mut self, _scene: &Scene, _file: &ArkFile, ctx: &FileCtx) -> FallAction {
        ctx.root().get_mut::<Counter>().expect("counter").file += 1;
        FallAction::Continue
    }
}

impl ClassPass for ClassCounter {
    fn run(&mut self, _scene: &Scene, _class: &ArkClass, ctx: &ClassCtx) -> FallAction {
        ctx.root().get_mut::<Counter>().expect("counter").klass += 1;
        FallAction::Continue
    }
}

impl MethodPass for MethodCounter {
    fn run(&mut self, _scene: &Scene, _method: &ArkMethod, ctx: &MethodCtx) -> FallAction {
        ctx.root().get_mut::<Counter>().expect("counter").method += 1;
        FallAction::Continue
    }
}

struct InstCounter {
    inner: Dispatcher,
}

impl InstCounter {
    fn new() -> Self {
        let mut dispatch = Dispatch::new();
        dispatch.stmt(
            StmtTy::Assign,
            Box::new(|_stmt, ctx, _method, _scene| {
                ctx.root().get_mut::<Counter>().expect("counter").stmt += 1;
            }),
        );
        dispatch.stmt(
            StmtTy::Stmt,
            Box::new(|_stmt, ctx, _method, _scene| {
                ctx.root().get_mut::<Counter>().expect("counter").stmt += 1;
            }),
        );
        dispatch.value(
            ValueTy::AbstractExpr,
            Box::new(|_value, ctx, _method, _scene| {
                ctx.root().get_mut::<Counter>().expect("counter").expr += 1;
            }),
        );
        dispatch.value(
            ValueTy::AbstractRef,
            Box::new(|_value, ctx, _method, _scene| {
                ctx.root().get_mut::<Counter>().expect("counter").r#ref += 1;
            }),
        );
        dispatch.value(
            ValueTy::Constant,
            Box::new(|_value, ctx, _method, _scene| {
                ctx.root().get_mut::<Counter>().expect("counter").constant += 1;
            }),
        );
        dispatch.value(
            ValueTy::Local,
            Box::new(|_value, ctx, _method, _scene| {
                ctx.root().get_mut::<Counter>().expect("counter").local += 1;
            }),
        );
        Self { inner: Dispatcher::new(dispatch) }
    }
}

impl MethodDispatcher for InstCounter {
    fn dispatch_stmt(&mut self, scene: &Scene, method: &ArkMethod, stmt: StmtId, ctx: &MethodCtx) {
        self.inner.dispatch_stmt(scene, method, stmt, ctx);
    }
}

fn build_scene(project: &str) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn pass_mgr_counts_anonymous_ir() {
    let scene = build_scene(ANONYMOUS);
    let mut mgr = ScenePassMgr::new(SceneProps {
        passes: Some(PassProps {
            file: vec![Box::new(|| Box::new(FileCounter))],
            klass: vec![Box::new(|| Box::new(ClassCounter))],
            method: vec![Box::new(|| Box::new(MethodCounter))],
        }),
        selectors: Some(SelectorProps {
            file: Some(Box::new(|scene| {
                scene.get_files().into_iter().filter(|file| file.get_name(&scene.registry).contains("anonymous")).collect()
            })),
            klass: None,
            method: None,
        }),
        dispatcher: Some(Box::new(|| Box::new(InstCounter::new()))),
    });
    mgr.scene_context().set(Counter::default());
    mgr.run(&scene);
    let ctx = mgr.scene_context();
    let counter = ctx.get::<Counter>().expect("counter");
    assert_eq!(scene.get_methods().len(), 6);
    assert_eq!(counter.file, 1);
    assert_eq!(counter.klass, 2);
    assert_eq!(counter.method, 4);
    assert_eq!(counter.stmt, 28);
    assert_eq!(counter.expr, 12);
    assert_eq!(counter.r#ref, 8);
    assert_eq!(counter.constant, 7);
    assert_eq!(counter.local, 15);
}

#[test]
fn scene_validator_runs_on_validator_fixture() {
    let scene = build_scene(VALIDATOR);
    let mut validator = SceneValidator::new();
    let summary = validator.validate(&scene);
    summary.dump_to_log(&scene, SummaryLevel::Info);
    assert_eq!(scene.get_methods().len(), 7);
    for method in scene.get_methods() {
        if method.get_name(&scene.registry) == "%dflt" {
            assert_eq!(method.get_impl_origin_full_position(), Some(arkanalyzer_core::base::position::FullPosition::DEFAULT));
            let method_id = method.get_method_sig_id().unwrap();
            let class_id = method.declaring_class_id;
            let file_id = scene.get_class(class_id).map(|class| class.declaring_file_id).unwrap();
            let msgs = summary
                .files
                .get(&file_id)
                .and_then(|file| file.classes.get(&class_id))
                .and_then(|class| class.methods.get(&method_id))
                .map(|method| method.msg_list.as_slice())
                .unwrap_or(&[]);
            assert!(msgs.is_empty(), "%dflt should match TS and report no signature/origin mismatch: {msgs:?}");
        }
    }
}

#[test]
fn scene_validator_fwk_accepts_extra_checks() {
    let scene = build_scene(ANONYMOUS);
    let mut validator = SceneValidator::new();
    validator.registry().value(ValueTy::Constant, Box::new(|_value, _ctx, _method, _scene| {}));
    validator.registry().stmt(StmtTy::Invoke, Box::new(|_stmt, _ctx, _method, _scene| {}));
    validator.registry().stmt(
        StmtTy::Assign,
        Box::new(|stmt, ctx, method, scene| {
            let StmtKind::Assign { left, .. } = scene.ir_arena.stmt(stmt).kind else {
                return;
            };
            if !matches!(scene.ir_arena.value(left), arkanalyzer_core::base::ir::ValueData::Local(_)) {
                let _ = (ctx, method);
            }
        }),
    );
    let summary = validator.validate(&scene);
    assert_eq!(scene.get_methods().len(), 6);
    assert!(!summary.files.is_empty());
}
