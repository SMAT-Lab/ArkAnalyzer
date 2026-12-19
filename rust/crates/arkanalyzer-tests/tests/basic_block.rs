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

use arkanalyzer_core::base::ids::{BlockId, StmtId};
use arkanalyzer_core::graph::cfg::BasicBlock;

fn block(id: i32) -> BasicBlock {
    let mut block = BasicBlock::new();
    block.id = id;
    block
}

fn stmt(id: u32) -> StmtId {
    StmtId::from(id)
}

fn block_id(id: u32) -> BlockId {
    BlockId::from(id)
}

#[test]
fn starts_empty_with_default_id() {
    let block = BasicBlock::new();
    assert_eq!(block.id, -1);
    assert!(block.stmts.is_empty());
    assert!(block.predecessor_blocks.is_empty());
    assert!(block.successor_blocks.is_empty());
    assert!(block.exceptional_predecessor_blocks().is_none());
    assert!(block.exceptional_successor_blocks().is_none());
}

#[test]
fn appends_and_prepends_statements() {
    let mut block = BasicBlock::new();
    block.add_stmt(stmt(1));
    block.add_stmt(stmt(2));
    block.add_head(&[stmt(3), stmt(4)]);
    block.add_tail(&[stmt(5)]);
    assert_eq!(block.stmts, vec![stmt(3), stmt(4), stmt(1), stmt(2), stmt(5)]);
    assert_eq!(block.get_head(), Some(stmt(3)));
    assert_eq!(block.get_tail(), Some(stmt(5)));
}

#[test]
fn inserts_around_a_known_statement() {
    let mut block = BasicBlock::new();
    block.add_stmt(stmt(1));
    block.add_stmt(stmt(2));
    assert_eq!(block.insert_after(&[stmt(3)], stmt(1)), 1);
    assert_eq!(block.stmts, vec![stmt(1), stmt(3), stmt(2)]);
    assert_eq!(block.insert_after(&[stmt(4), stmt(5)], stmt(1)), 2);
    assert_eq!(block.stmts, vec![stmt(1), stmt(4), stmt(5), stmt(3), stmt(2)]);
    assert_eq!(block.insert_before(&[stmt(6)], stmt(2)), 1);
    assert_eq!(block.stmts, vec![stmt(1), stmt(4), stmt(5), stmt(3), stmt(6), stmt(2)]);
    assert_eq!(block.insert_after(&[stmt(7)], stmt(99)), 0);
    assert_eq!(block.insert_before(&[stmt(7)], stmt(99)), 0);
}

#[test]
fn removes_statements_by_id_or_boundary() {
    let mut block = BasicBlock::new();
    block.add_stmt(stmt(1));
    block.add_stmt(stmt(2));
    block.add_stmt(stmt(3));
    block.remove(stmt(2));
    assert_eq!(block.stmts, vec![stmt(1), stmt(3)]);
    block.remove(stmt(99));
    assert_eq!(block.stmts, vec![stmt(1), stmt(3)]);
    block.remove_head();
    assert_eq!(block.stmts, vec![stmt(3)]);
    block.remove_tail();
    assert!(block.stmts.is_empty());
}

#[test]
fn predecessor_and_successor_lists_preserve_order() {
    let mut block = block(1);
    block.add_predecessor_block(block_id(2));
    block.add_predecessor_block(block_id(3));
    block.add_successor_block(block_id(4));
    block.add_successor_block(block_id(5));
    assert_eq!(block.predecessor_blocks.as_slice(), &[block_id(2), block_id(3)]);
    assert_eq!(block.successor_blocks.as_slice(), &[block_id(4), block_id(5)]);
    assert!(block.remove_predecessor_block(block_id(2)));
    assert!(!block.remove_predecessor_block(block_id(2)));
    assert!(block.remove_successor_block(block_id(5)));
    assert!(!block.remove_successor_block(block_id(5)));
    assert_eq!(block.predecessor_blocks.as_slice(), &[block_id(3)]);
    assert_eq!(block.successor_blocks.as_slice(), &[block_id(4)]);
}

#[test]
fn exceptional_lists_are_created_lazily_and_preserve_order() {
    let mut block = block(1);
    block.add_exceptional_predecessor_block(block_id(2));
    block.add_exceptional_predecessor_block(block_id(3));
    block.add_exceptional_successor_block(block_id(4));
    block.add_exceptional_successor_block(block_id(5));
    assert_eq!(block.exceptional_predecessor_blocks(), Some(&vec![block_id(2), block_id(3)]));
    assert_eq!(block.exceptional_successor_blocks(), Some(&vec![block_id(4), block_id(5)]));
}

#[test]
fn replaces_predecessor_and_successor_by_index() {
    let mut block = block(1);
    block.add_predecessor_block(block_id(2));
    block.add_successor_block(block_id(3));
    assert!(block.set_predecessor_block(0, block_id(4)));
    assert!(!block.set_predecessor_block(5, block_id(4)));
    assert_eq!(block.predecessor_blocks.as_slice(), &[block_id(4)]);
    assert!(block.set_successor_block(0, block_id(5)));
    assert!(!block.set_successor_block(5, block_id(5)));
    assert_eq!(block.successor_blocks.as_slice(), &[block_id(5)]);
}
