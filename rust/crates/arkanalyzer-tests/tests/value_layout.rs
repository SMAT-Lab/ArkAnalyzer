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

use arkanalyzer_core::base::ids::{BlockId, ClassId, FieldId, FileId, MethodId, NamespaceId, StmtId, TypeId, ValueId};
use arkanalyzer_core::base::ir::{BinopExprData, FieldRefData, InvokeExprData, LocalData, SharedStr, Stmt, StmtCommon, StmtKind, ValueData};
use arkanalyzer_core::graph::cfg::{BasicBlock, Cfg, EdgeList};

#[test]
fn typed_ids_stay_four_bytes() {
    assert_eq!(std::mem::size_of::<ValueId>(), 4);
    assert_eq!(std::mem::size_of::<Option<ValueId>>(), 4);
    assert_eq!(std::mem::size_of::<StmtId>(), 4);
    assert_eq!(std::mem::size_of::<Option<StmtId>>(), 4);
    assert_eq!(std::mem::size_of::<BlockId>(), 4);
    assert_eq!(std::mem::size_of::<Option<BlockId>>(), 4);
    assert_eq!(std::mem::size_of::<TypeId>(), 4);
    assert_eq!(std::mem::size_of::<Option<TypeId>>(), 4);
    assert_eq!(std::mem::size_of::<FileId>(), 4);
    assert_eq!(std::mem::size_of::<ClassId>(), 4);
    assert_eq!(std::mem::size_of::<FieldId>(), 4);
    assert_eq!(std::mem::size_of::<NamespaceId>(), 4);
    assert_eq!(std::mem::size_of::<MethodId>(), 4);
}

#[test]
fn invoke_payloads_stay_off_the_value_enum() {
    // ValueData is 16: every payload is at most 12 B and the enum tag takes the last word.
    // LocalData packs its declaring stmt and const flag into one word, FieldRefData packs
    // the formal/temp signature ids and the dynamic flag, and binary expressions hang
    // their 16 B payload off the enum behind a Box.
    assert_eq!(std::mem::size_of::<SharedStr>(), 8, "SharedStr must stay a single thin Arc pointer");
    assert_eq!(std::mem::size_of::<ValueData>(), 16, "ValueData grew: payloads must stay at most 12 B");
    assert_eq!(std::mem::size_of::<LocalData>(), 12, "LocalData grew: declaring stmt and const flag share one word");
    assert_eq!(std::mem::size_of::<FieldRefData>(), 8, "FieldRefData grew: signature ids and the dynamic flag share one word");
    assert_eq!(std::mem::size_of::<BinopExprData>(), 16, "BinopExprData grew: binary expressions are boxed in ValueData");
    assert_eq!(std::mem::size_of::<arkanalyzer_core::base::operators::UnaryOperator>(), 1, "UnaryOperator must stay #[repr(u8)]");
    assert!(
        std::mem::size_of::<InvokeExprData>() <= 72,
        "InvokeExprData must keep the cached signature behind the shared intern table"
    );
    assert!(
        std::mem::size_of::<arkanalyzer_core::model::ark_body::ArkBody>() <= 64,
        "ArkBody must keep its cold maps and compact locals off the inline slot"
    );
}

#[test]
fn hot_model_slots_stay_trimmed() {
    // memory-practices: lock the boxing gains so padding cannot creep back.
    assert!(std::mem::size_of::<arkanalyzer_core::model::ark_method::ArkMethod>() < 624, "ArkMethod grew");
    assert!(std::mem::size_of::<arkanalyzer_core::model::ark_class::ArkClass>() < 472, "ArkClass grew");
    assert!(std::mem::size_of::<arkanalyzer_core::graph::cfg::Cfg>() < 360, "Cfg grew");
}

#[test]
fn stmt_block_stamp_does_not_grow_the_statement() {
    assert_eq!(std::mem::size_of::<Option<BlockId>>(), 4, "Stmt.block must fit the four-byte id niche");
    assert_eq!(
        std::mem::size_of::<StmtCommon>(),
        12,
        "StmtCommon is a packed origin position (8 B) plus one 4 B word holding the block stamp and the presence flag",
    );
    assert_eq!(
        std::mem::size_of::<StmtKind>(),
        12,
        "StmtKind payloads fit 8 B and stay 4-byte aligned: Dummy markers and alias define payloads live in IrArena",
    );
    assert_eq!(
        std::mem::size_of::<Stmt>(),
        24,
        "Stmt is a 12 B common header plus a 12 B kind; operand positions and side payloads live in IrArena"
    );
    assert_eq!(
        std::mem::size_of::<BasicBlock>(),
        64,
        "BasicBlock shrank to 64 B once block.stmts became a 16 B handle and exceptional edges moved behind one box"
    );
    assert_eq!(std::mem::size_of::<Cfg>(), 112, "Cfg shrank once block_order became an identity-length + optional list");
}

#[test]
fn compact_edge_lists_keep_the_block_small() {
    assert_eq!(std::mem::size_of::<EdgeList>(), 16, "EdgeList must keep empty and single edges inline");
    assert_eq!(std::mem::size_of::<Option<EdgeList>>(), 16, "Option<EdgeList> must not grow past the inline slot");
    assert_eq!(std::mem::size_of::<BasicBlock>(), 64, "BasicBlock grew past its compact-edge budget");
}
