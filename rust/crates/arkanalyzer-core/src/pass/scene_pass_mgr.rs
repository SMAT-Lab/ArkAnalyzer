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

use super::dispatcher::{Dispatch, Dispatcher, MethodDispatcher};
use super::visitor::{ClassCtx, ClassPass, FallAction, FileCtx, FilePass, MethodCtx, MethodPass, SceneCtx};
use crate::dfx::logger::Logger;
use crate::model::ark_class::ArkClass;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::scene::Scene;

pub type FilePassCtor = Box<dyn Fn() -> Box<dyn FilePass>>;
pub type ClassPassCtor = Box<dyn Fn() -> Box<dyn ClassPass>>;
pub type MethodPassCtor = Box<dyn Fn() -> Box<dyn MethodPass>>;
pub type FileSelector = Box<dyn Fn(&Scene) -> Vec<ArkFile>>;
pub type ClassSelector = Box<dyn Fn(&Scene, &ArkFile) -> Vec<ArkClass>>;
pub type MethodSelector = Box<dyn Fn(&Scene, &ArkClass) -> Vec<ArkMethod>>;
pub type DispatcherCtor = Box<dyn Fn() -> Box<dyn MethodDispatcher>>;

#[derive(Default)]
pub struct PassProps {
    pub file: Vec<FilePassCtor>,
    pub klass: Vec<ClassPassCtor>,
    pub method: Vec<MethodPassCtor>,
}

#[derive(Default)]
pub struct SelectorProps {
    pub file: Option<FileSelector>,
    pub klass: Option<ClassSelector>,
    pub method: Option<MethodSelector>,
}

#[derive(Default)]
pub struct SceneProps {
    pub passes: Option<PassProps>,
    pub selectors: Option<SelectorProps>,
    pub dispatcher: Option<DispatcherCtor>,
}

/// Walks Scene → File → Class → Method, then dispatches method CFG statements.
pub struct ScenePassMgr {
    passes: PassProps,
    selectors: SelectorProps,
    dispatcher: DispatcherCtor,
    sctx: SceneCtx,
}

impl ScenePassMgr {
    pub fn new(props: SceneProps) -> Self {
        Self {
            passes: props.passes.unwrap_or_default(),
            selectors: props.selectors.unwrap_or_default(),
            dispatcher: props.dispatcher.unwrap_or_else(|| Box::new(|| Box::new(Dispatcher::new(Dispatch::new())))),
            sctx: SceneCtx::new(),
        }
    }

    pub fn scene_context(&self) -> SceneCtx {
        self.sctx.clone()
    }

    pub fn run(&mut self, scene: &Scene) {
        Logger::new("SceneMgr").info("run scene");
        let files = match &self.selectors.file {
            Some(select) => select(scene),
            None => scene.get_files(),
        };
        for file in files {
            self.iter_file(scene, &file);
        }
    }

    fn iter_file(&mut self, scene: &Scene, file: &ArkFile) {
        let fctx = FileCtx::new(self.sctx.clone());
        for ctor in &self.passes.file {
            let mut pass = ctor();
            if pass.run(scene, file, &fctx) == FallAction::Break {
                break;
            }
        }
        let classes = match &self.selectors.klass {
            Some(select) => select(scene, file),
            None => file.get_classes(&scene.registry),
        };
        for class in classes {
            self.iter_class(scene, &class, &fctx);
        }
    }

    fn iter_class(&mut self, scene: &Scene, class: &ArkClass, fctx: &FileCtx) {
        let cctx = ClassCtx::new(fctx.clone());
        for ctor in &self.passes.klass {
            let mut pass = ctor();
            if pass.run(scene, class, &cctx) == FallAction::Break {
                break;
            }
        }
        let methods = match &self.selectors.method {
            Some(select) => select(scene, class),
            None => class.get_methods(&scene.registry, false),
        };
        for method in methods {
            self.iter_method(scene, &method, &cctx);
        }
    }

    fn iter_method(&mut self, scene: &Scene, method: &ArkMethod, cctx: &ClassCtx) {
        let mctx = MethodCtx::new(cctx.clone());
        for ctor in &self.passes.method {
            let mut pass = ctor();
            if pass.run(scene, method, &mctx) == FallAction::Break {
                break;
            }
        }
        let Some(cfg) = method.get_cfg(scene) else {
            return;
        };
        let mut dispatcher = (self.dispatcher)();
        for stmt in cfg.get_stmts() {
            dispatcher.dispatch_stmt(scene, method, stmt, &mctx);
        }
    }
}
