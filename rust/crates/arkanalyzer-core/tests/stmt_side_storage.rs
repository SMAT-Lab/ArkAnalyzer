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
use arkanalyzer_core::base::ir::{AliasTypeDefineData, IrArena, Stmt, StmtCommon, StmtKind};
use arkanalyzer_core::base::position::FullPosition;
use arkanalyzer_core::registry::Registry;

#[test]
fn stmt_layout_is_twenty_four_bytes() {
    assert_eq!(std::mem::size_of::<StmtCommon>(), 12, "StmtCommon packs origin position and block stamp into 12 B");
    assert_eq!(std::mem::size_of::<StmtKind>(), 12, "StmtKind keeps 4-byte alignment with 8 B payloads");
    assert_eq!(std::mem::size_of::<Stmt>(), 24, "Stmt is a 12 B common header plus a 12 B kind");
}

#[test]
fn dummy_marker_round_trips_through_the_arena_string_intern_table() {
    let mut arena = IrArena::new();
    let stmt = arena.add_dummy_stmt("ConditionalOperatorIfTrue0");
    assert!(matches!(arena.stmt(stmt).kind, StmtKind::Dummy { .. }));
    assert_eq!(arena.stmt_dummy_marker(stmt), Some("ConditionalOperatorIfTrue0"));
    let reg = Registry::new();
    assert_eq!(arena.stmt_to_string(&reg, stmt, 0), "ConditionalOperatorIfTrue0");
    let return_void = arena.add_stmt(StmtKind::ReturnVoid);
    assert_eq!(arena.stmt_dummy_marker(return_void), None);
}

#[test]
fn alias_type_define_payload_lives_in_the_arena_side_table() {
    let mut arena = IrArena::new();
    let stmt = arena.add_alias_type_define_stmt(AliasTypeDefineData {
        alias_type_id: 3,
        right_type_id: 4,
        modifiers: 0,
        import_rhs: 0,
    });
    assert!(matches!(arena.stmt(stmt).kind, StmtKind::AliasTypeDefine(_)));
    let data = arena.alias_type_define(stmt).expect("alias data");
    assert_eq!(data.alias_type_id, 3);
    assert_eq!(data.right_type_id, 4);
    arena.alias_type_define_mut(stmt).expect("alias data").right_type_id = 9;
    assert_eq!(arena.alias_type_define(stmt).expect("alias data").right_type_id, 9);
    assert!(arena.stmt_dummy_marker(stmt).is_none());
    let return_void = arena.add_stmt(StmtKind::ReturnVoid);
    assert!(arena.alias_type_define(return_void).is_none());
    assert!(arena.alias_type_define_mut(return_void).is_none());
}

#[test]
fn cloning_an_alias_type_define_statement_gets_its_own_payload() {
    let mut arena = IrArena::new();
    let original = arena.add_alias_type_define_stmt(AliasTypeDefineData {
        alias_type_id: 1,
        right_type_id: 2,
        modifiers: 0,
        import_rhs: 0,
    });
    let cloned = arena.clone_stmt(original);
    arena.alias_type_define_mut(cloned).expect("cloned alias data").right_type_id = 7;
    assert_eq!(arena.alias_type_define(original).expect("alias data").right_type_id, 2);
    assert_eq!(arena.alias_type_define(cloned).expect("alias data").right_type_id, 7);
    let dummy = arena.add_dummy_stmt("ConditionalOperatorEnd0");
    let dummy_clone = arena.clone_stmt(dummy);
    assert_eq!(arena.stmt_dummy_marker(dummy_clone), Some("ConditionalOperatorEnd0"));
}

#[test]
fn stmt_common_packs_origin_presence_and_block_into_one_word() {
    let mut common = StmtCommon::default();
    assert_eq!(common.get_origin_full_position(), None);
    assert_eq!(common.block(), None);
    let origin = FullPosition::new(3, 4, 5, 6);
    common.set_origin_full_position(origin);
    assert_eq!(common.get_origin_full_position(), Some(origin));
    let block = BlockId::new(7).expect("block id");
    common.set_block(Some(block));
    assert_eq!(common.block(), Some(block));
    assert_eq!(common.get_origin_full_position(), Some(origin));
    common.set_origin_full_position(FullPosition::DEFAULT);
    assert_eq!(common.get_origin_full_position(), Some(FullPosition::DEFAULT));
    common.set_block(None);
    assert_eq!(common.block(), None);
    assert_eq!(common.get_origin_full_position(), Some(FullPosition::DEFAULT), "Some(DEFAULT) stays distinct from None");
    common.clear_origin_full_position();
    assert_eq!(common.get_origin_full_position(), None);
    let largest = BlockId::new(0x7fff_fffe).expect("largest representable block id");
    common.set_block(Some(largest));
    assert_eq!(common.block(), Some(largest));
}
