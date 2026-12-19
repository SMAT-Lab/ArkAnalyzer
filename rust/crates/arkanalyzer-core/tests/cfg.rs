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

use arkanalyzer_core::base::ir::{IrArena, StmtKind};
use arkanalyzer_core::graph::cfg::{BasicBlock, Cfg};

fn mk_stmts(arena: &mut IrArena, n: usize) -> Vec<arkanalyzer_core::base::ir::StmtId> {
    (0..n).map(|_| arena.add_stmt(StmtKind::ReturnVoid)).collect()
}

#[test]
fn block_stmt_order_and_insert() {
    let mut arena = IrArena::new();
    let s = mk_stmts(&mut arena, 4);
    let mut bb = BasicBlock::new();
    bb.add_tail(&s[0..2]);
    bb.add_head(&[s[2]]);
    bb.add_stmt(s[3]);
    assert_eq!(bb.stmts, vec![s[2], s[0], s[1], s[3]]);
    assert_eq!(bb.get_head(), Some(s[2]));
    assert_eq!(bb.get_tail(), Some(s[3]));
    bb.insert_after(&[s[3]], s[0]);
    assert_eq!(bb.stmts.iter().filter(|&&x| x == s[3]).count(), 2);
    bb.remove(s[3]);
    assert_eq!(bb.stmts, vec![s[2], s[0], s[1], s[3]]);
    assert_eq!(bb.get_tail(), Some(s[3]));
}

#[test]
fn cfg_block_order_and_stmts() {
    let mut arena = IrArena::new();
    let s = mk_stmts(&mut arena, 4);
    let mut cfg = Cfg::new();
    let mut b0 = BasicBlock::new();
    b0.add_tail(&s[0..2]);
    let mut b1 = BasicBlock::new();
    b1.add_tail(&s[2..4]);
    let id0 = cfg.add_block(&mut arena, b0);
    let id1 = cfg.add_block(&mut arena, b1);
    assert_eq!(cfg.get_stmts(), s);
    cfg.set_starting_stmt(s[0]);
    assert_eq!(cfg.get_starting_block(&arena), Some(id0));
    cfg.block_mut(id0).add_successor_block(id1);
    cfg.block_mut(id1).add_predecessor_block(id0);
    assert_eq!(cfg.block(id0).successor_blocks, vec![id1]);
    assert!(cfg.get_unreachable_blocks(&arena).is_empty());
}

#[test]
fn cfg_insert_and_remove() {
    let mut arena = IrArena::new();
    let s = mk_stmts(&mut arena, 3);
    let mut cfg = Cfg::new();
    let mut b = BasicBlock::new();
    b.add_tail(&[s[0], s[2]]);
    let id = cfg.add_block(&mut arena, b);
    cfg.insert_before(&mut arena, &[s[1]], s[2]);
    assert_eq!(cfg.block(id).stmts, vec![s[0], s[1], s[2]]);
    cfg.remove(&mut arena, s[1]);
    assert_eq!(cfg.block(id).stmts, vec![s[0], s[2]]);
    assert_eq!(arena.stmt(s[1]).common.block(), Some(id), "remove keeps the stale owning block");
}

#[test]
fn cfg_unreachable_blocks() {
    let mut arena = IrArena::new();
    let s = mk_stmts(&mut arena, 3);
    let mut cfg = Cfg::new();
    let mut b0 = BasicBlock::new();
    b0.add_stmt(s[0]);
    let mut b1 = BasicBlock::new();
    b1.add_stmt(s[1]);
    let mut b2 = BasicBlock::new();
    b2.add_stmt(s[2]);
    let id0 = cfg.add_block(&mut arena, b0);
    let id1 = cfg.add_block(&mut arena, b1);
    let id2 = cfg.add_block(&mut arena, b2);
    cfg.set_starting_stmt(s[0]);
    cfg.block_mut(id0).add_successor_block(id1);
    let unreachable = cfg.get_unreachable_blocks(&arena);
    assert_eq!(unreachable, vec![id2]);
}

#[test]
fn cfg_compact_edge_helpers_preserve_order_and_reverse_links() {
    let mut arena = IrArena::new();
    let s = mk_stmts(&mut arena, 4);
    let mut cfg = Cfg::new();
    let mut blocks = Vec::new();
    for &stmt in &s {
        let mut block = BasicBlock::new();
        block.add_stmt(stmt);
        blocks.push(block);
    }
    let ids: Vec<_> = blocks.into_iter().map(|block| cfg.add_block(&mut arena, block)).collect();
    let (id0, id1, id2, id3) = (ids[0], ids[1], ids[2], ids[3]);
    cfg.set_starting_stmt(s[0]);

    cfg.link_basic_block(id0, id1);
    cfg.link_basic_block(id0, id2);
    cfg.link_basic_block(id1, id3);
    cfg.link_basic_block(id2, id3);
    assert_eq!(cfg.block(id0).successor_blocks.as_slice(), &[id1, id2]);
    assert_eq!(cfg.block(id3).predecessor_blocks.as_slice(), &[id1, id2]);

    assert!(cfg.prune_basic_block(id1));
    assert!(cfg.removed_blocks.contains(&id1));
    assert_eq!(cfg.block(id0).successor_blocks.as_slice(), &[id3, id2]);
    assert_eq!(cfg.block(id3).predecessor_blocks.as_slice(), &[id2, id0]);

    cfg.unlink_basic_block(id0, id2);
    assert_eq!(cfg.block(id0).successor_blocks.as_slice(), &[id3]);
    assert!(cfg.block(id2).predecessor_blocks.is_empty());

    cfg.link_exceptional_basic_block(id0, id2);
    assert_eq!(cfg.block(id0).exceptional_successor_blocks(), Some(&vec![id2]));
    assert_eq!(cfg.block(id2).exceptional_predecessor_blocks(), Some(&vec![id0]));

    cfg.unlink_successors_of_basic_block(id0);
    assert!(cfg.block(id0).successor_blocks.is_empty());
    assert_eq!(cfg.block(id3).predecessor_blocks.as_slice(), &[id2]);
    assert_eq!(cfg.get_unreachable_blocks(&arena), vec![id1, id2, id3]);
}
