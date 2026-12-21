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

//! Rust port of `tests/unit/core/graph/StmtBlock.test.ts` (mainline 21 invariants).
//!
//! The mainline model is object based: `Stmt.block` is a pointer to a `BasicBlock` and
//! `BasicBlock.cfg` is a pointer to the owning `Cfg`. In the arena model the same ownership
//! chain is expressed with ids: `StmtCommon::block(): Option<BlockId>` and
//! `BasicBlock::cfg: Option<CfgId>`. Statements live in `IrArena`, so every mutation that
//! stamps ownership is a `Cfg` method taking `&mut IrArena` (the `BasicBlock`-level vector
//! helpers stay arena-free and are only used before a block joins a CFG).
//!
//! Where the TS test moves a statement between two standalone `BasicBlock`s, the Rust test
//! moves it between two blocks of one `Cfg`: a `BlockId` is only meaningful inside its CFG.

use arkanalyzer_core::base::ids::{BlockId, StmtId};
use arkanalyzer_core::base::ir::{IrArena, StmtKind};
use arkanalyzer_core::graph::cfg::{BasicBlock, Cfg};

fn ret(arena: &mut IrArena) -> StmtId {
    arena.add_stmt(StmtKind::ReturnVoid)
}

/// `new Cfg(); block.addStmt(starting); block.addStmt(new ...); cfg.addBlock(block);
///  cfg.setStartingStmt(starting)` from the mainline fixture.
fn build_cfg(arena: &mut IrArena) -> (Cfg, BlockId, StmtId) {
    let mut cfg = Cfg::new();
    let block = cfg.add_block(arena, BasicBlock::new());
    let starting = ret(arena);
    cfg.add_stmt(arena, block, starting);
    let second = ret(arena);
    cfg.add_stmt(arena, block, second);
    cfg.set_starting_stmt(starting);
    (cfg, block, starting)
}

mod stmt_block_stamping {
    use super::*;

    #[test]
    fn constructor_binds_the_provided_cfg() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let mut bb = BasicBlock::new();
        bb.id = 7;
        let id = cfg.add_block(&mut arena, bb);
        assert_eq!(cfg.block(id).id, 7);
        assert_eq!(cfg.block(id).get_cfg(), Some(cfg.id));
        assert_eq!(cfg.block(id).cfg, Some(cfg.id));
    }

    #[test]
    fn stmt_added_to_a_block_appends_itself_and_is_stamped() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let a = ret(&mut arena);
        let b = ret(&mut arena);
        cfg.add_stmt(&mut arena, bb, a);
        cfg.add_stmt(&mut arena, bb, b);
        assert_eq!(cfg.block(bb).stmts, vec![a, b]);
        assert_eq!(arena.stmt(a).common.block(), Some(bb));
        assert_eq!(arena.stmt(b).common.block(), Some(bb));
    }

    #[test]
    fn add_stmt_moves_a_stmt_from_its_previous_block_without_duplicating_it() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let first = cfg.add_block(&mut arena, BasicBlock::new());
        let second = cfg.add_block(&mut arena, BasicBlock::new());
        let stmt = ret(&mut arena);
        cfg.add_stmt(&mut arena, first, stmt);

        cfg.add_stmt(&mut arena, second, stmt);
        assert!(!cfg.block(first).stmts.contains(&stmt));
        assert_eq!(cfg.block(second).stmts, vec![stmt]);
        assert_eq!(arena.stmt(stmt).common.block(), Some(second));

        cfg.add_stmt(&mut arena, second, stmt);
        assert_eq!(cfg.block(second).stmts, vec![stmt]);
    }

    #[test]
    fn add_tail_repositions_an_already_owned_stmt_instead_of_duplicating_it() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let first = ret(&mut arena);
        let second = ret(&mut arena);
        cfg.add_stmt(&mut arena, bb, first);
        cfg.add_stmt(&mut arena, bb, second);

        cfg.add_tail(&mut arena, bb, &[first]);
        assert_eq!(cfg.block(bb).stmts, vec![second, first]);
    }

    #[test]
    fn insert_before_repositions_an_already_owned_stmt() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let first = ret(&mut arena);
        let second = ret(&mut arena);
        let third = ret(&mut arena);
        cfg.add_stmt(&mut arena, bb, first);
        cfg.add_stmt(&mut arena, bb, second);
        cfg.add_stmt(&mut arena, bb, third);

        cfg.insert_before(&mut arena, &[third], first);
        assert_eq!(cfg.block(bb).stmts, vec![third, first, second]);
    }

    #[test]
    fn add_stmt_stamps_the_owning_block() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let stmt = ret(&mut arena);
        assert_eq!(arena.stmt(stmt).common.block(), None);
        cfg.add_stmt(&mut arena, bb, stmt);
        assert_eq!(arena.stmt(stmt).common.block(), Some(bb));
    }

    #[test]
    fn add_head_stamps_single_stmt_and_stmt_array() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let a = ret(&mut arena);
        let b = ret(&mut arena);
        let c = ret(&mut arena);
        cfg.add_head(&mut arena, bb, &[a]);
        cfg.add_head(&mut arena, bb, &[b, c]);
        assert!(arena.stmt(a).common.block() == Some(bb));
        assert!(arena.stmt(b).common.block() == Some(bb));
        assert!(arena.stmt(c).common.block() == Some(bb));
        assert_eq!(cfg.block(bb).stmts, vec![b, c, a]);
    }

    #[test]
    fn add_tail_stamps_single_stmt_and_stmt_array() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let a = ret(&mut arena);
        let b = ret(&mut arena);
        cfg.add_tail(&mut arena, bb, &[a]);
        cfg.add_tail(&mut arena, bb, &[b]);
        assert_eq!(arena.stmt(a).common.block(), Some(bb));
        assert_eq!(arena.stmt(b).common.block(), Some(bb));
        assert_eq!(cfg.block(bb).stmts, vec![a, b]);
    }

    #[test]
    fn insert_after_and_insert_before_stamp_the_inserted_stmts() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let anchor = ret(&mut arena);
        let after = ret(&mut arena);
        let before1 = ret(&mut arena);
        let before2 = ret(&mut arena);
        cfg.add_stmt(&mut arena, bb, anchor);

        assert_eq!(cfg.insert_after(&mut arena, &[after], anchor), 1);
        assert_eq!(cfg.insert_before(&mut arena, &[before1, before2], anchor), 2);

        assert_eq!(arena.stmt(after).common.block(), Some(bb));
        assert_eq!(arena.stmt(before1).common.block(), Some(bb));
        assert_eq!(arena.stmt(before2).common.block(), Some(bb));
        assert_eq!(cfg.block(bb).stmts, vec![before1, before2, anchor, after]);
    }

    #[test]
    fn remove_remove_head_remove_tail_keep_the_stale_owning_block() {
        let mut arena = IrArena::new();
        let mut cfg = Cfg::new();
        let bb = cfg.add_block(&mut arena, BasicBlock::new());
        let a = ret(&mut arena);
        let b = ret(&mut arena);
        let c = ret(&mut arena);
        cfg.add_tail(&mut arena, bb, &[a, b, c]);

        cfg.remove(&mut arena, b);
        assert_eq!(arena.stmt(b).common.block(), Some(bb));

        cfg.remove_head(bb);
        assert_eq!(arena.stmt(a).common.block(), Some(bb));

        cfg.remove_tail(bb);
        assert_eq!(arena.stmt(c).common.block(), Some(bb));

        assert!(cfg.block(bb).stmts.is_empty());
    }
}

mod cfg_derives_membership_from_stmt_block {
    use super::*;

    #[test]
    fn get_starting_block_returns_the_block_stamped_on_the_starting_stmt() {
        let mut arena = IrArena::new();
        let (cfg, block, _starting) = build_cfg(&mut arena);
        assert_eq!(cfg.get_starting_block(&arena), Some(block));
    }

    #[test]
    fn insert_before_and_insert_after_locate_the_block_via_stmt_block() {
        let mut arena = IrArena::new();
        let (mut cfg, block, starting) = build_cfg(&mut arena);
        let second = cfg.block(block).stmts[1];
        let before = ret(&mut arena);
        let after = ret(&mut arena);

        assert_eq!(cfg.insert_before(&mut arena, &[before], starting), 1);
        assert_eq!(cfg.insert_after(&mut arena, &[after], starting), 1);
        assert_eq!(arena.stmt(before).common.block(), arena.stmt(starting).common.block());
        assert_eq!(arena.stmt(after).common.block(), arena.stmt(starting).common.block());
        assert_eq!(cfg.block(block).stmts, vec![before, starting, after, second]);
    }

    #[test]
    fn insert_after_returns_zero_for_an_orphan_stmt() {
        let mut arena = IrArena::new();
        let (mut cfg, _block, _starting) = build_cfg(&mut arena);
        let orphan = ret(&mut arena);
        let point = ret(&mut arena);
        assert_eq!(cfg.insert_after(&mut arena, &[orphan], point), 0);
        assert_eq!(arena.stmt(orphan).common.block(), None);
    }

    #[test]
    fn remove_keeps_the_stale_stmt_block_through_cfg_remove() {
        let mut arena = IrArena::new();
        let (mut cfg, block, starting) = build_cfg(&mut arena);
        let target = cfg.block(block).stmts[1];
        cfg.remove(&mut arena, target);
        assert_eq!(arena.stmt(target).common.block(), Some(block));
        assert!(!cfg.block(block).stmts.contains(&target));
        assert_eq!(cfg.get_starting_block(&arena), Some(block));
        assert_eq!(arena.stmt(starting).common.block(), Some(block));
    }
}

mod cfg_owns_block_cfg_and_stmt_cfg_is_derived {
    use super::*;

    #[test]
    fn add_block_binds_the_block_to_the_cfg() {
        let mut arena = IrArena::new();
        let (cfg, block, _starting) = build_cfg(&mut arena);
        assert_eq!(cfg.block(block).get_cfg(), Some(cfg.id));
        assert_eq!(cfg.block(block).cfg, Some(cfg.id));
    }

    #[test]
    fn stmt_cfg_is_derived_through_stmt_block_and_block_cfg() {
        let mut arena = IrArena::new();
        let (cfg, _block, starting) = build_cfg(&mut arena);
        assert_eq!(cfg.stmt_cfg(&arena, starting), Some(cfg.id));
    }

    #[test]
    fn a_legacy_stmt_without_block_has_no_cfg_until_inserted() {
        let mut arena = IrArena::new();
        let (mut cfg, block, starting) = build_cfg(&mut arena);
        let stmt = ret(&mut arena);
        assert_eq!(cfg.stmt_cfg(&arena, stmt), None);

        assert_eq!(cfg.insert_after(&mut arena, &[stmt], starting), 1);
        assert_eq!(cfg.stmt_cfg(&arena, stmt), Some(cfg.id));
        assert_eq!(arena.stmt(stmt).common.block(), Some(block));
    }

    #[test]
    fn removing_a_stmt_keeps_its_stale_block_and_derived_cfg() {
        let mut arena = IrArena::new();
        let (mut cfg, block, _starting) = build_cfg(&mut arena);
        let removed = ret(&mut arena);
        cfg.add_stmt(&mut arena, block, removed);
        assert_eq!(cfg.stmt_cfg(&arena, removed), Some(cfg.id));

        cfg.remove(&mut arena, removed);
        assert_eq!(arena.stmt(removed).common.block(), Some(block));
        assert_eq!(cfg.stmt_cfg(&arena, removed), Some(cfg.id));
        assert!(!cfg.block(block).stmts.contains(&removed));
    }

    #[test]
    fn get_stmt_to_block_rebuilds_a_fresh_map_and_reflects_the_current_structure() {
        let mut arena = IrArena::new();
        let (mut cfg, block, starting) = build_cfg(&mut arena);
        let mut first = cfg.get_stmt_to_block();
        let second = cfg.get_stmt_to_block();
        assert_eq!(first, second);
        assert_eq!(first.get(&starting), Some(&block));

        // Mutating the returned map must not touch the CFG: each call builds a fresh map.
        first.clear();
        assert_eq!(cfg.get_stmt_to_block(), second);

        let inserted = ret(&mut arena);
        cfg.insert_after(&mut arena, &[inserted], starting);
        let current = cfg.get_stmt_to_block();
        assert!(current.contains_key(&inserted));
        assert_eq!(current.get(&inserted), Some(&block));
    }

    #[test]
    fn set_blocks_binds_blocks_to_the_cfg_and_preserves_stmt_ownership() {
        let mut arena = IrArena::new();
        let (mut cfg, block, starting) = build_cfg(&mut arena);
        let mut replacement = BasicBlock::new();
        replacement.add_stmt(starting);
        assert_eq!(arena.stmt(starting).common.block(), Some(block));

        cfg.set_blocks(&mut arena, vec![replacement]);
        assert_eq!(arena.stmt(starting).common.block(), Some(block));
        assert_eq!(cfg.block(block).cfg, Some(cfg.id));
        assert_eq!(cfg.stmt_cfg(&arena, starting), Some(cfg.id));
        assert_eq!(cfg.get_stmts(), vec![starting]);
    }

    #[test]
    fn deprecated_set_cfg_forwards_to_an_unbound_owning_block() {
        let mut arena = IrArena::new();
        let (mut cfg, block, starting) = build_cfg(&mut arena);
        // A legacy block owns statements but has not been bound to a CFG yet.
        cfg.block_mut(block).cfg = None;
        assert_eq!(cfg.stmt_cfg(&arena, starting), None);

        let bound = cfg.set_stmt_cfg(&mut arena, starting);
        assert_eq!(bound, block);
        assert_eq!(cfg.block(block).cfg, Some(cfg.id));
        assert_eq!(cfg.stmt_cfg(&arena, starting), Some(cfg.id));
    }
}
