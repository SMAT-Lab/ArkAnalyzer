use arkanalyzer_core::graph::cfg::BasicBlock;

fn block(id: i32) -> BasicBlock {
    let mut block = BasicBlock::new();
    block.id = id;
    block
}

#[test]
fn starts_empty_with_default_id() {
    let block = BasicBlock::new();
    assert_eq!(block.id, -1);
    assert!(block.stmts.is_empty());
    assert!(block.predecessor_blocks.is_empty());
    assert!(block.successor_blocks.is_empty());
    assert!(block.exceptional_predecessor_blocks.is_none());
    assert!(block.exceptional_successor_blocks.is_none());
}

#[test]
fn appends_and_prepends_statements() {
    let mut block = BasicBlock::new();
    block.add_stmt(1);
    block.add_stmt(2);
    block.add_head(&[3, 4]);
    block.add_tail(&[5]);
    assert_eq!(block.stmts, vec![3, 4, 1, 2, 5]);
    assert_eq!(block.get_head(), Some(3));
    assert_eq!(block.get_tail(), Some(5));
}

#[test]
fn inserts_around_a_known_statement() {
    let mut block = BasicBlock::new();
    block.add_stmt(1);
    block.add_stmt(2);
    assert_eq!(block.insert_after(&[3], 1), 1);
    assert_eq!(block.stmts, vec![1, 3, 2]);
    assert_eq!(block.insert_after(&[4, 5], 1), 2);
    assert_eq!(block.stmts, vec![1, 4, 5, 3, 2]);
    assert_eq!(block.insert_before(&[6], 2), 1);
    assert_eq!(block.stmts, vec![1, 4, 5, 3, 6, 2]);
    assert_eq!(block.insert_after(&[7], 99), 0);
    assert_eq!(block.insert_before(&[7], 99), 0);
}

#[test]
fn removes_statements_by_id_or_boundary() {
    let mut block = BasicBlock::new();
    block.add_stmt(1);
    block.add_stmt(2);
    block.add_stmt(3);
    block.remove(2);
    assert_eq!(block.stmts, vec![1, 3]);
    block.remove(99);
    assert_eq!(block.stmts, vec![1, 3]);
    block.remove_head();
    assert_eq!(block.stmts, vec![3]);
    block.remove_tail();
    assert!(block.stmts.is_empty());
}

#[test]
fn predecessor_and_successor_lists_preserve_order() {
    let mut block = block(1);
    block.add_predecessor_block(2);
    block.add_predecessor_block(3);
    block.add_successor_block(4);
    block.add_successor_block(5);
    assert_eq!(block.predecessor_blocks, vec![2, 3]);
    assert_eq!(block.successor_blocks, vec![4, 5]);
    assert!(block.remove_predecessor_block(2));
    assert!(!block.remove_predecessor_block(2));
    assert!(block.remove_successor_block(5));
    assert!(!block.remove_successor_block(5));
    assert_eq!(block.predecessor_blocks, vec![3]);
    assert_eq!(block.successor_blocks, vec![4]);
}

#[test]
fn exceptional_lists_are_created_lazily_and_preserve_order() {
    let mut block = block(1);
    block.add_exceptional_predecessor_block(2);
    block.add_exceptional_predecessor_block(3);
    block.add_exceptional_successor_block(4);
    block.add_exceptional_successor_block(5);
    assert_eq!(block.exceptional_predecessor_blocks.as_deref(), Some(&vec![2, 3]));
    assert_eq!(block.exceptional_successor_blocks.as_deref(), Some(&vec![4, 5]));
}

#[test]
fn replaces_predecessor_and_successor_by_index() {
    let mut block = block(1);
    block.add_predecessor_block(2);
    block.add_successor_block(3);
    assert!(block.set_predecessor_block(0, 4));
    assert!(!block.set_predecessor_block(5, 4));
    assert_eq!(block.predecessor_blocks, vec![4]);
    assert!(block.set_successor_block(0, 5));
    assert!(!block.set_successor_block(5, 5));
    assert_eq!(block.successor_blocks, vec![5]);
}
