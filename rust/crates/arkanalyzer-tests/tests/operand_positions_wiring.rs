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

//! End-to-end checks that lowering records packed operand positions where mainline
//! `ArkIRTransformer` / `ArkValueTransformer` / `CfgBuilder` / `ConditionBuilder` /
//! `TrapBuilder` do, and that `ArkBody` pools the packed words after the method is built.

use arkanalyzer::Scene;
use arkanalyzer_core::base::ir::{StmtId, StmtKind, ValueData};
use arkanalyzer_core::config::SceneConfig;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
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

#[test]
fn built_fixture_statements_carry_non_empty_operand_positions() {
    let scene = build_fixture("operand_positions_wiring");
    let mut non_empty: std::collections::HashMap<&'static str, usize> = std::collections::HashMap::new();
    let mut positive: std::collections::HashMap<&'static str, usize> = std::collections::HashMap::new();

    for method in scene.get_methods() {
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        for stmt in cfg.get_stmts() {
            let kind = match &scene.ir_arena.stmt(stmt).kind {
                StmtKind::Assign { .. } => "assign",
                StmtKind::Invoke { .. } => "invoke",
                StmtKind::Return { .. } => "return",
                StmtKind::If { .. } => "if",
                StmtKind::Throw { .. } => "throw",
                _ => continue,
            };
            let Some(positions) = scene.ir_arena.get_operand_original_positions(stmt) else {
                continue;
            };
            if positions.is_empty() {
                continue;
            }
            *non_empty.entry(kind).or_default() += 1;
            if positions.iter().any(|position| position.get_first_line() > 0) {
                *positive.entry(kind).or_default() += 1;
            }
        }
    }

    for kind in ["assign", "invoke", "return", "if", "throw"] {
        assert!(non_empty.get(kind).copied().unwrap_or(0) > 0, "no built `{kind}` statement has operand positions: {non_empty:?}");
        assert!(positive.get(kind).copied().unwrap_or(0) > 0, "no built `{kind}` statement has a real source coordinate: {positive:?}");
    }
}

#[test]
fn built_invoke_expressions_carry_source_spans() {
    let scene = build_fixture("operand_positions_wiring");
    let mut invoke_spans = 0usize;
    let mut assign_invoke_spans = 0usize;

    for method in scene.get_methods() {
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        for stmt in cfg.get_stmts() {
            let invoke = match &scene.ir_arena.stmt(stmt).kind {
                StmtKind::Invoke { invoke_expr } => Some((*invoke_expr, true)),
                StmtKind::Assign { right, .. }
                    if matches!(
                        scene.ir_arena.value(*right),
                        ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. }
                    ) =>
                {
                    Some((*right, false))
                }
                _ => None,
            };
            let Some((invoke, is_invoke_stmt)) = invoke else {
                continue;
            };
            let Some(span) = scene.ir_arena.get_invoke_full_position(invoke) else {
                continue;
            };
            assert!(span.get_first_line() > 0, "invoke span has no source line: {span:?}");
            assert!(span.get_last_line() >= span.get_first_line(), "invoke span is inverted: {span:?}");
            if is_invoke_stmt {
                invoke_spans += 1;
            } else {
                assign_invoke_spans += 1;
            }
        }
    }

    assert!(invoke_spans > 0, "no `invoke` statement has an invoke-expression span");
    assert!(assign_invoke_spans > 0, "no assign-from-invoke expression has an invoke-expression span");
}

#[test]
fn build_completion_keeps_all_positions_in_the_arena_pool_and_compaction_is_idempotent() {
    let mut scene = build_fixture("operand_positions_wiring");
    assert_eq!(scene.ir_arena.operand_positions[0], 0, "pool slot 0 stays reserved");
    let mut positioned_statements = 0usize;
    let mut offsets_before: Vec<(StmtId, usize, Option<Vec<arkanalyzer_core::base::position::FullPosition>>)> = Vec::new();
    let pool_words_before = scene.ir_arena.operand_positions.clone();
    let mut target: Option<(StmtId, usize, Vec<arkanalyzer_core::base::position::FullPosition>)> = None;

    for method in scene.get_methods() {
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        for stmt in cfg.get_stmts() {
            let offset = scene.ir_arena.operand_positions_offset(stmt);
            if scene.ir_arena.get_operand_positions_packed_word_count(stmt) <= 0 {
                continue;
            }
            assert!(offset > 0, "positioned statement has no arena pool offset");
            assert!(
                scene.ir_arena.get_operand_original_positions(stmt).is_some_and(|positions| !positions.is_empty()),
                "statement lost its positions"
            );
            positioned_statements += 1;
            if target.is_none() {
                let positions = scene.ir_arena.get_operand_original_positions(stmt).unwrap();
                target = Some((stmt, offset, positions));
            }
        }
    }
    assert!(positioned_statements > 0, "build completion recorded no positioned statements");
    for stmt_index in 0..scene.ir_arena.stmts.len() {
        let stmt = StmtId::from(stmt_index as u32);
        offsets_before.push((stmt, scene.ir_arena.operand_positions_offset(stmt), scene.ir_arena.get_operand_original_positions(stmt)));
    }

    let (target_stmt, offset_before, positions_before) = target.expect("a positioned target");
    scene.compact_occupied_memory();

    assert_eq!(scene.ir_arena.operand_positions, pool_words_before, "pool bytes changed after Scene compaction");
    for (stmt, offset, positions) in &offsets_before {
        assert_eq!(scene.ir_arena.operand_positions_offset(*stmt), *offset);
        assert_eq!(&scene.ir_arena.get_operand_original_positions(*stmt), positions);
    }
    assert_eq!(scene.ir_arena.operand_positions_offset(target_stmt), offset_before);
    assert_eq!(scene.ir_arena.get_operand_original_positions(target_stmt).as_ref(), Some(&positions_before));
}
