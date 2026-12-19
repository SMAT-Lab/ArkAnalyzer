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

//! Regression coverage for operand positions across inference rewrites.
//!
//! The first case is a 1:1 port of mainline `TypeInference.test.ts`'s
//! `operand original positions case` (`OperandOriginalPositionsExpect.ts`): inference turns
//! instance invokes/static field refs into static forms and must splice each statement's
//! packed operand positions the way `IRUtils.adjustOperandOriginalPositions` does.
//! The second case covers accessor rewrites, pointer-invoke conversion and the
//! `super(...)` statement replacement (`StmtUseReplacer.transferInvokeFullPosition`).

use arkanalyzer::Scene;
use arkanalyzer_core::base::ir::{StmtId, StmtKind, ValueData, ValueId};
use arkanalyzer_core::base::position::FullPosition;
use arkanalyzer_core::config::SceneConfig;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    if name == "inference_positions" {
        return Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/inferType/IRChange");
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn build_fixture(name: &str) -> Scene {
    let project = fixture(name);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn method_stmts(scene: &Scene, method_name: &str, class_name: Option<&str>) -> Vec<StmtId> {
    let method = scene
        .get_methods()
        .into_iter()
        .find(|method| {
            method.get_name(&scene.registry) == method_name
                && class_name.is_none_or(|wanted| method.get_declaring_ark_class(&scene.registry).is_some_and(|class| class.get_name(&scene.registry) == wanted))
        })
        .unwrap_or_else(|| panic!("method {method_name} not found"));
    let body = method.get_body().expect("body");
    let cfg = scene.cfgs.get(body.get_cfg().expect("cfg") as usize).expect("cfg model");
    cfg.get_stmts()
}

fn operand_ids(scene: &Scene, stmt: StmtId) -> Vec<ValueId> {
    let mut uses = Vec::new();
    scene.ir_arena.stmt_uses(stmt, &mut uses);
    let def = scene.ir_arena.stmt_def(stmt);
    def.into_iter().chain(uses).collect()
}

fn operand_positions(scene: &Scene, stmt: StmtId) -> Vec<Option<[i32; 4]>> {
    let count = operand_ids(scene, stmt).len();
    (0..count)
        .map(|index| {
            scene
                .ir_arena
                .get_operand_original_position(stmt, index)
                .map(|position| [position.get_first_line(), position.get_first_col(), position.get_last_line(), position.get_last_col()])
        })
        .collect()
}

fn raw_positions(scene: &Scene, stmt: StmtId) -> Vec<[i32; 4]> {
    scene
        .ir_arena
        .get_operand_original_positions(stmt)
        .unwrap_or_default()
        .into_iter()
        .map(|position| [position.get_first_line(), position.get_first_col(), position.get_last_line(), position.get_last_col()])
        .collect()
}

fn find_stmt(scene: &Scene, string_type_id: u32, stmts: &[StmtId], needle: &str) -> StmtId {
    *stmts
        .iter()
        .find(|&&stmt| scene.ir_arena.stmt_to_string(&scene.registry, stmt, string_type_id).contains(needle))
        .unwrap_or_else(|| panic!("statement containing {needle:?} not found"))
}

fn assert_positions(actual: &[Option<[i32; 4]>], expected: &[[i32; 4]]) {
    let actual: Vec<[i32; 4]> = actual.iter().map(|position| position.expect("operand has no position")).collect();
    assert_eq!(actual, expected, "operand positions differ");
}

fn position(first_line: i32, first_col: i32, last_line: i32, last_col: i32) -> FullPosition {
    FullPosition::new(first_line as u32, first_col as u32, last_line as u32, last_col as u32)
}

const EXPECTED_STMTS: [&str; 19] = [
    "this = this: @IRChange/OperandOriginalPositionsTest.ts: Sample",
    "%0 = new @IRChange/OperandOriginalPositionsTest.ts: Util",
    "%0 = instanceinvoke %0.<@IRChange/OperandOriginalPositionsTest.ts: Util.constructor()>()",
    "util = %0",
    "instanceinvoke util.<@IRChange/OperandOriginalPositionsTest.ts: Util.instanceFunc1()>()",
    "instanceinvoke util.<@IRChange/OperandOriginalPositionsTest.ts: Util.instanceFunc2(number)>(1)",
    "i = instanceinvoke util.<@IRChange/OperandOriginalPositionsTest.ts: Util.instanceFunc2(number)>(1)",
    "%1 = instanceinvoke util.<@IRChange/OperandOriginalPositionsTest.ts: Util.instanceFunc3(number)>(1)",
    "i = await %1",
    "util.<@IRChange/OperandOriginalPositionsTest.ts: Util.instanceField1> = 2",
    "staticinvoke <@IRChange/OperandOriginalPositionsTest.ts: Util.[static]staticFunc1()>()",
    "staticinvoke <@IRChange/OperandOriginalPositionsTest.ts: Util.[static]staticFunc2(number)>(2)",
    "i = staticinvoke <@IRChange/OperandOriginalPositionsTest.ts: Util.[static]staticFunc2(number)>(2)",
    "%2 = staticinvoke <@IRChange/OperandOriginalPositionsTest.ts: Util.[static]staticFunc3(number)>(2)",
    "i = await %2",
    "@IRChange/OperandOriginalPositionsTest.ts: Util.[static]staticField1 = 1",
    "%3 = @IRChange/OperandOriginalPositionsTest.ts: Util.[static]staticField2",
    "%3[0] = 1",
    "return",
];

const EXPECTED_POSITIONS: [Option<&[[i32; 4]]>; 19] = [
    None,
    Some(&[[46, 22, 46, 32], [46, 22, 46, 32]]),
    Some(&[[46, 22, 46, 32], [46, 22, 46, 32], [46, 22, 46, 32]]),
    Some(&[[46, 15, 46, 19], [46, 22, 46, 32]]),
    Some(&[[47, 9, 47, 29], [47, 9, 47, 13]]),
    Some(&[[48, 9, 48, 30], [48, 9, 48, 13], [48, 28, 48, 29]]),
    Some(&[[49, 13, 49, 14], [49, 17, 49, 38], [49, 17, 49, 21], [49, 36, 49, 37]]),
    Some(&[[50, 19, 50, 40], [50, 19, 50, 40], [50, 19, 50, 23], [50, 38, 50, 39]]),
    Some(&[[50, 9, 50, 10], [50, 13, 50, 40], [50, 19, 50, 40]]),
    Some(&[[51, 9, 51, 28], [51, 9, 51, 13], [51, 31, 51, 32]]),
    Some(&[[53, 9, 53, 27]]),
    Some(&[[54, 9, 54, 28], [54, 26, 54, 27]]),
    Some(&[[55, 9, 55, 10], [55, 13, 55, 32], [55, 30, 55, 31]]),
    Some(&[[56, 19, 56, 38], [56, 19, 56, 38], [56, 36, 56, 37]]),
    Some(&[[56, 9, 56, 10], [56, 13, 56, 38], [56, 19, 56, 38]]),
    Some(&[[57, 9, 57, 26], [57, 29, 57, 30]]),
    Some(&[[58, 9, 58, 26], [58, 9, 58, 26]]),
    Some(&[[58, 9, 58, 29], [58, 9, 58, 26], [58, 27, 58, 28], [58, 32, 58, 33]]),
    Some(&[]),
];

#[test]
fn inference_rewrites_keep_mainline_operand_original_positions() {
    let mut scene = build_fixture("inference_positions");
    scene.infer_types(1);
    let string_type_id = scene.registry.string_type_id();
    let stmts = method_stmts(&scene, "testOperandOriginalPositions", Some("Sample"));
    assert_eq!(stmts.len(), EXPECTED_STMTS.len());
    for (index, &stmt) in stmts.iter().enumerate() {
        let text = scene.ir_arena.stmt_to_string(&scene.registry, stmt, string_type_id);
        assert_eq!(text, EXPECTED_STMTS[index], "statement {index} text");
        if let Some(expected) = EXPECTED_POSITIONS[index] {
            assert_positions(&operand_positions(&scene, stmt), expected);
            if index != 3 {
                assert_eq!(&raw_positions(&scene, stmt), expected, "statement {index} raw record");
            }
        }
    }
    for index in [5usize, 6, 7, 10, 11, 12, 13, 15, 16] {
        let expected = EXPECTED_POSITIONS[index].expect("expected positions");
        assert_eq!(scene.ir_arena.get_operand_positions_packed_word_count(stmts[index]) as usize, expected.len() * 2);
    }
}

#[test]
fn accessor_and_static_invoke_rewrites_keep_operand_positions_and_invoke_spans() {
    let mut scene = build_fixture("inference_position_transfer");
    let string_type_id = scene.registry.string_type_id();
    let before = method_stmts(&scene, "callBase", None);
    let getter_before = find_stmt(&scene, string_type_id, &before, "base.<@inference_position_transfer/source.ts: Base.value>");
    let setter_before = find_stmt(&scene, string_type_id, &before, "Base.value> = n");
    let static_via_instance_before = find_stmt(
        &scene,
        string_type_id,
        &before,
        "instanceinvoke base.<@inference_position_transfer/source.ts: Base.[static]scale(number)>(n)",
    );
    assert!(matches!(scene.ir_arena.stmt(getter_before).kind, StmtKind::Assign { .. }));
    assert!(matches!(scene.ir_arena.stmt(setter_before).kind, StmtKind::Assign { .. }));
    assert_eq!(
        raw_positions(&scene, static_via_instance_before),
        vec![[61, 9, 61, 10], [61, 13, 61, 26], [61, 13, 61, 17], [61, 24, 61, 25]]
    );
    assert_eq!(
        scene.ir_arena.get_invoke_full_position(static_via_instance_before_invoke(&scene, static_via_instance_before)),
        Some(position(61, 18, 61, 26))
    );

    scene.infer_types(1);
    let string_type_id = scene.registry.string_type_id();
    let after = method_stmts(&scene, "callBase", None);

    let getter = find_stmt(&scene, string_type_id, &after, "Base.Get-value()");
    assert!(matches!(scene.ir_arena.stmt(getter).kind, StmtKind::Assign { .. }));
    assert_eq!(raw_positions(&scene, getter), vec![[59, 9, 59, 10], [59, 13, 59, 23], [59, 13, 59, 17]]);

    let setter = find_stmt(&scene, string_type_id, &after, "Base.Set-value(number)>(n)");
    assert!(matches!(scene.ir_arena.stmt(setter).kind, StmtKind::Invoke { .. }));
    assert_eq!(raw_positions(&scene, setter), vec![[60, 5, 60, 15], [60, 5, 60, 9], [60, 18, 60, 19]]);

    let static_via_instance = find_stmt(
        &scene,
        string_type_id,
        &after,
        "b = staticinvoke <@inference_position_transfer/source.ts: Base.[static]scale(number)>(n)",
    );
    assert_eq!(raw_positions(&scene, static_via_instance), vec![[61, 9, 61, 10], [61, 13, 61, 26], [61, 24, 61, 25]]);
    let invoke = match scene.ir_arena.stmt(static_via_instance).kind {
        StmtKind::Assign { right, .. } => right,
        _ => panic!("expected assign"),
    };
    assert_eq!(scene.ir_arena.get_invoke_full_position(invoke), Some(position(61, 18, 61, 26)));

    let static_via_class = find_stmt(
        &scene,
        string_type_id,
        &after,
        "c = staticinvoke <@inference_position_transfer/source.ts: Base.[static]scale(number)>(n)",
    );
    assert_eq!(raw_positions(&scene, static_via_class), vec![[62, 9, 62, 10], [62, 13, 62, 26], [62, 24, 62, 25]]);
    let static_getter = find_stmt(&scene, string_type_id, &after, "d = staticinvoke <@inference_position_transfer/source.ts: Base.[static]Get-factor()>()");
    assert_eq!(operand_positions(&scene, static_getter), vec![Some([63, 9, 63, 10]), Some([63, 13, 63, 24])]);
    let instance_method = find_stmt(
        &scene,
        string_type_id,
        &after,
        "e = instanceinvoke base.<@inference_position_transfer/source.ts: Base.double(number)>(n)",
    );
    assert_eq!(raw_positions(&scene, instance_method), vec![[64, 9, 64, 10], [64, 13, 64, 27], [64, 13, 64, 17], [64, 25, 64, 26]]);
}

fn static_via_instance_before_invoke(scene: &Scene, stmt: StmtId) -> ValueId {
    match scene.ir_arena.stmt(stmt).kind {
        StmtKind::Assign { right, .. } => right,
        _ => panic!("expected assign"),
    }
}

#[test]
fn pointer_invoke_conversion_keeps_ts_operand_layout_and_positions() {
    let mut scene = build_fixture("inference_position_transfer");
    scene.infer_types(1);
    let string_type_id = scene.registry.string_type_id();
    let stmts = method_stmts(&scene, "call", Some("Holder"));
    let ptr = find_stmt(&scene, string_type_id, &stmts, "ptrinvoke this.fn");
    let operands = operand_ids(&scene, ptr);
    assert_eq!(operands.len(), 4, "def, invoke, field-ref pointer and argument; the pointer's base is not a separate operand");
    assert!(matches!(scene.ir_arena.value(operands[2]), ValueData::InstanceFieldRef { .. }));
    assert_eq!(raw_positions(&scene, ptr), vec![[54, 16, 54, 26], [54, 16, 54, 26], [54, 16, 54, 20], [54, 24, 54, 25]]);
    let invoke = operands[1];
    assert_eq!(scene.ir_arena.get_invoke_full_position(invoke), Some(position(54, 21, 54, 26)));
}

#[test]
fn super_constructor_replacement_transfers_invoke_span_and_moves_argument_position() {
    let mut scene = build_fixture("inference_position_transfer");
    let string_type_id = scene.registry.string_type_id();
    let stmts = method_stmts(&scene, "constructor", Some("Child"));
    let super_stmt = find_stmt(
        &scene,
        string_type_id,
        &stmts,
        "instanceinvoke this.<@inference_position_transfer/source.ts: Base.constructor(number)>(%0)",
    );
    assert!(matches!(scene.ir_arena.stmt(super_stmt).kind, StmtKind::Invoke { .. }));
    let operands = operand_ids(&scene, super_stmt);
    assert_eq!(operands.len(), 3, "invoke, this and the super argument");
    let invoke = match scene.ir_arena.stmt(super_stmt).kind {
        StmtKind::Invoke { invoke_expr } => invoke_expr,
        _ => panic!("expected invoke"),
    };
    assert_eq!(
        scene.ir_arena.get_invoke_full_position(invoke),
        Some(position(71, 9, 71, 24)),
        "the replaced super invoke must keep the old invoke's source span"
    );
    assert_eq!(
        raw_positions(&scene, super_stmt),
        vec![[71, 9, 71, 24], [-1, -1, -1, -1], [71, 15, 71, 23]],
        "the inserted `this` base slot has no source position; the argument moves from slot 1 to slot 2"
    );
}

#[test]
fn value_uses_len_matches_value_uses_before_and_after_inference() {
    fn assert_matches(scene: &Scene, label: &str) {
        let mut uses = Vec::new();
        for index in 0..scene.ir_arena.values.len() {
            let value = ValueId::from(index as u32);
            uses.clear();
            scene.ir_arena.value_uses(value, &mut uses);
            assert_eq!(
                arkanalyzer_core::base::ir::operands::value_uses_len(&scene.ir_arena, value) as usize,
                uses.len(),
                "{label}: value {index} operand count"
            );
        }
    }
    let mut scene = build_fixture("inference_position_transfer");
    assert_matches(&scene, "after build");
    scene.infer_types(1);
    assert_matches(&scene, "after infer");
    let mut reference = build_fixture("inference_positions");
    assert_matches(&reference, "reference after build");
    reference.infer_types(1);
    assert_matches(&reference, "reference after infer");
}

#[test]
fn condition_rewrite_keeps_if_operand_positions() {
    let mut scene = build_fixture("inference_position_transfer");
    let string_type_id = scene.registry.string_type_id();
    let before = method_stmts(&scene, "cond", None);
    let if_before = find_stmt(&scene, string_type_id, &before, "if flag != 0");
    let positions = raw_positions(&scene, if_before);
    assert_eq!(positions, vec![[76, 9, 76, 18], [76, 9, 76, 13], [76, 17, 76, 18]]);

    scene.infer_types(1);
    let string_type_id = scene.registry.string_type_id();
    let after = method_stmts(&scene, "cond", None);
    let if_after = find_stmt(&scene, string_type_id, &after, "if flag != false");
    assert_eq!(operand_ids(&scene, if_after).len(), 3);
    assert_eq!(raw_positions(&scene, if_after), positions, "the rewritten condition keeps its operand positions");
}
