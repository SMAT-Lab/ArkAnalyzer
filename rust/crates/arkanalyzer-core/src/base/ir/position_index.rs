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

use crate::base::ids::ValueId;
use crate::base::position::FullPosition;

/// Compact map from invoke-expression value id to its source span. The bitset marks the
/// value ids that carry a span; `positions[rank]` holds the span of the `rank`-th set bit.
#[derive(Clone, Debug, Default)]
pub struct InvokePositionIndex {
    pub bits: Vec<u64>,
    /// Popcount prefix per eight words (512 value ids); the last entry is the total.
    pub block_prefix: Vec<u32>,
    pub positions: Vec<FullPosition>,
}

impl InvokePositionIndex {
    fn rank(&self, value: ValueId) -> Option<usize> {
        let id = value.get() as usize;
        let word = id >> 6;
        let bits = *self.bits.get(word)?;
        let bit = id & 63;
        if bits & (1u64 << bit) == 0 {
            return None;
        }
        let block = word >> 3;
        let mut rank = self.block_prefix[block] as usize;
        for value in &self.bits[(block << 3)..word] {
            rank += value.count_ones() as usize;
        }
        if bit > 0 {
            rank += (bits & ((1u64 << bit) - 1)).count_ones() as usize;
        }
        Some(rank)
    }

    pub fn get(&self, value: ValueId) -> Option<FullPosition> {
        self.rank(value).map(|rank| self.positions[rank])
    }

    fn grow_words(&mut self, words: usize) {
        let blocks = words.div_ceil(8);
        let new_words = blocks * 8;
        if new_words > self.bits.len() {
            self.bits.resize(new_words, 0);
            self.block_prefix.resize(blocks + 1, self.positions.len() as u32);
        }
    }

    pub fn set(&mut self, value: ValueId, position: FullPosition) {
        let id = value.get() as usize;
        let word = id >> 6;
        self.grow_words(word + 1);
        let bit = id & 63;
        let block = word >> 3;
        if let Some(rank) = self.rank(value) {
            self.positions[rank] = position;
            return;
        }
        let mut rank = self.block_prefix[block] as usize;
        for value in &self.bits[(block << 3)..word] {
            rank += value.count_ones() as usize;
        }
        if bit > 0 {
            rank += (self.bits[word] & ((1u64 << bit) - 1)).count_ones() as usize;
        }
        self.bits[word] |= 1u64 << bit;
        self.positions.insert(rank, position);
        for prefix in &mut self.block_prefix[(block + 1)..] {
            *prefix += 1;
        }
    }

    pub(crate) fn build(pairs: &[(ValueId, FullPosition)]) -> Self {
        let mut index = InvokePositionIndex {
            bits: Vec::new(),
            block_prefix: Vec::new(),
            positions: Vec::with_capacity(pairs.len()),
        };
        if let Some((last, _)) = pairs.last() {
            index.grow_words(((last.get() as usize) >> 6) + 1);
        } else {
            index.block_prefix.push(0);
        }
        for &(id, position) in pairs {
            let word = (id.get() as usize) >> 6;
            index.bits[word] |= 1u64 << (id.get() & 63);
            index.positions.push(position);
        }
        let mut total = 0u32;
        let blocks = index.block_prefix.len().saturating_sub(1);
        for block in 0..blocks {
            index.block_prefix[block] = total;
            for bits in &index.bits[(block * 8)..(block * 8 + 8)] {
                total += bits.count_ones();
            }
        }
        index.block_prefix[blocks] = total;
        index
    }
}
