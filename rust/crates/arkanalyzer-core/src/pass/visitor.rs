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

use super::context::CtxNode;
use crate::model::ark_class::ArkClass;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::scene::Scene;

/// Continue runs the next pass; Break stops the remaining passes at this level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FallAction {
    #[default]
    Continue,
    Break,
}

pub trait FilePass {
    fn run(&mut self, scene: &Scene, file: &ArkFile, ctx: &FileCtx) -> FallAction;
}

pub trait ClassPass {
    fn run(&mut self, scene: &Scene, class: &ArkClass, ctx: &ClassCtx) -> FallAction;
}

pub trait MethodPass {
    fn run(&mut self, scene: &Scene, method: &ArkMethod, ctx: &MethodCtx) -> FallAction;
}

/// Scene-level context. `root()` returns itself.
#[derive(Clone, Default)]
pub struct SceneCtx {
    node: CtxNode,
}

impl SceneCtx {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn root(&self) -> SceneCtx {
        self.clone()
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.node.contains::<T>()
    }

    pub fn get<T: 'static>(&self) -> Option<std::cell::Ref<'_, T>> {
        self.node.get::<T>()
    }

    pub fn get_mut<T: 'static>(&self) -> Option<std::cell::RefMut<'_, T>> {
        self.node.get_mut::<T>()
    }

    pub fn set<T: 'static>(&self, value: T) {
        self.node.set(value);
    }

    pub fn remove<T: 'static>(&self) -> Option<T> {
        self.node.remove::<T>()
    }
}

/// File-level context bound to a [`SceneCtx`].
#[derive(Clone)]
pub struct FileCtx {
    node: CtxNode,
    upper: SceneCtx,
}

impl FileCtx {
    pub fn new(upper: SceneCtx) -> Self {
        Self { node: CtxNode::new(), upper }
    }

    pub fn upper(&self) -> &SceneCtx {
        &self.upper
    }

    pub fn root(&self) -> SceneCtx {
        self.upper.root()
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.node.contains::<T>()
    }

    pub fn get<T: 'static>(&self) -> Option<std::cell::Ref<'_, T>> {
        self.node.get::<T>()
    }

    pub fn get_mut<T: 'static>(&self) -> Option<std::cell::RefMut<'_, T>> {
        self.node.get_mut::<T>()
    }

    pub fn set<T: 'static>(&self, value: T) {
        self.node.set(value);
    }

    pub fn remove<T: 'static>(&self) -> Option<T> {
        self.node.remove::<T>()
    }
}

/// Class-level context bound to a [`FileCtx`].
#[derive(Clone)]
pub struct ClassCtx {
    node: CtxNode,
    upper: FileCtx,
}

impl ClassCtx {
    pub fn new(upper: FileCtx) -> Self {
        Self { node: CtxNode::new(), upper }
    }

    pub fn upper(&self) -> &FileCtx {
        &self.upper
    }

    pub fn root(&self) -> SceneCtx {
        self.upper.root()
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.node.contains::<T>()
    }

    pub fn get<T: 'static>(&self) -> Option<std::cell::Ref<'_, T>> {
        self.node.get::<T>()
    }

    pub fn get_mut<T: 'static>(&self) -> Option<std::cell::RefMut<'_, T>> {
        self.node.get_mut::<T>()
    }

    pub fn set<T: 'static>(&self, value: T) {
        self.node.set(value);
    }

    pub fn remove<T: 'static>(&self) -> Option<T> {
        self.node.remove::<T>()
    }
}

/// Method-level context bound to a [`ClassCtx`].
#[derive(Clone)]
pub struct MethodCtx {
    node: CtxNode,
    upper: ClassCtx,
}

impl MethodCtx {
    pub fn new(upper: ClassCtx) -> Self {
        Self { node: CtxNode::new(), upper }
    }

    pub fn upper(&self) -> &ClassCtx {
        &self.upper
    }

    pub fn root(&self) -> SceneCtx {
        self.upper.root()
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.node.contains::<T>()
    }

    pub fn get<T: 'static>(&self) -> Option<std::cell::Ref<'_, T>> {
        self.node.get::<T>()
    }

    pub fn get_mut<T: 'static>(&self) -> Option<std::cell::RefMut<'_, T>> {
        self.node.get_mut::<T>()
    }

    pub fn set<T: 'static>(&self, value: T) {
        self.node.set(value);
    }

    pub fn remove<T: 'static>(&self) -> Option<T> {
        self.node.remove::<T>()
    }
}
