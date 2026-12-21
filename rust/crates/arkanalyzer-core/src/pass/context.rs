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

use std::any::{Any, TypeId};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::rc::Rc;

/// Typed argument bag keyed by Rust type, matching TS `Context` keyed by constructor.
#[derive(Default)]
pub struct Args {
    map: HashMap<TypeId, Box<dyn Any>>,
}

impl Args {
    pub fn contains<T: 'static>(&self) -> bool {
        self.map.contains_key(&TypeId::of::<T>())
    }

    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.map.get(&TypeId::of::<T>()).and_then(|value| value.downcast_ref::<T>())
    }

    pub fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.map.get_mut(&TypeId::of::<T>()).and_then(|value| value.downcast_mut::<T>())
    }

    pub fn set<T: 'static>(&mut self, value: T) {
        self.map.insert(TypeId::of::<T>(), Box::new(value));
    }

    pub fn remove<T: 'static>(&mut self) -> Option<T> {
        self.map.remove(&TypeId::of::<T>()).and_then(|value| value.downcast::<T>().ok()).map(|boxed| *boxed)
    }
}

/// Shared context node. Cloning shares the same argument bag.
#[derive(Clone, Default)]
pub struct CtxNode {
    args: Rc<RefCell<Args>>,
}

impl CtxNode {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.args.borrow().contains::<T>()
    }

    pub fn get<T: 'static>(&self) -> Option<Ref<'_, T>> {
        let args = self.args.borrow();
        Ref::filter_map(args, |args| args.get::<T>()).ok()
    }

    pub fn get_mut<T: 'static>(&self) -> Option<RefMut<'_, T>> {
        let args = self.args.borrow_mut();
        RefMut::filter_map(args, |args| args.get_mut::<T>()).ok()
    }

    pub fn set<T: 'static>(&self, value: T) {
        self.args.borrow_mut().set(value);
    }

    pub fn remove<T: 'static>(&self) -> Option<T> {
        self.args.borrow_mut().remove::<T>()
    }
}
