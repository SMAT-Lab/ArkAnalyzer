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

use crate::graph::cfg::{BlockId, Cfg};
use std::collections::{HashMap, HashSet};

fn ordered_block_ids(cfg: &Cfg) -> Vec<BlockId> {
    let ordered: Vec<BlockId> = cfg.block_order.iter().filter(|block| !cfg.removed_blocks.contains(block)).collect();
    if !ordered.is_empty() {
        return ordered;
    }
    (0..cfg.blocks.len())
        .filter_map(|index| BlockId::new(u32::try_from(index).ok()?))
        .filter(|block| !cfg.removed_blocks.contains(block))
        .collect()
}

/// Port of mainline `DominanceFinder`: immediate dominators are indexed by the CFG block
/// iteration order (`block_order`) and dominance frontiers keep mainline's insertion order.
#[derive(Clone, Debug, Default)]
pub struct DominanceFinder {
    blocks: Vec<BlockId>,
    block_to_index: HashMap<BlockId, usize>,
    immediate_dominators: Vec<i32>,
    dominance_frontiers: Vec<Vec<BlockId>>,
}

impl DominanceFinder {
    pub fn new(cfg: &Cfg) -> Self {
        let blocks = ordered_block_ids(cfg);
        let block_to_index: HashMap<BlockId, usize> = blocks.iter().enumerate().map(|(index, &block)| (block, index)).collect();
        let immediate_dominators = compute_immediate_dominators(cfg, &blocks, &block_to_index);
        let dominance_frontiers = compute_dominance_frontiers(cfg, &blocks, &block_to_index, &immediate_dominators);
        Self {
            blocks,
            block_to_index,
            immediate_dominators,
            dominance_frontiers,
        }
    }

    #[doc(alias = "isDominated")]
    pub fn is_dominated(&self, block: BlockId, by: BlockId) -> bool {
        let mut current = Some(block);
        while let Some(candidate) = current {
            if candidate == by {
                return true;
            }
            let Some(index) = self.block_to_index.get(&candidate).copied() else {
                return false;
            };
            let idom = self.immediate_dominators[index];
            if idom < 0 {
                return false;
            }
            let parent = self.blocks[idom as usize];
            current = (parent != candidate).then_some(parent);
        }
        false
    }

    #[doc(alias = "getIdom")]
    pub fn get_idom(&self, block: BlockId) -> Option<BlockId> {
        let index = *self.block_to_index.get(&block)?;
        let idom = *self.immediate_dominators.get(index)?;
        if idom < 0 {
            return None;
        }
        let parent = *self.blocks.get(usize::try_from(idom).ok()?)?;
        (parent != block).then_some(parent)
    }

    #[doc(alias = "getDominators")]
    pub fn get_dominators(&self, block: BlockId) -> HashSet<BlockId> {
        let mut dominators = HashSet::new();
        let mut current = Some(block);
        while let Some(candidate) = current {
            if !dominators.insert(candidate) {
                break;
            }
            let Some(index) = self.block_to_index.get(&candidate).copied() else {
                break;
            };
            let idom = self.immediate_dominators[index];
            if idom < 0 {
                break;
            }
            let parent = self.blocks[idom as usize];
            current = (parent != candidate).then_some(parent);
        }
        dominators
    }

    #[doc(alias = "getDominanceFrontiers")]
    pub fn get_dominance_frontiers(&self, block: BlockId, _cfg: &Cfg) -> Vec<BlockId> {
        let Some(&index) = self.block_to_index.get(&block) else {
            return Vec::new();
        };
        self.dominance_frontiers.get(index).cloned().unwrap_or_default()
    }

    #[doc(alias = "getBlocks")]
    pub fn get_blocks(&self) -> &[BlockId] {
        &self.blocks
    }

    #[doc(alias = "getRoot")]
    pub fn get_root(&self) -> Option<BlockId> {
        self.blocks.first().copied()
    }
}

fn compute_immediate_dominators(cfg: &Cfg, blocks: &[BlockId], block_to_index: &HashMap<BlockId, usize>) -> Vec<i32> {
    let count = blocks.len();
    let mut idoms = vec![-1i32; count];
    if count == 0 {
        return idoms;
    }
    idoms[0] = 0;
    let starting_index = block_to_index.get(&cfg.entry_block).copied().unwrap_or(0);
    let mut changed = true;
    while changed {
        changed = false;
        for (block_index, &block) in blocks.iter().enumerate() {
            if block_index == starting_index {
                continue;
            }
            let predecessors: Vec<usize> = cfg.blocks[block.get() as usize]
                .predecessor_blocks
                .iter()
                .filter_map(|&predecessor| block_to_index.get(&predecessor).copied())
                .collect();
            let Some(&first_defined) = predecessors.iter().find(|&&index| idoms[index] != -1) else {
                continue;
            };
            let mut new_idom = first_defined;
            for predecessor_index in predecessors.iter().copied().filter(|&index| idoms[index] != -1) {
                new_idom = intersect(new_idom, predecessor_index, &idoms);
            }
            if idoms[block_index] != new_idom as i32 {
                idoms[block_index] = new_idom as i32;
                changed = true;
            }
        }
    }
    idoms
}

fn intersect(mut a: usize, mut b: usize, idoms: &[i32]) -> usize {
    while a != b {
        if a > b {
            a = idoms[a] as usize;
        } else {
            b = idoms[b] as usize;
        }
    }
    a
}

fn compute_dominance_frontiers(cfg: &Cfg, blocks: &[BlockId], block_to_index: &HashMap<BlockId, usize>, idoms: &[i32]) -> Vec<Vec<BlockId>> {
    let mut frontiers: Vec<Vec<BlockId>> = vec![Vec::new(); blocks.len()];
    for (block_index, &block) in blocks.iter().enumerate() {
        let predecessors: Vec<usize> = cfg.blocks[block.get() as usize]
            .predecessor_blocks
            .iter()
            .filter_map(|&predecessor| block_to_index.get(&predecessor).copied())
            .collect();
        if predecessors.len() <= 1 {
            continue;
        }
        for &predecessor_index in &predecessors {
            add_dominance_frontier(&mut frontiers, blocks, idoms, block_index, predecessor_index);
        }
    }
    frontiers
}

fn add_dominance_frontier(frontiers: &mut [Vec<BlockId>], blocks: &[BlockId], idoms: &[i32], block_index: usize, mut index: usize) {
    let candidate = blocks[block_index];
    while index != idoms[block_index] as usize {
        let next = idoms[index];
        if next < 0 {
            break;
        }
        if !frontiers[index].contains(&candidate) {
            frontiers[index].push(candidate);
        }
        index = next as usize;
    }
}

#[derive(Clone, Debug, Default)]
pub struct DominanceTree {
    children: HashMap<BlockId, Vec<BlockId>>,
    preorder: Vec<BlockId>,
}

impl DominanceTree {
    pub fn new(finder: &DominanceFinder, cfg: &Cfg) -> Self {
        let mut children: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
        let root = finder.get_root();
        for &block in finder.get_blocks() {
            if Some(block) == root {
                continue;
            }
            let Some(parent) = finder.get_idom(block) else {
                continue;
            };
            children.entry(parent).or_default().push(block);
        }
        let mut preorder = Vec::new();
        let start = root.or(Some(cfg.entry_block));
        let Some(root) = start else {
            return Self { children, preorder };
        };
        if !finder.get_blocks().contains(&root) {
            return Self { children, preorder };
        }
        let mut stack = vec![root];
        while let Some(block) = stack.pop() {
            preorder.push(block);
            if let Some(kids) = children.get(&block) {
                stack.extend(kids.iter().rev().copied());
            }
        }
        Self { children, preorder }
    }

    #[doc(alias = "getChildren")]
    pub fn get_children(&self, block: BlockId) -> &[BlockId] {
        self.children.get(&block).map(Vec::as_slice).unwrap_or(&[])
    }

    #[doc(alias = "getPreorder")]
    pub fn get_preorder(&self) -> &[BlockId] {
        &self.preorder
    }
}
