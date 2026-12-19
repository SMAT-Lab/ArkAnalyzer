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

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static COUNTERS: RefCell<CounterLog> = RefCell::new(CounterLog::new());
}

/// Running totals. `add` folds into the existing row so a hot builder does not
/// keep one sample per call (that log was a second ~200 MB buffer at `take`).
#[derive(Default)]
struct CounterLog {
    values: Vec<(&'static str, u64)>,
    index: HashMap<&'static str, usize>,
}

impl CounterLog {
    fn new() -> Self {
        Self::default()
    }

    fn add(&mut self, name: &'static str, nanos: u64) {
        if let Some(&slot) = self.index.get(name) {
            self.values[slot].1 += nanos;
            return;
        }
        self.index.insert(name, self.values.len());
        self.values.push((name, nanos));
    }

    fn clear(&mut self) {
        self.values.clear();
        self.index.clear();
    }

    fn take(&mut self) -> Vec<(&'static str, u64)> {
        self.index.clear();
        std::mem::take(&mut self.values)
    }
}

#[doc(alias = "setEnabled")]
pub fn set_enabled(enabled: bool) {
    ENABLED.with(|flag| flag.set(enabled));
    if !enabled {
        COUNTERS.with(|counters| counters.borrow_mut().clear());
    }
}

#[doc(alias = "isEnabled")]
pub fn is_enabled() -> bool {
    ENABLED.with(Cell::get)
}

pub fn add(name: &'static str, nanos: u64) {
    if !ENABLED.with(Cell::get) {
        return;
    }
    COUNTERS.with(|counters| counters.borrow_mut().add(name, nanos));
}

pub fn take() -> Vec<(&'static str, u64)> {
    COUNTERS.with(|counters| counters.borrow_mut().take())
}
