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

use arkanalyzer_core::base::ids::BlockId;
use arkanalyzer_core::graph::cfg::{BasicBlock, EdgeList};

fn id(index: u32) -> BlockId {
    BlockId::from(index)
}

#[test]
fn empty_and_single_edges_stay_inline() {
    let mut edges = EdgeList::new();
    assert!(edges.is_empty());
    assert_eq!(edges.len(), 0);
    assert_eq!(edges, EdgeList::Empty);

    edges.push(id(4));
    assert_eq!(edges.len(), 1);
    assert_eq!(edges, EdgeList::One(id(4)));
    assert_eq!(edges.as_slice(), &[id(4)]);
    assert_eq!(edges[0], id(4));

    edges.clear();
    assert_eq!(edges, EdgeList::Empty);
    assert!(edges.as_slice().is_empty());
}

#[test]
fn pushes_promote_single_to_many_in_order() {
    let mut edges = EdgeList::Empty;
    edges.push(id(3));
    edges.push(id(1));
    assert!(matches!(edges, EdgeList::Many(_)));
    edges.push(id(2));
    assert_eq!(edges.as_slice(), &[id(3), id(1), id(2)]);
    assert_eq!(edges.len(), 3);
}

#[test]
fn inserts_at_head_middle_and_tail() {
    let mut edges = EdgeList::Empty;
    edges.insert(0, id(2));
    assert_eq!(edges, EdgeList::One(id(2)));
    edges.insert(0, id(1));
    assert_eq!(edges.as_slice(), &[id(1), id(2)]);
    edges.insert(2, id(4));
    assert_eq!(edges.as_slice(), &[id(1), id(2), id(4)]);
    edges.insert(2, id(3));
    assert_eq!(edges.as_slice(), &[id(1), id(2), id(3), id(4)]);

    let mut single = EdgeList::One(id(1));
    single.insert(1, id(2));
    assert_eq!(single.as_slice(), &[id(1), id(2)]);
}

#[test]
fn removes_and_pops_demote_back_to_single_and_empty() {
    let mut edges = EdgeList::from(vec![id(1), id(2), id(3)]);
    assert_eq!(edges.remove(1), id(2));
    assert_eq!(edges.as_slice(), &[id(1), id(3)]);
    assert_eq!(edges.remove(0), id(1));
    assert_eq!(edges, EdgeList::One(id(3)));
    assert_eq!(edges.pop(), Some(id(3)));
    assert_eq!(edges, EdgeList::Empty);
    assert_eq!(edges.pop(), None);

    let mut many = EdgeList::from(vec![id(1), id(2)]);
    assert_eq!(many.pop(), Some(id(2)));
    assert_eq!(many, EdgeList::One(id(1)));
}

#[test]
fn retain_keeps_order_and_demotes() {
    let mut edges = EdgeList::from(vec![id(1), id(2), id(3), id(4)]);
    edges.retain(|block| block.get() % 2 == 0);
    assert_eq!(edges.as_slice(), &[id(2), id(4)]);
    edges.retain(|block| *block == id(4));
    assert_eq!(edges, EdgeList::One(id(4)));
    edges.retain(|_| false);
    assert_eq!(edges, EdgeList::Empty);
}

#[test]
fn borrowed_mutable_and_owned_iteration_preserve_order() {
    let mut edges = EdgeList::from(vec![id(1), id(2), id(3)]);
    assert_eq!(edges.iter().copied().collect::<Vec<_>>(), vec![id(1), id(2), id(3)]);
    assert_eq!((&edges).into_iter().copied().collect::<Vec<_>>(), vec![id(1), id(2), id(3)]);
    for block in &mut edges {
        *block = id(block.get() + 10);
    }
    assert_eq!(edges.as_slice(), &[id(11), id(12), id(13)]);
    assert_eq!(edges.iter().rev().copied().collect::<Vec<_>>(), vec![id(13), id(12), id(11)]);
    assert_eq!(edges.clone().into_iter().collect::<Vec<_>>(), vec![id(11), id(12), id(13)]);
    assert_eq!(EdgeList::One(id(5)).into_iter().collect::<Vec<_>>(), vec![id(5)]);
    assert_eq!(EdgeList::Empty.into_iter().count(), 0);
}

#[test]
fn indexing_and_slice_comparisons_work_in_place() {
    let mut edges = EdgeList::from(vec![id(1), id(2)]);
    assert_eq!(edges[0], id(1));
    edges[1] = id(7);
    assert_eq!(edges.as_slice(), &[id(1), id(7)]);
    assert_eq!(edges, vec![id(1), id(7)]);
    assert_eq!(edges, [id(1), id(7)]);
    assert!(edges.contains(&id(7)));
    assert_eq!(edges.first(), Some(&id(1)));
}

#[test]
fn constructors_normalize_empty_and_single_lists() {
    assert_eq!(EdgeList::from(Vec::new()), EdgeList::Empty);
    assert_eq!(EdgeList::from(vec![id(1)]), EdgeList::One(id(1)));
    assert_eq!(EdgeList::from(&[id(1)][..]), EdgeList::One(id(1)));
    assert_eq!(EdgeList::from(id(2)), EdgeList::One(id(2)));
    assert_eq!(EdgeList::from(vec![id(1), id(2)]), EdgeList::Many(Box::new(vec![id(1), id(2)])));
    assert_eq!(EdgeList::from(&[id(1), id(2)][..]), EdgeList::Many(Box::new(vec![id(1), id(2)])));
    assert_eq!(EdgeList::single(id(3)), EdgeList::One(id(3)));
}

#[test]
fn basic_block_edges_mutate_in_order_through_compact_storage() {
    let mut block = BasicBlock::new();
    assert_eq!(block.successor_blocks, EdgeList::Empty);
    block.add_successor_block(id(3));
    block.add_successor_block(id(1));
    block.add_successor_block(id(2));
    assert_eq!(block.successor_blocks.as_slice(), &[id(3), id(1), id(2)]);
    assert!(block.set_successor_block(1, id(9)));
    assert!(!block.set_successor_block(3, id(9)));
    assert!(block.remove_successor_block(id(3)));
    assert!(!block.remove_successor_block(id(3)));
    assert_eq!(block.successor_blocks.as_slice(), &[id(9), id(2)]);

    block.add_predecessor_block(id(4));
    block.add_predecessor_block(id(5));
    assert_eq!(block.predecessor_blocks.as_slice(), &[id(4), id(5)]);
    assert!(block.set_predecessor_block(0, id(6)));
    assert!(!block.set_predecessor_block(2, id(6)));
    assert!(block.remove_predecessor_block(id(5)));
    assert!(!block.remove_predecessor_block(id(5)));
    assert_eq!(block.predecessor_blocks, EdgeList::One(id(6)));
}
