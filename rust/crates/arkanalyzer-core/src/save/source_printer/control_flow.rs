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

use crate::scene::Scene;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoopKind {
    While,
    For,
    DoWhile,
}

#[derive(Clone)]
pub(super) struct LoopInfo {
    pub(super) kind: LoopKind,
    pub(super) blocks: std::collections::HashSet<u32>,
    pub(super) exit: u32,
    pub(super) continue_target: u32,
    pub(super) inc_block: Option<u32>,
    pub(super) condition_block: Option<u32>,
    pub(super) negate: bool,
}

#[derive(Clone)]
pub(super) struct LoopContext {
    pub(super) blocks: std::collections::HashSet<u32>,
    pub(super) continue_targets: std::collections::HashSet<u32>,
}

pub(super) fn cfg_successors(cfg: &crate::graph::cfg::Cfg, block: u32) -> Vec<u32> {
    cfg.blocks[block as usize].successor_blocks.iter().map(|successor| successor.get()).collect()
}

fn cfg_predecessors(cfg: &crate::graph::cfg::Cfg, block: u32) -> Vec<u32> {
    cfg.blocks[block as usize].predecessor_blocks.iter().map(|predecessor| predecessor.get()).collect()
}

pub(super) fn analyze_loops(scene: &Scene, cfg: &crate::graph::cfg::Cfg) -> std::collections::HashMap<u32, LoopInfo> {
    let start = cfg.get_starting_block(&scene.ir_arena).unwrap_or(cfg.entry_block.get().into()).get();
    let reachable = loop_reachable_blocks(cfg, start);
    let dominators = compute_loop_dominators(cfg, start, &reachable);
    let back_sources = find_loop_back_sources(cfg, &reachable, &dominators);
    let mut loops: std::collections::HashMap<u32, LoopInfo> = std::collections::HashMap::new();
    for (&header, sources) in &back_sources {
        let mut best: Option<(std::collections::HashSet<u32>, u32)> = None;
        for &source in sources {
            let set = natural_loop_blocks(cfg, header, source, &reachable);
            if best.as_ref().is_none_or(|(current, _)| set.len() > current.len()) {
                best = Some((set, source));
            }
        }
        let Some((set, source)) = best else {
            continue;
        };
        if let Some(info) = classify_loop(scene, cfg, header, source, set) {
            loops.insert(header, info);
        }
    }
    loops
}

fn loop_reachable_blocks(cfg: &crate::graph::cfg::Cfg, start: u32) -> std::collections::HashSet<u32> {
    let mut reachable: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut stack = vec![start];
    while let Some(block) = stack.pop() {
        if !reachable.insert(block) {
            continue;
        }
        stack.extend(cfg_successors(cfg, block));
    }
    reachable
}

fn compute_loop_dominators(cfg: &crate::graph::cfg::Cfg, start: u32, reachable: &std::collections::HashSet<u32>) -> std::collections::HashMap<u32, std::collections::HashSet<u32>> {
    let mut dominators: std::collections::HashMap<u32, std::collections::HashSet<u32>> = std::collections::HashMap::new();
    for &block in reachable {
        dominators.insert(block, reachable.clone());
    }
    dominators.insert(start, std::collections::HashSet::from([start]));
    loop {
        let mut changed = false;
        let mut blocks: Vec<u32> = reachable.iter().copied().collect();
        blocks.sort_unstable();
        for block in blocks {
            if block == start {
                continue;
            }
            let preds: Vec<u32> = cfg_predecessors(cfg, block).into_iter().filter(|pred| reachable.contains(pred)).collect();
            let mut next: std::collections::HashSet<u32> = preds.first().map(|pred| dominators[pred].clone()).unwrap_or_default();
            for pred in preds.iter().skip(1) {
                next = next.intersection(&dominators[pred]).copied().collect();
            }
            next.insert(block);
            if dominators.get(&block) != Some(&next) {
                dominators.insert(block, next);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    dominators
}

fn find_loop_back_sources(
    cfg: &crate::graph::cfg::Cfg,
    reachable: &std::collections::HashSet<u32>,
    dominators: &std::collections::HashMap<u32, std::collections::HashSet<u32>>,
) -> std::collections::HashMap<u32, Vec<u32>> {
    let mut back_sources: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    let mut blocks: Vec<u32> = reachable.iter().copied().collect();
    blocks.sort_unstable();
    for &block in &blocks {
        for successor in cfg_successors(cfg, block) {
            if reachable.contains(&successor) && dominators[&block].contains(&successor) {
                back_sources.entry(successor).or_default().push(block);
            }
        }
    }
    back_sources
}

fn natural_loop_blocks(cfg: &crate::graph::cfg::Cfg, header: u32, source: u32, reachable: &std::collections::HashSet<u32>) -> std::collections::HashSet<u32> {
    let mut set: std::collections::HashSet<u32> = std::collections::HashSet::from([header]);
    let mut work = vec![source];
    while let Some(node) = work.pop() {
        if !set.insert(node) {
            continue;
        }
        for pred in cfg_predecessors(cfg, node) {
            if reachable.contains(&pred) && !set.contains(&pred) {
                work.push(pred);
            }
        }
    }
    set
}

fn classify_loop(scene: &Scene, cfg: &crate::graph::cfg::Cfg, header: u32, source: u32, set: std::collections::HashSet<u32>) -> Option<LoopInfo> {
    use crate::base::ir::StmtKind;
    let header_last = cfg.blocks[header as usize].stmts.last().copied();
    let header_last_is_if = header_last.is_some_and(|stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::If { .. }));
    let source_successors = cfg_successors(cfg, source);
    let source_last_is_if = cfg.blocks[source as usize]
        .stmts
        .last()
        .is_some_and(|stmt| matches!(scene.ir_arena.stmt(*stmt).kind, StmtKind::If { .. }));
    if source == header && header_last_is_if && source_successors.len() == 2 && source_successors[0] == header && !set.contains(&source_successors[1]) {
        return Some(LoopInfo {
            kind: LoopKind::DoWhile,
            blocks: set,
            exit: source_successors[1],
            continue_target: header,
            inc_block: None,
            condition_block: Some(header),
            negate: false,
        });
    }
    if source != header && source_last_is_if && source_successors.len() == 2 && source_successors[0] == header && !set.contains(&source_successors[1]) {
        let exit = source_successors[1];
        return Some(LoopInfo {
            kind: LoopKind::DoWhile,
            blocks: set,
            exit,
            continue_target: source,
            inc_block: None,
            condition_block: Some(source),
            negate: false,
        });
    }
    classify_header_controlled_loop(cfg, header, source, set, header_last_is_if)
}

fn classify_header_controlled_loop(cfg: &crate::graph::cfg::Cfg, header: u32, source: u32, set: std::collections::HashSet<u32>, header_last_is_if: bool) -> Option<LoopInfo> {
    let source_successors = cfg_successors(cfg, source);
    if !header_last_is_if {
        return None;
    }
    let header_successors = cfg_successors(cfg, header);
    if header_successors.len() != 2 {
        return None;
    }
    let outside: Vec<u32> = header_successors.iter().copied().filter(|successor| !set.contains(successor)).collect();
    if outside.len() != 1 {
        return None;
    }
    let exit = outside[0];
    let (body_first, negate) = if header_successors[0] == exit {
        (header_successors[1], true)
    } else {
        (header_successors[0], false)
    };
    if !set.contains(&body_first) {
        return None;
    }
    let in_loop_preds: Vec<u32> = cfg_predecessors(cfg, header).into_iter().filter(|pred| set.contains(pred)).collect();
    let inc_candidate =
        if source != header && source_successors.len() == 1 && source_successors[0] == header && cfg.blocks[source as usize].stmts.len() == 1 && in_loop_preds.len() == 1 && in_loop_preds[0] == source
        {
            Some(source)
        } else {
            None
        };
    let (kind, continue_target, inc_block) = match inc_candidate {
        Some(inc) => (LoopKind::For, inc, Some(inc)),
        None => (LoopKind::While, header, None),
    };
    Some(LoopInfo {
        kind,
        blocks: set,
        exit,
        continue_target,
        inc_block,
        condition_block: None,
        negate,
    })
}
