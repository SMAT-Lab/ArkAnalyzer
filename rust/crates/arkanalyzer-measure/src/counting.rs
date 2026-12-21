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

//! Counting global allocator for the `perf_scene` measurement example.
//!
//! It wraps the system allocator and tallies requested bytes while counting is enabled.
//! Counting costs two atomics per allocation, so it stays off unless `--alloc-count` is passed.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Allocations observed while counting was enabled.
pub static ALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
/// Bytes requested by the observed allocations.
pub static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
/// Counting costs two atomics per allocation; it stays off unless `--alloc-count` is passed.
pub static ALLOC_COUNTING: AtomicBool = AtomicBool::new(false);

/// System allocator wrapper that tallies requested bytes.
pub struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        tally(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        tally(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        tally(new_size.saturating_sub(layout.size()));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn tally(size: usize) {
    if !ALLOC_COUNTING.load(Ordering::Relaxed) {
        return;
    }
    ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
    ALLOC_BYTES.fetch_add(size as u64, Ordering::Relaxed);
}
