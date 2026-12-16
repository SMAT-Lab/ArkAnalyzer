use crate::graph::cfg::Cfg;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct DominanceFinder {
    dominators: HashMap<u32, HashSet<u32>>,
    idom: HashMap<u32, u32>,
}

impl DominanceFinder {
    pub fn new(cfg: &Cfg) -> Self {
        let mut dominators: HashMap<u32, HashSet<u32>> = HashMap::new();
        let entry = cfg.entry_block.get();
        for block in 0..cfg.blocks.len() as u32 {
            let mut set: HashSet<u32> = HashSet::new();
            if block == entry {
                set.insert(block);
            } else {
                for other in 0..cfg.blocks.len() as u32 {
                    set.insert(other);
                }
            }
            dominators.insert(block, set);
        }
        let mut changed = true;
        while changed {
            changed = false;
            for block in 0..cfg.blocks.len() as u32 {
                if block == entry {
                    continue;
                }
                let predecessors = &cfg.blocks[block as usize].predecessor_blocks;
                let mut intersection: Option<HashSet<u32>> = None;
                for &predecessor in predecessors {
                    let Some(pred_set) = dominators.get(&predecessor) else {
                        continue;
                    };
                    intersection = Some(match intersection {
                        None => pred_set.clone(),
                        Some(current) => current.intersection(pred_set).copied().collect(),
                    });
                }
                let mut new_set = intersection.unwrap_or_default();
                new_set.insert(block);
                if dominators.get(&block) != Some(&new_set) {
                    dominators.insert(block, new_set);
                    changed = true;
                }
            }
        }
        let mut idom = HashMap::new();
        for block in 0..cfg.blocks.len() as u32 {
            if block == entry {
                continue;
            }
            let Some(set) = dominators.get(&block) else {
                continue;
            };
            let mut candidate: Option<u32> = None;
            for &dominator in set {
                if dominator == block {
                    continue;
                }
                let dominates_other = set.contains(&dominator) && !dominators.get(&dominator).map(|other_set| other_set.contains(&block) && other_set.len() < set.len()).unwrap_or(false);
                if dominates_other {
                    candidate = match candidate {
                        None => Some(dominator),
                        Some(current) => {
                            let current_size = dominators.get(&current).map(|s| s.len()).unwrap_or(usize::MAX);
                            let new_size = dominators.get(&dominator).map(|s| s.len()).unwrap_or(usize::MAX);
                            if new_size > current_size { Some(dominator) } else { Some(current) }
                        }
                    };
                }
            }
            if let Some(idom_block) = candidate {
                idom.insert(block, idom_block);
            }
        }
        Self { dominators, idom }
    }

    pub fn is_dominated(&self, block: u32, by: u32) -> bool {
        self.dominators.get(&block).map(|set| set.contains(&by)).unwrap_or(false)
    }

    pub fn get_idom(&self, block: u32) -> Option<u32> {
        self.idom.get(&block).copied()
    }

    pub fn get_dominators(&self, block: u32) -> HashSet<u32> {
        self.dominators.get(&block).cloned().unwrap_or_default()
    }

    pub fn get_dominance_frontiers(&self, block: u32, cfg: &Cfg) -> Vec<u32> {
        let mut frontiers: Vec<u32> = Vec::new();
        for candidate in 0..cfg.blocks.len() as u32 {
            if cfg.blocks[candidate as usize].predecessor_blocks.len() < 2 {
                continue;
            }
            for &predecessor in &cfg.blocks[candidate as usize].predecessor_blocks {
                if self.is_dominated(predecessor, block) && predecessor != block {
                    if !frontiers.contains(&candidate) {
                        frontiers.push(candidate);
                    }
                    break;
                }
            }
        }
        frontiers
    }
}

#[derive(Clone, Debug, Default)]
pub struct DominanceTree {
    children: HashMap<u32, Vec<u32>>,
    preorder: Vec<u32>,
}

impl DominanceTree {
    pub fn new(finder: &DominanceFinder, cfg: &Cfg) -> Self {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for block in 0..cfg.blocks.len() as u32 {
            if let Some(parent) = finder.get_idom(block) {
                children.entry(parent).or_default().push(block);
            }
        }
        let mut preorder = Vec::new();
        let mut stack = vec![cfg.entry_block.get()];
        while let Some(block) = stack.pop() {
            preorder.push(block);
            if let Some(kids) = children.get(&block) {
                for &kid in kids.iter().rev() {
                    stack.push(kid);
                }
            }
        }
        Self { children, preorder }
    }

    pub fn get_children(&self, block: u32) -> &[u32] {
        self.children.get(&block).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn get_preorder(&self) -> &[u32] {
        &self.preorder
    }
}
