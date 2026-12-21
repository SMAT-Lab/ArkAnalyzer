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

use crate::base::ids::BlockId;

/// Block iteration order of a [`Cfg`](crate::graph::cfg::Cfg).
///
/// CFGs whose block order is the identity (`0..len`) store only the length; the explicit
/// block list is allocated only when `topological_sort_block_order` leaves a different order.
#[derive(Clone, Debug, Default)]
pub struct BlockOrder {
    len: u32,
    #[allow(clippy::box_collection)]
    explicit: Option<Box<Vec<BlockId>>>,
}

impl BlockOrder {
    pub fn identity(len: usize) -> Self {
        Self {
            len: u32::try_from(len).expect("block count exceeds u32"),
            explicit: None,
        }
    }

    pub fn from_vec(order: Vec<BlockId>) -> Self {
        let len = u32::try_from(order.len()).expect("block count exceeds u32");
        if order.iter().enumerate().all(|(index, block)| block.get() as usize == index) {
            return Self { len, explicit: None };
        }
        Self { len, explicit: Some(Box::new(order)) }
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> BlockOrderIter<'_> {
        match &self.explicit {
            Some(order) => BlockOrderIter::Explicit(order.iter()),
            None => BlockOrderIter::Identity { next: 0, end: self.len },
        }
    }

    pub fn to_vec(&self) -> Vec<BlockId> {
        self.iter().collect()
    }

    pub fn get(&self, index: usize) -> Option<BlockId> {
        if index >= self.len() {
            return None;
        }
        match &self.explicit {
            Some(order) => Some(order[index]),
            None => BlockId::new(u32::try_from(index).expect("block index exceeds u32")),
        }
    }

    pub fn push(&mut self, block: BlockId) {
        let len = self.len();
        match &mut self.explicit {
            Some(order) => {
                order.push(block);
                self.len += 1;
            }
            None if block.get() as usize == len => self.len += 1,
            None => {
                let mut order: Vec<BlockId> = (0..len).map(|index| BlockId::new(index as u32).expect("block id is valid")).collect();
                order.push(block);
                self.len += 1;
                self.explicit = Some(Box::new(order));
            }
        }
    }

    pub fn shrink_to_fit(&mut self) {
        if let Some(order) = self.explicit.as_deref_mut() {
            order.shrink_to_fit();
        }
    }

    /// Explicit order list, or `None` when the order is the identity.
    pub(crate) fn explicit(&self) -> Option<&Vec<BlockId>> {
        self.explicit.as_deref()
    }

    /// Heap bytes owned by the explicit block list (zero for an identity order).
    pub fn heap_bytes(&self) -> u64 {
        match &self.explicit {
            Some(order) => std::mem::size_of::<Vec<BlockId>>() as u64 + order.capacity() as u64 * std::mem::size_of::<BlockId>() as u64,
            None => 0,
        }
    }
}

pub enum BlockOrderIter<'a> {
    Identity { next: u32, end: u32 },
    Explicit(std::slice::Iter<'a, BlockId>),
}

impl Iterator for BlockOrderIter<'_> {
    type Item = BlockId;

    fn next(&mut self) -> Option<BlockId> {
        match self {
            Self::Identity { next, end } => {
                if next == end {
                    return None;
                }
                let block = BlockId::new(*next).expect("block id is valid");
                *next += 1;
                Some(block)
            }
            Self::Explicit(order) => order.next().copied(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Identity { next, end } => {
                let remaining = end.saturating_sub(*next) as usize;
                (remaining, Some(remaining))
            }
            Self::Explicit(order) => order.size_hint(),
        }
    }
}

impl DoubleEndedIterator for BlockOrderIter<'_> {
    fn next_back(&mut self) -> Option<BlockId> {
        match self {
            Self::Identity { next, end } => {
                if next == end {
                    return None;
                }
                *end -= 1;
                BlockId::new(*end)
            }
            Self::Explicit(order) => order.next_back().copied(),
        }
    }
}

impl ExactSizeIterator for BlockOrderIter<'_> {}

impl<'a> IntoIterator for &'a BlockOrder {
    type Item = BlockId;
    type IntoIter = BlockOrderIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
