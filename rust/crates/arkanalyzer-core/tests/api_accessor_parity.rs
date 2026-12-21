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
use arkanalyzer_core::base::ids::StmtId;
use arkanalyzer_core::base::ids::TempFieldSigId;
use arkanalyzer_core::base::ids::TypeId;
use arkanalyzer_core::base::ids::ValueId;
use arkanalyzer_core::base::ir::FieldRefData;
use arkanalyzer_core::base::ir::InvokeExprData;
use arkanalyzer_core::base::ir::IrArena;
use arkanalyzer_core::base::ir::LocalData;
use arkanalyzer_core::base::ir::PhiData;
use arkanalyzer_core::base::ir::StmtCommon;
use arkanalyzer_core::base::position::FullPosition;
use arkanalyzer_core::model::ark_class::ArkClass;

#[test]
fn local_data_declaring_stmt_and_const_flag_round_trip() {
    let mut local = LocalData::new(7, 3);
    assert_eq!(local.get_declaring_stmt(), None);
    assert!(!local.get_const_flag());
    let stmt = StmtId::new(41).expect("valid stmt id");
    local.set_declaring_stmt(Some(stmt));
    assert_eq!(local.get_declaring_stmt(), Some(stmt));
    local.set_const_flag(true);
    assert_eq!(local.get_declaring_stmt(), Some(stmt));
    assert!(local.get_const_flag());
    local.set_const_flag(false);
    assert_eq!(local.get_declaring_stmt(), Some(stmt));
    assert!(!local.get_const_flag());
    local.set_declaring_stmt(None);
    assert_eq!(local.get_declaring_stmt(), None);
    assert_eq!(local.name_id, 7);
    assert_eq!(local.type_id, 3);
}

#[test]
fn field_ref_flags_round_trip() {
    let mut field = FieldRefData::new(12, None, Some(TypeId::from(4)));
    assert_eq!(field.get_field_sig_id(), 12);
    assert_eq!(field.temp_sig(), None);
    assert!(!field.is_dynamic());
    assert_eq!(field.instantiated_type(), Some(TypeId::from(4)));
    field.set_dynamic(true);
    assert!(field.is_dynamic());
    assert_eq!(field.get_field_sig_id(), 12);
    let temp = TempFieldSigId::new(9).expect("valid temp field id");
    field.set_temp_sig(Some(temp));
    assert_eq!(field.get_field_sig_id(), -1);
    assert_eq!(field.temp_sig(), Some(temp));
    assert!(field.is_dynamic());
    field.set_field_sig_id(33);
    assert_eq!(field.get_field_sig_id(), 33);
    assert_eq!(field.temp_sig(), None);
    assert!(field.is_dynamic());
}

#[test]
fn stmt_common_origin_and_block_accessors_round_trip() {
    let mut common = StmtCommon::default();
    assert_eq!(common.get_origin_full_position(), None);
    assert_eq!(common.block(), None);
    let origin = FullPosition::new(3, 4, 5, 6);
    common.set_origin_full_position(origin);
    assert_eq!(common.get_origin_full_position(), Some(origin));
    common.clear_origin_full_position();
    assert_eq!(common.get_origin_full_position(), None);
    let block = BlockId::new(2).expect("valid block id");
    common.set_block(Some(block));
    assert_eq!(common.block(), Some(block));
    common.set_block(None);
    assert_eq!(common.block(), None);
}

#[test]
fn invoke_expr_get_args_reads_the_arena_span() {
    let mut arena = IrArena::new();
    let args = [ValueId::from(0u32), ValueId::from(1u32), ValueId::from(2u32)];
    let span = arena.intern_invoke_args(&args);
    let invoke = InvokeExprData {
        signature: None,
        method_sig_id: -1,
        temp_method_sig_id: None,
        method_name: None,
        args: span,
        real_generic_type_ids: None,
        instantiated_type_id: None,
        spread_flags: None,
    };
    assert_eq!(invoke.get_args(&arena), &args);
    let empty = InvokeExprData { args: Default::default(), ..invoke };
    assert!(empty.get_args(&arena).is_empty());
}

#[test]
fn phi_data_getters_expose_the_phi_lists() {
    let block = BlockId::new(0).expect("valid block id");
    let phi = PhiData {
        args: vec![ValueId::from(1u32)],
        arg_to_block: vec![(ValueId::from(1u32), block)],
    };
    assert_eq!(phi.get_args(), &[ValueId::from(1u32)]);
    assert_eq!(phi.get_arg_to_block(), &[(ValueId::from(1u32), block)]);
}

#[test]
fn ark_class_method_name_index_getters_return_the_live_indexes() {
    let class = ArkClass::new(0, None);
    assert!(class.get_method_name_index().is_empty());
    assert!(class.get_static_method_name_index().is_empty());
}
