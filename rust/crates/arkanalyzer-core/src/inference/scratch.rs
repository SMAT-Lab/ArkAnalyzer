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

use crate::base::ir::InvokeExprData;
use std::collections::HashMap;
use std::collections::HashSet;

/// Keeps the allocation of a buffer that inference rebuilds on every pass.
/// `clear` drops the elements and leaves the capacity, so the next pass does not
/// mmap another copy. A fresh `Vec`/`HashMap` each pass was stacking onto RSS.
pub(in crate::inference) trait RetainAlloc {
    fn retain_alloc(&mut self);
}

impl<T> RetainAlloc for Vec<T> {
    fn retain_alloc(&mut self) {
        self.clear();
    }
}

impl<K, V> RetainAlloc for HashMap<K, V> {
    fn retain_alloc(&mut self) {
        self.clear();
    }
}

#[derive(Default)]
pub(in crate::inference) struct InferScratch {
    pub(in crate::inference) field_refs: Vec<(usize, u32, bool)>,
    pub(in crate::inference) instance_invokes: Vec<(usize, u32)>,
    pub(in crate::inference) array_invokes: Vec<(u32, usize)>,
    pub(in crate::inference) static_candidates: Vec<usize>,
    pub(in crate::inference) static_combined: HashMap<String, (i32, u32)>,
    pub(in crate::inference) static_direct: HashMap<String, u32>,
    pub(in crate::inference) static_nested: HashMap<String, u32>,
    pub(in crate::inference) unclear_locals: Vec<(u32, u32)>,
    pub(in crate::inference) invoke_assigns: Vec<(u32, u32, InvokeExprData)>,
    pub(in crate::inference) assign_right: HashMap<u32, u32>,
    pub(in crate::inference) field_inferred: HashMap<(i32, String), u32>,
}

thread_local! {
    pub(in crate::inference) static INFER_SCRATCH: std::cell::RefCell<InferScratch> = std::cell::RefCell::new(InferScratch::default());
}

pub(in crate::inference) struct Recycled<T: Default + RetainAlloc> {
    pub(in crate::inference) value: T,
    pub(in crate::inference) put: fn(T),
}

impl<T: Default + RetainAlloc> Drop for Recycled<T> {
    fn drop(&mut self) {
        self.value.retain_alloc();
        let value = std::mem::take(&mut self.value);
        (self.put)(value);
    }
}

impl<T: Default + RetainAlloc> std::ops::Deref for Recycled<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Default + RetainAlloc> std::ops::DerefMut for Recycled<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

fn recycle<T: Default + RetainAlloc>(take: impl FnOnce(&mut InferScratch) -> T, put: fn(T)) -> Recycled<T> {
    Recycled {
        value: INFER_SCRATCH.with(|slot| take(&mut slot.borrow_mut())),
        put,
    }
}

macro_rules! scratch_slot {
    ($fn_name:ident, $field:ident, $ty:ty) => {
        pub(in crate::inference) fn $fn_name() -> Recycled<$ty> {
            recycle(
                |scratch| std::mem::take(&mut scratch.$field),
                |value| {
                    INFER_SCRATCH.with(|slot| slot.borrow_mut().$field = value);
                },
            )
        }
    };
}

scratch_slot!(scratch_field_refs, field_refs, Vec<(usize, u32, bool)>);

scratch_slot!(scratch_instance_invokes, instance_invokes, Vec<(usize, u32)>);

scratch_slot!(scratch_array_invokes, array_invokes, Vec<(u32, usize)>);

scratch_slot!(scratch_static_candidates, static_candidates, Vec<usize>);

scratch_slot!(scratch_static_direct, static_direct, HashMap<String, u32>);

scratch_slot!(scratch_static_nested, static_nested, HashMap<String, u32>);

scratch_slot!(scratch_unclear_locals, unclear_locals, Vec<(u32, u32)>);

scratch_slot!(scratch_invoke_assigns, invoke_assigns, Vec<(u32, u32, InvokeExprData)>);

scratch_slot!(scratch_assign_right, assign_right, HashMap<u32, u32>);

scratch_slot!(scratch_field_inferred, field_inferred, HashMap<(i32, String), u32>);

// TS's method inference runs `inferParameterType` once per method and `ArkNewArrayExprInference`
// once per new-array value. Rust's repeated passes must not re-resolve the same holder, or a
// member TS left unresolved (visited-skipped) would be rewritten by a later pass.
thread_local! {
    pub(in crate::inference) static INFERRED_PARAM_SIGS: std::cell::RefCell<HashSet<u32>> = std::cell::RefCell::new(HashSet::new());
    pub(in crate::inference) static RESOLVED_NEWARRAY_BASES: std::cell::RefCell<HashSet<u32>> = std::cell::RefCell::new(HashSet::new());
}

thread_local! {
    pub(in crate::inference) static VALUE_CLONE_NANOS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(in crate::inference) static STMT_NANOS: [std::cell::Cell<u64>; 6] = const { [const { std::cell::Cell::new(0) }; 6] };
    pub(in crate::inference) static ASSIGN_NANOS: [std::cell::Cell<u64>; 4] = const { [const { std::cell::Cell::new(0) }; 4] };
    pub(in crate::inference) static VALUE_KIND_NANOS: [std::cell::Cell<u64>; 16] = const { [const { std::cell::Cell::new(0) }; 16] };
    pub(in crate::inference) static VALUE_STACK: std::cell::RefCell<Vec<(usize, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
    pub(in crate::inference) static INVOKE_NANOS: [std::cell::Cell<u64>; 9] = const { [const { std::cell::Cell::new(0) }; 9] };
    pub(in crate::inference) static IBRANCH_NANOS: [std::cell::Cell<u64>; 16] = const { [const { std::cell::Cell::new(0) }; 16] };
}
