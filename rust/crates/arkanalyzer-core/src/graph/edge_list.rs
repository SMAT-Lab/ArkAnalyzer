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
use std::ops::{Deref, DerefMut, Index, IndexMut};

/// Compact predecessor/successor storage mirroring the mainline
/// `BasicBlock | BasicBlock[] | undefined` union: no edge and a single edge stay inline, only
/// two or more edges allocate a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum EdgeList {
    #[default]
    Empty,
    One(BlockId),
    #[allow(clippy::box_collection)]
    Many(Box<Vec<BlockId>>),
}

impl EdgeList {
    pub const fn new() -> Self {
        Self::Empty
    }

    pub fn single(block: BlockId) -> Self {
        Self::One(block)
    }

    pub fn as_slice(&self) -> &[BlockId] {
        match self {
            Self::Empty => &[],
            Self::One(block) => std::slice::from_ref(block),
            Self::Many(blocks) => blocks.as_slice(),
        }
    }

    pub fn as_mut_slice(&mut self) -> &mut [BlockId] {
        match self {
            Self::Empty => &mut [],
            Self::One(block) => std::slice::from_mut(block),
            Self::Many(blocks) => blocks.as_mut_slice(),
        }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, BlockId> {
        self.as_slice().iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, BlockId> {
        self.as_mut_slice().iter_mut()
    }

    pub fn push(&mut self, block: BlockId) {
        match self {
            Self::Empty => *self = Self::One(block),
            Self::One(first) => {
                let first = *first;
                *self = Self::Many(Box::new(vec![first, block]));
            }
            Self::Many(blocks) => blocks.push(block),
        }
    }

    pub fn insert(&mut self, index: usize, block: BlockId) {
        match self {
            Self::Empty => {
                assert!(index == 0, "insertion index (is {index}) should be <= len (is 0)");
                *self = Self::One(block);
            }
            Self::One(first) => {
                assert!(index <= 1, "insertion index (is {index}) should be <= len (is 1)");
                let first = *first;
                let blocks = if index == 0 { vec![block, first] } else { vec![first, block] };
                *self = Self::Many(Box::new(blocks));
            }
            Self::Many(blocks) => blocks.insert(index, block),
        }
    }

    pub fn remove(&mut self, index: usize) -> BlockId {
        match self {
            Self::Empty => panic!("removal index (is {index}) should be < len (is 0)"),
            Self::One(block) => {
                assert!(index == 0, "removal index (is {index}) should be < len (is 1)");
                let removed = *block;
                *self = Self::Empty;
                removed
            }
            Self::Many(blocks) => {
                let removed = blocks.remove(index);
                self.demote_many();
                removed
            }
        }
    }

    pub fn pop(&mut self) -> Option<BlockId> {
        match self {
            Self::Empty => None,
            Self::One(block) => {
                let last = *block;
                *self = Self::Empty;
                Some(last)
            }
            Self::Many(blocks) => {
                let last = blocks.pop();
                self.demote_many();
                last
            }
        }
    }

    pub fn clear(&mut self) {
        *self = Self::Empty;
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&BlockId) -> bool) {
        match self {
            Self::Empty => {}
            Self::One(block) => {
                if !keep(block) {
                    *self = Self::Empty;
                }
            }
            Self::Many(blocks) => {
                blocks.retain(keep);
                self.demote_many();
            }
        }
    }

    pub fn shrink_to_fit(&mut self) {
        if let Self::Many(blocks) = self {
            blocks.shrink_to_fit();
        }
    }

    fn demote_many(&mut self) {
        let Self::Many(blocks) = self else {
            return;
        };
        match blocks.len() {
            0 => *self = Self::Empty,
            1 => {
                let only = blocks[0];
                *self = Self::One(only);
            }
            _ => {}
        }
    }
}

impl From<BlockId> for EdgeList {
    fn from(block: BlockId) -> Self {
        Self::One(block)
    }
}

impl From<Vec<BlockId>> for EdgeList {
    fn from(blocks: Vec<BlockId>) -> Self {
        match blocks.len() {
            0 => Self::Empty,
            1 => Self::One(blocks[0]),
            _ => Self::Many(Box::new(blocks)),
        }
    }
}

impl From<&[BlockId]> for EdgeList {
    fn from(blocks: &[BlockId]) -> Self {
        match blocks.len() {
            0 => Self::Empty,
            1 => Self::One(blocks[0]),
            _ => Self::Many(Box::new(blocks.to_vec())),
        }
    }
}

impl Deref for EdgeList {
    type Target = [BlockId];

    fn deref(&self) -> &[BlockId] {
        self.as_slice()
    }
}

impl DerefMut for EdgeList {
    fn deref_mut(&mut self) -> &mut [BlockId] {
        self.as_mut_slice()
    }
}

impl Index<usize> for EdgeList {
    type Output = BlockId;

    fn index(&self, index: usize) -> &BlockId {
        &self.as_slice()[index]
    }
}

impl IndexMut<usize> for EdgeList {
    fn index_mut(&mut self, index: usize) -> &mut BlockId {
        &mut self.as_mut_slice()[index]
    }
}

impl PartialEq<Vec<BlockId>> for EdgeList {
    fn eq(&self, other: &Vec<BlockId>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialEq<[BlockId]> for EdgeList {
    fn eq(&self, other: &[BlockId]) -> bool {
        self.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[BlockId; N]> for EdgeList {
    fn eq(&self, other: &[BlockId; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<'a> IntoIterator for &'a EdgeList {
    type Item = &'a BlockId;
    type IntoIter = std::slice::Iter<'a, BlockId>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a> IntoIterator for &'a mut EdgeList {
    type Item = &'a mut BlockId;
    type IntoIter = std::slice::IterMut<'a, BlockId>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

impl IntoIterator for EdgeList {
    type Item = BlockId;
    type IntoIter = EdgeListIntoIter;

    fn into_iter(self) -> Self::IntoIter {
        EdgeListIntoIter { list: self, index: 0 }
    }
}

pub struct EdgeListIntoIter {
    list: EdgeList,
    index: usize,
}

impl Iterator for EdgeListIntoIter {
    type Item = BlockId;

    fn next(&mut self) -> Option<BlockId> {
        let block = self.list.as_slice().get(self.index).copied()?;
        self.index += 1;
        Some(block)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.list.len().saturating_sub(self.index);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for EdgeListIntoIter {}
