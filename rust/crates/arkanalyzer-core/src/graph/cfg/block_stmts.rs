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

use crate::base::ir::StmtId;
use std::ops::{Deref, DerefMut};
use std::ptr::NonNull;

/// Statement list of a [`BasicBlock`](crate::graph::cfg::BasicBlock).
///
/// While a CFG is under construction the block owns a `Vec<StmtId>`. After the scene seal
/// point every owned list is copied into one contiguous scene-owned pool and the block keeps
/// only a pointer/length slice into it (`cap == 0`). The pooled buffer is boxed and never
/// reallocated, so the slices live as long as the scene. Blocks are only ever borrowed from a
/// `Cfg` that lives in the same scene; cloning a sealed block copies its statements back into
/// an owned vector, and mutating one does the same before applying the edit.
pub struct BlockStmts {
    ptr: NonNull<StmtId>,
    len: u32,
    cap: u32,
}

// The pointer is either a normal Vec allocation owned by this value or a slice of the
// scene-owned statement pool; both are safe to move between threads with their owner.
unsafe impl Send for BlockStmts {}
unsafe impl Sync for BlockStmts {}

impl BlockStmts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn as_slice(&self) -> &[StmtId] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len as usize) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [StmtId] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len as usize) }
    }

    pub fn from_vec(stmts: Vec<StmtId>) -> Self {
        let len = u32::try_from(stmts.len()).expect("block statement count exceeds u32");
        if stmts.capacity() == 0 {
            return Self::default();
        }
        let cap = u32::try_from(stmts.capacity()).expect("block statement capacity exceeds u32");
        let mut stmts = stmts;
        let ptr = unsafe { NonNull::new_unchecked(stmts.as_mut_ptr()) };
        std::mem::forget(stmts);
        Self { ptr, len, cap }
    }

    fn take_vec(&mut self) -> Vec<StmtId> {
        let vec = if self.cap == 0 {
            self.as_slice().to_vec()
        } else {
            unsafe { Vec::from_raw_parts(self.ptr.as_ptr(), self.len as usize, self.cap as usize) }
        };
        self.ptr = NonNull::dangling();
        self.len = 0;
        self.cap = 0;
        vec
    }

    pub fn push(&mut self, stmt: StmtId) {
        let mut vec = self.take_vec();
        vec.push(stmt);
        *self = Self::from_vec(vec);
    }

    pub fn pop(&mut self) -> Option<StmtId> {
        let mut vec = self.take_vec();
        let popped = vec.pop();
        *self = Self::from_vec(vec);
        popped
    }

    pub fn insert(&mut self, index: usize, stmt: StmtId) {
        let mut vec = self.take_vec();
        vec.insert(index, stmt);
        *self = Self::from_vec(vec);
    }

    pub fn remove(&mut self, index: usize) -> StmtId {
        let mut vec = self.take_vec();
        let removed = vec.remove(index);
        *self = Self::from_vec(vec);
        removed
    }

    pub fn clear(&mut self) {
        let mut vec = self.take_vec();
        vec.clear();
        *self = Self::from_vec(vec);
    }

    pub fn extend_from_slice(&mut self, stmts: &[StmtId]) {
        let mut vec = self.take_vec();
        vec.extend_from_slice(stmts);
        *self = Self::from_vec(vec);
    }

    pub fn extend(&mut self, stmts: impl IntoIterator<Item = StmtId>) {
        let mut vec = self.take_vec();
        vec.extend(stmts);
        *self = Self::from_vec(vec);
    }

    pub fn retain(&mut self, keep: impl FnMut(&StmtId) -> bool) {
        let mut vec = self.take_vec();
        vec.retain(keep);
        *self = Self::from_vec(vec);
    }

    pub fn truncate(&mut self, len: usize) {
        let mut vec = self.take_vec();
        vec.truncate(len);
        *self = Self::from_vec(vec);
    }

    pub fn shrink_to_fit(&mut self) {
        if self.cap == 0 {
            return;
        }
        let mut vec = self.take_vec();
        vec.shrink_to_fit();
        *self = Self::from_vec(vec);
    }

    /// True while the block owns its statement buffer (before sealing or after a post-seal edit).
    pub(crate) fn is_owned(&self) -> bool {
        self.cap != 0
    }

    /// Allocated capacity of the owned buffer, or `None` when the list is a pooled slice.
    pub fn owned_capacity(&self) -> Option<usize> {
        (self.cap != 0).then_some(self.cap as usize)
    }

    /// Points a sealed block at its slice of the scene-owned pool.
    pub(crate) fn seal_to(&mut self, ptr: *const StmtId) {
        debug_assert!(self.cap != 0 || self.len == 0);
        if self.cap != 0 {
            unsafe { drop(Vec::from_raw_parts(self.ptr.as_ptr(), self.len as usize, self.cap as usize)) };
        }
        self.ptr = unsafe { NonNull::new_unchecked(ptr as *mut StmtId) };
        self.cap = 0;
    }

    /// Re-points a block at a rebuilt scene pool slice after release compaction.
    pub(crate) fn reseal_to(&mut self, ptr: *const StmtId) {
        if self.cap != 0 {
            unsafe { drop(Vec::from_raw_parts(self.ptr.as_ptr(), self.len as usize, self.cap as usize)) };
        }
        self.ptr = unsafe { NonNull::new_unchecked(ptr as *mut StmtId) };
        self.cap = 0;
    }
}

impl Default for BlockStmts {
    fn default() -> Self {
        Self {
            ptr: NonNull::dangling(),
            len: 0,
            cap: 0,
        }
    }
}

impl Drop for BlockStmts {
    fn drop(&mut self) {
        if self.cap != 0 {
            unsafe {
                drop(Vec::from_raw_parts(self.ptr.as_ptr(), self.len as usize, self.cap as usize));
            }
        }
    }
}

impl Deref for BlockStmts {
    type Target = [StmtId];

    fn deref(&self) -> &[StmtId] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len as usize) }
    }
}

impl DerefMut for BlockStmts {
    fn deref_mut(&mut self) -> &mut [StmtId] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len as usize) }
    }
}

impl Clone for BlockStmts {
    fn clone(&self) -> Self {
        Self::from_vec(self.as_slice().to_vec())
    }
}

impl std::fmt::Debug for BlockStmts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_slice().fmt(f)
    }
}

impl PartialEq for BlockStmts {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for BlockStmts {}

impl PartialEq<Vec<StmtId>> for BlockStmts {
    fn eq(&self, other: &Vec<StmtId>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialEq<[StmtId]> for BlockStmts {
    fn eq(&self, other: &[StmtId]) -> bool {
        self.as_slice() == other
    }
}

impl PartialEq<&[StmtId]> for BlockStmts {
    fn eq(&self, other: &&[StmtId]) -> bool {
        self.as_slice() == *other
    }
}

impl From<Vec<StmtId>> for BlockStmts {
    fn from(stmts: Vec<StmtId>) -> Self {
        Self::from_vec(stmts)
    }
}

impl From<&[StmtId]> for BlockStmts {
    fn from(stmts: &[StmtId]) -> Self {
        Self::from_vec(stmts.to_vec())
    }
}

impl<'a> IntoIterator for &'a BlockStmts {
    type Item = &'a StmtId;
    type IntoIter = std::slice::Iter<'a, StmtId>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a> IntoIterator for &'a mut BlockStmts {
    type Item = &'a mut StmtId;
    type IntoIter = std::slice::IterMut<'a, StmtId>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}
