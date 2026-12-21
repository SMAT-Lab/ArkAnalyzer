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

//! Rust port of mainline `tests/unit/high-performance/OperandPositionsPool.test.ts` (11 tests)
//! and `OriginInvokePackedPosition.test.ts` (18 tests), plus arena-level coverage for operand
//! lookup, statement cloning and invoke spans attached to statements.
//!
//! The mainline model stores `operandPositionsPacked` on every `Stmt` and a body-level
//! `Int32Array` pool. In this arena model the packed records live in one arena-wide compressed
//! `IrArena::operand_positions` byte pool and `IrArena::stmt_operand_entries` packs each
//! statement's byte offset and word count; invoke spans live in `IrArena::invoke_position_index`.

use arkanalyzer_core::base::ir::operands as ir_utils;
use arkanalyzer_core::base::ir::{FieldRefData, InvokeExprData, IrArena, SharedStr, StmtId, StmtKind, ValueData, ValueId};
use arkanalyzer_core::base::position::{FullPosition, LineColPosition};
use arkanalyzer_core::graph::cfg::{BasicBlock, Cfg};
use arkanalyzer_core::model::ark_body::{ArkBody, LocalMap};

fn position(line: u32, col: u32) -> FullPosition {
    FullPosition::new(line, col, line, col + 1)
}

fn create_body<I: Copy + Into<Option<FullPosition>>>(arena: &mut IrArena, operand_positions: &[&[I]]) -> (Cfg, Vec<StmtId>, ArkBody) {
    let mut cfg = Cfg::new();
    let block = cfg.add_block(arena, BasicBlock::new());
    let mut stmts = Vec::new();
    for (index, positions) in operand_positions.iter().enumerate() {
        let left = arena.add_named_local(&format!("l{index}"), 0);
        let right = arena.add_named_local(&format!("r{index}"), 0);
        let stmt = arena.add_stmt(StmtKind::Assign { left, right });
        let optional: Vec<Option<FullPosition>> = positions.iter().map(|position| (*position).into()).collect();
        arena.set_stmt_operand_original_positions_optional(stmt, &optional);
        cfg.add_stmt(arena, block, stmt);
        stmts.push(stmt);
    }
    cfg.set_starting_stmt(stmts[0]);
    let body = ArkBody::new(LocalMap::new(), 0);
    (cfg, stmts, body)
}

fn positioned_body<I: Copy + Into<Option<FullPosition>>>(arena: &mut IrArena, operand_positions: &[&[I]]) -> (Vec<StmtId>, ArkBody) {
    let (_cfg, stmts, body) = create_body(arena, operand_positions);
    (stmts, body)
}

fn static_invoke(arena: &mut IrArena) -> ValueId {
    let args = arena.intern_invoke_args(&[]);
    arena.add_value(ValueData::StaticInvokeExpr {
        invoke: Box::new(InvokeExprData {
            signature: None,
            method_sig_id: -1,
            temp_method_sig_id: None,
            method_name: None,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        }),
    })
}

mod operand_positions_pool {
    use super::*;

    #[test]
    fn stores_three_position_statements_and_reads_coordinates_back() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);

        assert_eq!(arena.operand_positions[0], 0, "pool slot 0 stays reserved");
        let first_offset = arena.operand_positions_offset(stmts[0]);
        assert!(first_offset > 0);
        assert_eq!(arena.get_operand_positions_packed_word_count(stmts[0]), 6);
        assert_eq!(
            arena.get_operand_original_position_packed(stmts[0], 0),
            Some([positions[0].get_first_packed(), positions[0].get_last_packed()])
        );

        for &stmt in &stmts {
            assert!(arena.operand_positions_offset(stmt) > 0);
            assert_eq!(arena.get_operand_positions_packed_word_count(stmt), 6);
            let read = arena.get_operand_original_positions(stmt).unwrap();
            assert_eq!(read.len(), 3);
            assert_eq!(read[0].get_first_line(), 1);
            assert_eq!(read[1].get_first_col(), 3);
            assert_eq!(read[2].get_last_col(), 6);
            assert_eq!(arena.get_operand_original_position(stmt, 0).unwrap().get_first_line(), 1);
            assert_eq!(arena.get_operand_original_position(stmt, 2).unwrap().get_first_col(), 5);
            assert_eq!(arena.get_operand_original_position(stmt, 3), None);
        }
    }

    #[test]
    fn overwriting_one_statements_record_leaves_siblings_untouched() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let old_offset = arena.operand_positions_offset(stmts[0]);

        let mut packed = arena.copy_operand_positions_packed(stmts[0]).unwrap();
        packed.push(7);
        assert_eq!(packed.len(), 7);
        arena.set_stmt_operand_original_positions_packed(stmts[0], packed);

        assert_ne!(arena.operand_positions_offset(stmts[0]), old_offset);
        assert_eq!(arena.copy_operand_positions_packed(stmts[0]).unwrap().len(), 7);
        assert_eq!(arena.get_operand_original_positions(stmts[0]).unwrap().len(), 3);
        assert_eq!(arena.get_operand_original_positions(stmts[1]).unwrap().len(), 3);
        assert_eq!(arena.get_operand_original_positions(stmts[2]).unwrap().len(), 3);
        assert_eq!(arena.get_operand_original_positions(stmts[1]).unwrap()[2].get_last_col(), 6);
    }

    #[test]
    fn does_not_rewrite_records_when_adjust_is_a_no_op() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let old_value = arena.add_named_local("a", 0);
        let new_value = arena.add_named_local("b", 0);
        let stmt = stmts[0];
        let offset = arena.operand_positions_offset(stmt);
        assert!(offset > 0);

        ir_utils::adjust_operand_original_positions(&mut arena, stmt, old_value, new_value);

        assert_eq!(arena.operand_positions_offset(stmt), offset);
        assert_eq!(arena.get_operand_original_positions(stmt).unwrap().len(), 3);
    }

    #[test]
    fn copies_packed_words_without_mutating_the_record() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let offset = arena.operand_positions_offset(stmts[0]);

        let copied = arena.copy_operand_positions_packed(stmts[0]).unwrap();
        assert_eq!(copied.len(), 6);
        assert_eq!(copied[0], positions[0].get_first_packed());
        assert_eq!(arena.operand_positions_offset(stmts[0]), offset);
        assert_eq!(arena.get_operand_positions_packed_word_count(stmts[0]), 6);
    }

    #[test]
    fn represents_missing_positions_as_the_shared_default() {
        let mut arena = IrArena::new();
        let with_missing: [Option<FullPosition>; 3] = [Some(position(1, 1)), None, Some(position(2, 2))];
        let p = with_missing.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);

        assert!(arena.operand_positions_offset(stmts[0]) > 0);
        let read = arena.get_operand_original_positions(stmts[0]).unwrap();
        assert_eq!(read[0].get_first_line(), 1);
        assert_eq!(read[1], FullPosition::DEFAULT);
        assert_eq!(read[1].get_first_line(), -1);
        assert_eq!(read[2].get_first_line(), 2);
    }

    #[test]
    fn decodes_negative_packed_coordinates_without_treating_them_as_holes() {
        let mut arena = IrArena::new();
        let high_line = [FullPosition::new(40000, 2, 40000, 3), position(1, 1), position(2, 2)];
        let p = high_line.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);

        assert!(arena.operand_positions_offset(stmts[0]) > 0);
        assert!(high_line[0].get_first_packed() < 0, "packed 40000-line word has the sign bit set");
        let read = arena.get_operand_original_positions(stmts[0]).unwrap();
        assert_eq!(read[0].get_first_line(), 40000);
        assert_eq!(read[0].get_last_col(), 3);
        assert_eq!(read[1].get_first_line(), 1);
    }

    #[test]
    fn small_bodies_keep_their_positions_readable_without_a_compaction_pass() {
        let mut arena = IrArena::new();
        let single = [position(1, 1)];
        let p = single.as_slice();
        let (_cfg, stmts, mut body) = create_body(&mut arena, &[p]);
        body.clear_all_references();

        assert!(arena.operand_positions_offset(stmts[0]) > 0);
        assert_eq!(arena.get_operand_original_positions(stmts[0]).unwrap().len(), 1);
        assert_eq!(arena.get_operand_positions_packed_word_count(stmts[0]), 2);
    }

    #[test]
    fn splices_a_record_in_place_for_shrink() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let stmt = stmts[0];
        let offset_before = arena.operand_positions_offset(stmt);
        assert!(offset_before > 0);

        assert!(arena.try_splice_operand_positions_packed_in_pool(stmt, 2, 2, 0));

        assert_eq!(arena.operand_positions_offset(stmt), offset_before);
        assert_eq!(arena.get_operand_positions_packed_word_count(stmt), 4);
        let read = arena.get_operand_original_positions(stmt).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read[1].get_first_line(), 3);
        assert_eq!(arena.get_operand_original_positions(stmts[1]).unwrap().len(), 3);
    }

    #[test]
    fn refuses_to_grow_a_record_in_place() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let stmt = stmts[0];

        assert!(!arena.try_splice_operand_positions_packed_in_pool(stmt, 2, 0, 2));
        assert!(arena.operand_positions_offset(stmt) > 0);
        assert_eq!(arena.get_operand_positions_packed_word_count(stmt), 6);
        assert_eq!(arena.get_operand_original_positions(stmt).unwrap().len(), 3);
    }

    #[test]
    fn refuses_in_place_splice_for_a_statement_without_positions() {
        let mut arena = IrArena::new();
        let left = arena.add_named_local("l", 0);
        let right = arena.add_named_local("r", 0);
        let stmt = arena.add_stmt(StmtKind::Assign { left, right });

        assert!(!arena.try_splice_operand_positions_packed_in_pool(stmt, 0, 2, 0));
        assert_eq!(arena.operand_positions_offset(stmt), 0);
        assert_eq!(arena.get_operand_positions_packed_word_count(stmt), -1);
        assert_eq!(arena.get_operand_original_positions(stmt), None);
    }

    #[test]
    fn growing_an_adjusted_record_keeps_its_positions_consistent() {
        let mut arena = IrArena::new();
        let base = arena.add_named_local("base", 0);
        let field = FieldRefData::new(-1, None, None);
        let instance_ref = arena.add_value(ValueData::InstanceFieldRef { field: field.clone(), base });
        let static_ref = arena.add_value(ValueData::StaticFieldRef { field });
        let positions = [position(1, 1), position(2, 3)];
        let mut cfg = Cfg::new();
        let block = cfg.add_block(&mut arena, BasicBlock::new());
        let mut stmts = Vec::new();
        for i in 0..3 {
            let left = arena.add_named_local(&format!("l{i}"), 0);
            let stmt = arena.add_stmt(StmtKind::Assign { left, right: static_ref });
            arena.set_stmt_operand_original_positions(stmt, &positions);
            cfg.add_stmt(&mut arena, block, stmt);
            stmts.push(stmt);
        }
        cfg.set_starting_stmt(stmts[0]);
        let target = stmts[0];
        let offset_before = arena.operand_positions_offset(target);
        assert!(offset_before > 0);

        ir_utils::adjust_operand_original_positions(&mut arena, target, static_ref, instance_ref);

        let offset_after = arena.operand_positions_offset(target);
        assert_ne!(offset_after, offset_before, "growth re-appends a fresh record");
        let read = arena.get_operand_original_positions(target).unwrap();
        assert_eq!(read.len(), 3);
        assert_eq!(read[0].get_first_line(), 1);
        assert_eq!(read[2], FullPosition::DEFAULT);
    }

    #[test]
    fn keeps_a_record_in_place_when_a_value_replacement_shrinks_its_operands() {
        let mut arena = IrArena::new();
        let base = arena.add_named_local("base", 0);
        let field = FieldRefData::new(-1, None, None);
        let instance_ref = arena.add_value(ValueData::InstanceFieldRef { field: field.clone(), base });
        let static_ref = arena.add_value(ValueData::StaticFieldRef { field });
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let mut cfg = Cfg::new();
        let block = cfg.add_block(&mut arena, BasicBlock::new());
        let mut stmts = Vec::new();
        for i in 0..3 {
            let left = arena.add_named_local(&format!("l{i}"), 0);
            let stmt = arena.add_stmt(StmtKind::Assign { left, right: instance_ref });
            arena.set_stmt_operand_original_positions(stmt, &positions);
            cfg.add_stmt(&mut arena, block, stmt);
            stmts.push(stmt);
        }
        cfg.set_starting_stmt(stmts[0]);
        let target = stmts[0];
        let offset_before = arena.operand_positions_offset(target);
        assert!(offset_before > 0);
        assert_eq!(arena.get_operand_positions_packed_word_count(target), 6);

        ir_utils::adjust_operand_original_positions(&mut arena, target, instance_ref, static_ref);

        assert_eq!(arena.operand_positions_offset(target), offset_before);
        assert_eq!(arena.get_operand_positions_packed_word_count(target), 4);
        let read = arena.get_operand_original_positions(target).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read[1].get_first_line(), 2);
    }

    #[test]
    fn finds_operand_positions_by_def_and_use_value() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let (left, right) = match arena.stmt(stmts[0]).kind {
            StmtKind::Assign { left, right } => (left, right),
            _ => unreachable!(),
        };

        assert_eq!(arena.get_operand_original_position_of_operand(stmts[0], left).unwrap().get_first_line(), 1);
        assert_eq!(arena.get_operand_original_position_of_operand(stmts[0], right).unwrap().get_first_line(), 2);
        assert_eq!(arena.get_operand_original_position_of_operand(stmts[0], ValueId::from(9999)), None);
    }

    #[test]
    fn cloning_a_statement_copies_its_record_into_a_fresh_slot() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3), position(3, 5)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p, p]);
        drop(body);
        let source = stmts[0];
        let offset = arena.operand_positions_offset(source);
        assert!(offset > 0);

        let cloned = arena.clone_stmt(source);

        assert_ne!(arena.operand_positions_offset(cloned), offset);
        assert!(arena.operand_positions_offset(cloned) > 0);
        assert_eq!(arena.get_operand_original_positions(cloned).unwrap(), positions.to_vec());
        assert_eq!(arena.operand_positions_offset(source), offset);
        assert!(arena.try_splice_operand_positions_packed_in_pool(cloned, 2, 2, 0));
        assert_eq!(arena.get_operand_positions_packed_word_count(source), 6);
        assert_eq!(arena.get_operand_original_positions(source).unwrap().len(), 3);
    }

    #[test]
    fn growing_the_arena_pool_keeps_earlier_offsets_valid() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3)];
        let mut stmts = Vec::new();
        let mut offsets = Vec::new();
        for index in 0..128u32 {
            let left = arena.add_named_local(&format!("l{index}"), 0);
            let right = arena.add_named_local(&format!("r{index}"), 0);
            let stmt = arena.add_stmt(StmtKind::Assign { left, right });
            arena.set_stmt_operand_original_positions(stmt, &positions);
            offsets.push(arena.operand_positions_offset(stmt));
            stmts.push(stmt);
        }
        for (index, &stmt) in stmts.iter().enumerate() {
            assert_eq!(arena.operand_positions_offset(stmt), offsets[index]);
            assert_eq!(arena.get_operand_original_positions(stmt).unwrap(), positions.to_vec());
        }
    }

    #[test]
    fn clear_detaches_a_statement_without_rewriting_the_pool() {
        let mut arena = IrArena::new();
        let positions = [position(1, 1), position(2, 3)];
        let p = positions.as_slice();
        let (stmts, body) = positioned_body(&mut arena, &[p, p]);
        drop(body);
        let offset = arena.operand_positions_offset(stmts[0]);
        let second_offset = arena.operand_positions_offset(stmts[1]);
        let pool_len = arena.operand_positions.len();
        assert!(offset > 0 && second_offset > offset);

        arena.clear_operand_original_positions(stmts[0]);

        assert_eq!(arena.operand_positions_offset(stmts[0]), 0);
        assert_eq!(arena.get_operand_original_positions(stmts[0]), None);
        assert_eq!(arena.operand_positions.len(), pool_len);
        assert_eq!(arena.operand_positions_offset(stmts[1]), second_offset);
        assert_eq!(arena.get_operand_original_positions(stmts[1]).unwrap(), positions.to_vec());
    }
}

mod stmt_origin_position_packed_storage {
    use super::*;

    #[test]
    fn returns_none_when_no_origin_position_is_set() {
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        assert_eq!(arena.stmt(stmt).get_origin_full_position(), None);
        assert_eq!(arena.stmt(stmt).get_origin_position_info(), LineColPosition::DEFAULT);
    }

    #[test]
    fn round_trips_a_normal_origin_position() {
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        arena.stmt_mut(stmt).set_origin_full_position(FullPosition::new(3, 4, 5, 6));
        let position = arena.stmt(stmt).get_origin_full_position().unwrap();
        assert_eq!(position.get_first_line(), 3);
        assert_eq!(position.get_first_col(), 4);
        assert_eq!(position.get_last_line(), 5);
        assert_eq!(position.get_last_col(), 6);
    }

    #[test]
    fn materializes_default_as_the_shared_default() {
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        arena.stmt_mut(stmt).set_origin_full_position(FullPosition::DEFAULT);
        assert_eq!(arena.stmt(stmt).get_origin_full_position(), Some(FullPosition::DEFAULT));
        assert_eq!(arena.stmt(stmt).get_origin_position_info().get_line_no(), -1);
    }

    #[test]
    fn round_trips_the_maximum_packed_coordinates() {
        const MAX: u32 = 0xffff;
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        arena.stmt_mut(stmt).set_origin_full_position(FullPosition::new(MAX, MAX, MAX, MAX));
        let position = arena.stmt(stmt).get_origin_full_position().unwrap();
        assert_eq!(position.get_first_line(), MAX as i32);
        assert_eq!(position.get_first_col(), MAX as i32);
        assert_eq!(position.get_last_line(), MAX as i32);
        assert_eq!(position.get_last_col(), MAX as i32);
    }

    #[test]
    fn set_origin_position_info_points_first_and_last_at_the_same_coordinate() {
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        arena.stmt_mut(stmt).set_origin_position_info(LineColPosition::new(10, 20));
        let position = arena.stmt(stmt).get_origin_full_position().unwrap();
        assert_eq!(position.get_first_line(), 10);
        assert_eq!(position.get_first_col(), 20);
        assert_eq!(position.get_last_line(), 10);
        assert_eq!(position.get_last_col(), 20);
        assert_eq!(arena.stmt(stmt).get_origin_position_info().get_line_no(), 10);
        assert_eq!(arena.stmt(stmt).get_origin_position_info().get_col_no(), 20);
    }

    #[test]
    fn returns_none_packed_words_when_no_origin_is_set() {
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        assert_eq!(arena.stmt(stmt).get_start_position_packed(), None);
        assert_eq!(arena.stmt(stmt).get_end_position_packed(), None);
    }

    #[test]
    fn set_origin_full_position_packed_matches_set_origin_full_position() {
        let mut arena = IrArena::new();
        let expected = FullPosition::new(21, 22, 23, 24);
        let via_packed = arena.add_stmt(StmtKind::ReturnVoid);
        arena.stmt_mut(via_packed).set_origin_full_position_packed(expected.get_first_packed(), expected.get_last_packed());
        let via_full = arena.add_stmt(StmtKind::ReturnVoid);
        arena.stmt_mut(via_full).set_origin_full_position(expected);
        assert_eq!(arena.stmt(via_packed).get_start_position_packed(), arena.stmt(via_full).get_start_position_packed());
        assert_eq!(arena.stmt(via_packed).get_end_position_packed(), arena.stmt(via_full).get_end_position_packed());
        let position = arena.stmt(via_packed).get_origin_full_position().unwrap();
        assert_eq!(position.get_first_line(), 21);
        assert_eq!(position.get_last_col(), 24);
    }

    #[test]
    fn round_trips_maximum_packed_origin_coordinates() {
        const MAX: u32 = 0xffff;
        let mut arena = IrArena::new();
        let stmt = arena.add_stmt(StmtKind::ReturnVoid);
        let max = FullPosition::new(MAX, MAX, MAX, MAX);
        arena.stmt_mut(stmt).set_origin_full_position_packed(max.get_first_packed(), max.get_last_packed());
        assert_eq!(arena.stmt(stmt).get_start_position_packed(), Some(max.get_first_packed()));
        assert_eq!(arena.stmt(stmt).get_origin_full_position().unwrap().get_last_line(), MAX as i32);
    }
}

mod stmt_operand_position_packed_accessors {
    use super::*;

    #[test]
    fn copy_operand_positions_from_copies_packed_words_into_a_fresh_record() {
        let mut arena = IrArena::new();
        let first = FullPosition::new(1, 2, 3, 4);
        let second = FullPosition::new(5, 6, 7, 8);
        let source = arena.add_stmt(StmtKind::ReturnVoid);
        arena.set_stmt_operand_original_positions(source, &[first, second]);
        let target = arena.add_stmt(StmtKind::ReturnVoid);
        arena.copy_operand_original_positions_from(target, source);

        let expected = vec![first.get_first_packed(), first.get_last_packed(), second.get_first_packed(), second.get_last_packed()];
        assert_eq!(arena.copy_operand_positions_packed(target), Some(expected));
        let source_offset = arena.operand_positions_offset(source);
        let target_offset = arena.operand_positions_offset(target);
        assert!(target_offset > 0);
        assert_ne!(target_offset, source_offset, "target record must be its own pool slice");

        let positions = arena.get_operand_original_positions(target).unwrap();
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0].get_first_line(), 1);
        assert_eq!(positions[0].get_last_col(), 4);
        assert_eq!(positions[1].get_first_line(), 5);
        assert_eq!(positions[1].get_last_col(), 8);
    }

    #[test]
    fn copy_operand_positions_from_copies_an_empty_position_array() {
        let mut arena = IrArena::new();
        let source = arena.add_stmt(StmtKind::ReturnVoid);
        let target = arena.add_stmt(StmtKind::ReturnVoid);
        arena.copy_operand_original_positions_from(target, source);
        assert_eq!(arena.copy_operand_positions_packed(target), Some(Vec::new()));
        assert_eq!(arena.get_operand_original_positions(target), Some(Vec::new()));
    }
}

mod full_position_packed_normalization {
    use super::*;

    #[test]
    fn normalizes_negative_four_tuple_coordinates_to_default_packed_words() {
        let position = FullPosition::from_signed(-2, -2, -2, -2);
        assert_eq!(position.get_first_packed(), 0);
        assert_eq!(position.get_last_packed(), 0);
        assert_eq!(position.get_first_line(), -1);
    }

    #[test]
    fn from_packed_zero_zero_returns_the_default() {
        assert_eq!(FullPosition::from_packed(0, 0), FullPosition::DEFAULT);
        assert_eq!(FullPosition::DEFAULT_PACKED, [0, 0]);
    }
}

mod invoke_expression_position_packed_storage {
    use super::*;

    #[test]
    fn returns_none_when_no_invoke_position_is_set() {
        let mut arena = IrArena::new();
        let invoke = static_invoke(&mut arena);
        assert_eq!(arena.get_invoke_full_position(invoke), None);
        assert_eq!(arena.get_invoke_start_position_packed(invoke), None);
        assert_eq!(arena.get_invoke_end_position_packed(invoke), None);
    }

    #[test]
    fn round_trips_a_normal_invoke_position() {
        let mut arena = IrArena::new();
        let invoke = static_invoke(&mut arena);
        arena.set_invoke_full_position(invoke, FullPosition::new(7, 8, 9, 10));
        let position = arena.get_invoke_full_position(invoke).unwrap();
        assert_eq!(position.get_first_line(), 7);
        assert_eq!(position.get_first_col(), 8);
        assert_eq!(position.get_last_line(), 9);
        assert_eq!(position.get_last_col(), 10);
    }

    #[test]
    fn materializes_default_as_the_shared_default() {
        let mut arena = IrArena::new();
        let invoke = static_invoke(&mut arena);
        arena.set_invoke_full_position(invoke, FullPosition::DEFAULT);
        assert_eq!(arena.get_invoke_full_position(invoke), Some(FullPosition::DEFAULT));
    }

    #[test]
    fn round_trips_the_maximum_packed_invoke_coordinates() {
        const MAX: u32 = 0xffff;
        let mut arena = IrArena::new();
        let invoke = static_invoke(&mut arena);
        arena.set_invoke_full_position(invoke, FullPosition::new(MAX, MAX, MAX, MAX));
        let position = arena.get_invoke_full_position(invoke).unwrap();
        assert_eq!(position.get_first_line(), MAX as i32);
        assert_eq!(position.get_last_col(), MAX as i32);
    }

    #[test]
    fn set_invoke_position_packed_and_packed_getters_round_trip() {
        let mut arena = IrArena::new();
        let invoke = static_invoke(&mut arena);
        let expected = FullPosition::new(11, 12, 13, 14);
        arena.set_invoke_position_packed(invoke, expected.get_first_packed(), expected.get_last_packed());
        assert_eq!(arena.get_invoke_start_position_packed(invoke), Some(expected.get_first_packed()));
        assert_eq!(arena.get_invoke_end_position_packed(invoke), Some(expected.get_last_packed()));
        let position = arena.get_invoke_full_position(invoke).unwrap();
        assert_eq!(position.get_first_line(), 11);
        assert_eq!(position.get_first_col(), 12);
        assert_eq!(position.get_last_line(), 13);
        assert_eq!(position.get_last_col(), 14);
    }

    #[test]
    fn transfer_invoke_position_carries_the_span_without_materializing() {
        let mut arena = IrArena::new();
        let old_invoke = static_invoke(&mut arena);
        let new_invoke = static_invoke(&mut arena);
        let expected = FullPosition::new(15, 16, 17, 18);
        arena.set_invoke_position_packed(old_invoke, expected.get_first_packed(), expected.get_last_packed());

        arena.transfer_invoke_position(old_invoke, new_invoke);

        let position = arena.get_invoke_full_position(new_invoke).unwrap();
        assert_eq!(position.get_first_line(), 15);
        assert_eq!(position.get_last_col(), 18);
        assert_eq!(arena.get_invoke_start_position_packed(new_invoke), Some(expected.get_first_packed()));
    }

    #[test]
    fn finalize_builds_the_compact_index_and_last_write_wins() {
        let mut arena = IrArena::new();
        let first_invoke = static_invoke(&mut arena);
        let middle_invoke = static_invoke(&mut arena);
        let last_invoke = static_invoke(&mut arena);
        let first = FullPosition::new(1, 1, 1, 2);
        let second = FullPosition::new(2, 2, 2, 3);
        let third = FullPosition::new(3, 3, 3, 4);
        arena.set_invoke_full_position(last_invoke, third);
        arena.set_invoke_full_position(first_invoke, first);
        arena.set_invoke_full_position(first_invoke, second);

        arena.finalize_operand_positions();

        assert!(arena.pending_invoke_positions.is_empty());
        assert_eq!(arena.get_invoke_full_position(first_invoke), Some(second));
        assert_eq!(arena.get_invoke_full_position(last_invoke), Some(third));
        assert_eq!(arena.get_invoke_full_position(middle_invoke), None);
        arena.set_invoke_full_position(middle_invoke, first);
        assert_eq!(arena.get_invoke_full_position(middle_invoke), Some(first));
        assert_eq!(arena.get_invoke_full_position(first_invoke), Some(second));
        assert_eq!(arena.get_invoke_full_position(last_invoke), Some(third));
    }

    #[test]
    fn statement_invoke_position_falls_back_to_default_and_reads_assign_right() {
        let mut arena = IrArena::new();
        let invoke = static_invoke(&mut arena);
        let expected = FullPosition::new(30, 31, 32, 33);
        arena.set_invoke_full_position(invoke, expected);
        let invoke_stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: invoke });
        let left = arena.add_named_local("%ret", 0);
        let assign_stmt = arena.add_stmt(StmtKind::Assign { left, right: invoke });
        let plain_stmt = arena.add_stmt(StmtKind::ReturnVoid);

        assert_eq!(arena.get_stmt_invoke_full_position(invoke_stmt), expected);
        assert_eq!(arena.get_stmt_invoke_full_position(assign_stmt), expected);
        assert_eq!(arena.get_stmt_invoke_full_position(plain_stmt), FullPosition::DEFAULT);
    }
}

mod recorded_inference_rewrites {
    use super::*;

    fn empty_field() -> FieldRefData {
        FieldRefData::new(-1, None, None)
    }

    #[test]
    fn instance_field_ref_to_array_ref_inserts_index_position_after_the_base() {
        let mut arena = IrArena::new();
        let left = arena.add_named_local("x", 0);
        let base = arena.add_named_local("arr", 0);
        let mut field = empty_field();
        field.set_dynamic(true);
        let field_value = arena.add_value(ValueData::InstanceFieldRef { base, field });
        let stmt = arena.add_stmt(StmtKind::Assign { left, right: field_value });
        let positions = [position(1, 1), position(2, 2), position(3, 3)];
        arena.set_stmt_operand_original_positions(stmt, &positions);
        let index = arena.add_constant("0", 0);

        ir_utils::rewrite_value_operands(&mut arena, field_value.get() as usize, ValueData::ArrayRef { base, index });
        ir_utils::reconcile_operand_positions(&mut arena);

        assert_eq!(
            arena.get_operand_original_positions(stmt).unwrap(),
            vec![positions[0], positions[1], positions[2], FullPosition::DEFAULT]
        );
    }

    #[test]
    fn instance_invoke_to_static_invoke_drops_the_base_position_and_keeps_the_argument() {
        let mut arena = IrArena::new();
        let left = arena.add_named_local("x", 0);
        let base = arena.add_named_local("util", 0);
        let argument = arena.add_constant("1", 0);
        let args = arena.intern_invoke_args(&[argument]);
        let invoke = InvokeExprData {
            signature: None,
            method_sig_id: -1,
            temp_method_sig_id: None,
            method_name: Some(SharedStr::from("fn")),
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        let call = arena.add_value(ValueData::InstanceInvokeExpr { base, invoke: Box::new(invoke) });
        let stmt = arena.add_stmt(StmtKind::Assign { left, right: call });
        let positions = [position(1, 1), position(2, 2), position(3, 3), position(4, 4)];
        arena.set_stmt_operand_original_positions(stmt, &positions);

        let invoke = InvokeExprData {
            signature: None,
            method_sig_id: -1,
            temp_method_sig_id: None,
            method_name: Some(SharedStr::from("fn")),
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        ir_utils::rewrite_value_operands(&mut arena, call.get() as usize, ValueData::StaticInvokeExpr { invoke: Box::new(invoke) });
        ir_utils::reconcile_operand_positions(&mut arena);

        assert_eq!(
            arena.get_operand_original_positions(stmt).unwrap(),
            vec![positions[0], positions[1], positions[3]],
            "base position is removed and the argument position becomes operand index 2"
        );
    }

    #[test]
    fn static_field_ref_rewrites_drop_the_base_position_for_both_def_and_use() {
        let mut arena = IrArena::new();
        let base = arena.add_named_local("Util", 0);

        let use_left = arena.add_named_local("x", 0);
        let use_field = arena.add_value(ValueData::InstanceFieldRef { base, field: empty_field() });
        let use_stmt = arena.add_stmt(StmtKind::Assign { left: use_left, right: use_field });
        let use_positions = [position(1, 1), position(2, 2), position(3, 3)];
        arena.set_stmt_operand_original_positions(use_stmt, &use_positions);
        ir_utils::rewrite_value_operands(&mut arena, use_field.get() as usize, ValueData::StaticFieldRef { field: empty_field() });

        let def_field = arena.add_value(ValueData::InstanceFieldRef { base, field: empty_field() });
        let value = arena.add_constant("1", 0);
        let def_stmt = arena.add_stmt(StmtKind::Assign { left: def_field, right: value });
        let def_positions = [position(5, 5), position(6, 6), position(7, 7)];
        arena.set_stmt_operand_original_positions(def_stmt, &def_positions);
        ir_utils::rewrite_value_operands(&mut arena, def_field.get() as usize, ValueData::StaticFieldRef { field: empty_field() });

        ir_utils::reconcile_operand_positions(&mut arena);

        assert_eq!(arena.get_operand_original_positions(use_stmt).unwrap(), vec![use_positions[0], use_positions[1]]);
        assert_eq!(arena.get_operand_original_positions(def_stmt).unwrap(), vec![def_positions[0], def_positions[2]]);
    }

    #[test]
    fn reconcile_leaves_unrelated_position_records_untouched() {
        let mut arena = IrArena::new();
        let left = arena.add_named_local("x", 0);
        let base = arena.add_named_local("b", 0);
        let field_value = arena.add_value(ValueData::InstanceFieldRef { base, field: empty_field() });
        let target = arena.add_stmt(StmtKind::Assign { left, right: field_value });
        let target_positions = [position(1, 1), position(2, 2), position(3, 3)];
        arena.set_stmt_operand_original_positions(target, &target_positions);
        let other_left = arena.add_named_local("y", 0);
        let other_right = arena.add_named_local("z", 0);
        let other = arena.add_stmt(StmtKind::Assign { left: other_left, right: other_right });
        let other_positions = [position(8, 8), position(9, 9)];
        arena.set_stmt_operand_original_positions(other, &other_positions);

        ir_utils::rewrite_value_operands(&mut arena, field_value.get() as usize, ValueData::StaticFieldRef { field: empty_field() });
        ir_utils::reconcile_operand_positions(&mut arena);

        assert_eq!(arena.get_operand_original_positions(target).unwrap().len(), 2);
        assert_eq!(arena.get_operand_original_positions(other).unwrap(), other_positions.to_vec());
        let offset = arena.operand_positions_offset(other);
        ir_utils::reconcile_operand_positions(&mut arena);
        assert_eq!(arena.operand_positions_offset(other), offset);
    }
}
