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

/// One object family in a [`MemoryObjects`] report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectMemory {
    /// Stable row name, for example `ir.values` or `sig.method.temp`.
    pub name: &'static str,
    /// Live objects. Slot arrays can be longer when they still hold `None` holes.
    pub count: u64,
    /// Contiguous buffer bytes, including unused `Vec` capacity.
    pub slab_bytes: u64,
    /// Bytes those objects point at.
    pub heap_bytes: u64,
}

/// How many values use each [`crate::base::ir::ValueData`] variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueMix {
    pub name: &'static str,
    pub count: u64,
}

/// Whether a `Vec`'s final length is known when it is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VecLenBound {
    /// The input list length is already in hand (`params.len()`, call arguments).
    Exact,
    /// Nothing pushes after the build returns. Infer does not grow it.
    Phase,
    /// Later passes still push, or the unique count is not known ahead of time.
    Open,
}

/// Unused tail of one `Vec` family: `capacity - len`, not `None` slots inside `len`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VecHole {
    pub name: &'static str,
    /// How many vectors were summed. Scene-level rows are one vector.
    pub vecs: u64,
    pub len: u64,
    pub capacity: u64,
    /// `(capacity - len) * element size`, summed across `vecs`.
    pub spare_bytes: u64,
    pub bound: VecLenBound,
}

/// End-of-call object distribution plus the process resident set.
#[derive(Clone, Debug)]
pub struct MemoryObjects {
    /// Resident set at the moment of the walk.
    pub rss_bytes: u64,
    /// Process high-water resident set. Stays at the peak after later frees.
    pub rss_peak_bytes: u64,
    /// Additive rows. Their slab plus heap is the classified total.
    pub rows: Vec<ObjectMemory>,
    /// Durable archived bindings kept for cross-module lookup, outside the live rows.
    pub archived_rows: Vec<ObjectMemory>,
    /// Value-variant counts. These are a split of `ir.values`, not extra bytes.
    pub value_mix: Vec<ValueMix>,
    pub value_sizeof: usize,
    pub local_sizeof: usize,
    pub invoke_sizeof: usize,
    pub method_signature_sizeof: usize,
    pub invoke_count: u64,
    /// Unused `Vec` tails. These bytes are already inside some row's slab.
    pub vec_holes: Vec<VecHole>,
    /// Measurements that are part of a row and worth reading next to the table.
    pub notes: Vec<String>,
}

impl VecLenBound {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Phase => "phase",
            Self::Open => "open",
        }
    }
}

impl MemoryObjects {
    /// Sum of every row's slab and heap.
    pub fn accounted_bytes(&self) -> u64 {
        self.rows.iter().map(|row| row.slab_bytes.saturating_add(row.heap_bytes)).sum()
    }

    /// Slab plus heap bytes held by durable archived bindings.
    pub fn archived_bytes(&self) -> u64 {
        self.archived_rows.iter().map(|row| row.slab_bytes.saturating_add(row.heap_bytes)).sum()
    }
}
