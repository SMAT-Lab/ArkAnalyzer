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

use arkanalyzer::Scene;
use arkanalyzer_core::base::ir::{BinopExprData, IrArena, StmtId, StmtKind, ValueData};
use arkanalyzer_core::base::operators::BinaryOperator;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::cfg::{BasicBlock, BlockId, Cfg};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn make_branch(arena: &mut IrArena) -> StmtId {
    let constant = arena.add_bool_constant(true, 0);
    let binop = BinopExprData::new(constant, constant, 0, BinaryOperator::Equality);
    let condition = arena.add_value(ValueData::ConditionExpr { binop: Box::new(binop) });
    arena.add_stmt(StmtKind::If { condition_expr: condition })
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn expect_manifest() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cfg_expect/blocks.json")
}

fn build_scene_without_sdk(project: &Path) -> Scene {
    let mut config = SceneConfig::new(None);
    config.options.enable_built_in = false;
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn block_ids(cfg: &Cfg, blocks: &[BlockId]) -> Vec<i64> {
    blocks.iter().map(|&block| i64::from(cfg.block(block).id)).collect()
}

fn expected_ids(block: &Value, key: &str) -> Vec<i64> {
    block
        .get(key)
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn normalize_inference_only_stmt(text: &str) -> String {
    text.replace("Iterator.next(", "%unk.next(").replace("<number>%", "<unknown>%")
}

fn has_inference_only_stmts(project: &str, file_name: &str, method_name: &str) -> bool {
    matches!(
        (project, file_name, method_name),
        ("loop", "LoopSample.ts", "case1") | ("loop", "LoopSample.ts", "case2") | ("labeledStatement", "LabeledStatementSample.ts", "labelForOf")
    )
}

fn compare_case(scene: &mut Scene, file_name: &str, method_name: &str, expected_blocks: &[Value], normalize: bool) -> Result<(), String> {
    let string_type = scene.registry.string_type_id();
    let registry = &scene.registry;
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(registry).ends_with(file_name))
        .ok_or_else(|| format!("file {file_name} not found"))?;
    let class = file.get_default_class(registry).ok_or_else(|| format!("file {file_name} has no default class"))?;
    let method = class
        .get_methods(registry, true)
        .into_iter()
        .find(|method| method.get_name(registry) == method_name)
        .ok_or_else(|| format!("method {method_name} not found in {file_name}"))?;
    let body = method.get_body().ok_or_else(|| format!("method {method_name} has no body"))?;
    let cfg_id = body.get_cfg().ok_or_else(|| format!("method {method_name} has no cfg"))?;
    let cfg = &scene.cfgs[cfg_id as usize];

    let live: HashMap<i32, BlockId> = cfg.get_blocks().map(|block| (cfg.block(block).id, block)).collect();
    if live.len() != expected_blocks.len() {
        return Err(format!("block count {} differs from expected {}", live.len(), expected_blocks.len()));
    }

    for expected in expected_blocks {
        let id = expected.get("id").and_then(Value::as_i64).ok_or("expected block without id")?;
        let block_id = *live.get(&(id as i32)).ok_or_else(|| format!("block {id} not found"))?;
        let block = cfg.block(block_id);

        let expected_stmts: Vec<String> = expected
            .get("stmts")
            .and_then(Value::as_array)
            .map(|values| values.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let normalize_stmt = |text: &str| if normalize { normalize_inference_only_stmt(text) } else { text.to_string() };
        let actual_stmts: Vec<String> = block.stmts.iter().map(|&stmt| normalize_stmt(&scene.ir_arena.stmt_to_string(registry, stmt, string_type))).collect();
        let expected_stmts: Vec<String> = expected_stmts.iter().map(|text| normalize_stmt(text)).collect();
        if actual_stmts != expected_stmts {
            return Err(format!("block {id} stmts\n  expected: {expected_stmts:?}\n  actual:   {actual_stmts:?}"));
        }

        let actual_preds = block_ids(cfg, &block.predecessor_blocks);
        let expected_preds = expected_ids(expected, "preds");
        if actual_preds != expected_preds {
            return Err(format!("block {id} preds expected {expected_preds:?}, actual {actual_preds:?}"));
        }

        let actual_succes = block_ids(cfg, &block.successor_blocks);
        let expected_succes = expected_ids(expected, "succes");
        if actual_succes != expected_succes {
            return Err(format!("block {id} succes expected {expected_succes:?}, actual {actual_succes:?}"));
        }

        let actual_exceptional_preds = block.exceptional_predecessor_blocks().as_ref().map(|blocks| block_ids(cfg, blocks)).unwrap_or_default();
        let expected_exceptional_preds = expected_ids(expected, "exceptionalPreds");
        if actual_exceptional_preds != expected_exceptional_preds {
            return Err(format!("block {id} exceptionalPreds expected {expected_exceptional_preds:?}, actual {actual_exceptional_preds:?}"));
        }

        let actual_exceptional_succes = block.exceptional_successor_blocks().as_ref().map(|blocks| block_ids(cfg, blocks)).unwrap_or_default();
        let expected_exceptional_succes = expected_ids(expected, "exceptionalSucces");
        if actual_exceptional_succes != expected_exceptional_succes {
            return Err(format!("block {id} exceptionalSucces expected {expected_exceptional_succes:?}, actual {actual_exceptional_succes:?}"));
        }
    }
    Ok(())
}

#[test]
fn cfg_blocks_match_the_typescript_expectations() {
    let manifest = std::fs::read_to_string(expect_manifest()).expect("cfg block expectation manifest");
    let groups: Value = serde_json::from_str(&manifest).expect("valid cfg block manifest");
    let groups = groups.as_array().expect("manifest array");
    let root = repo_root();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut report = Vec::new();
    for group in groups {
        let project = group.get("project").and_then(Value::as_str).expect("project");
        let file_name = group.get("file").and_then(Value::as_str).expect("file");
        let mut scene = build_scene_without_sdk(&root.join("tests/resources/cfg").join(project));
        let cases = group.get("cases").and_then(Value::as_array).expect("cases");
        for case in cases {
            let method = case.get("method").and_then(Value::as_str).expect("method");
            let blocks = case.get("blocks").and_then(Value::as_array).expect("blocks");
            match compare_case(&mut scene, file_name, method, blocks, has_inference_only_stmts(project, file_name, method)) {
                Ok(()) => passed += 1,
                Err(message) => {
                    failed += 1;
                    report.push(format!("{project}/{file_name}::{method}: {message}"));
                }
            }
        }
    }
    assert!(failed == 0, "{passed} cfg cases passed, {failed} failed\n{}", report.join("\n"));
    assert!(passed > 0, "no cfg cases were compared");
}

#[test]
fn cfg_patching_preserves_statement_order() {
    let mut arena = IrArena::new();
    let mut cfg = Cfg::new();
    let mut block = BasicBlock::new();
    let starting = arena.add_stmt(StmtKind::ReturnVoid);
    block.add_stmt(starting);
    cfg.set_starting_stmt(starting);
    cfg.add_block(&mut arena, block);

    let branch0 = make_branch(&mut arena);
    assert_eq!(cfg.insert_after(&mut arena, &[branch0], starting), 1);

    let branch1 = make_branch(&mut arena);
    let branch2 = make_branch(&mut arena);
    assert_eq!(cfg.insert_after(&mut arena, &[branch1, branch2], starting), 2);
    assert_eq!(cfg.get_stmts(), vec![starting, branch1, branch2, branch0]);

    let branch3 = make_branch(&mut arena);
    let branch4 = make_branch(&mut arena);
    assert_eq!(cfg.insert_before(&mut arena, &[branch3, branch4], starting), 2);
    assert_eq!(cfg.get_stmts(), vec![branch3, branch4, starting, branch1, branch2, branch0]);

    cfg.remove(&mut arena, branch4);
    assert_eq!(cfg.get_stmts(), vec![branch3, starting, branch1, branch2, branch0]);
    assert_eq!(cfg.insert_after(&mut arena, &[branch3], branch4), 0);
}

#[test]
fn try_finally_copies_keep_their_source_line() {
    let mut scene = build_scene_without_sdk(&repo_root().join("tests/resources/cfg/tryCatchFinally"));
    let string_type = scene.registry.string_type_id();
    let registry = &scene.registry;
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(registry).ends_with("TryFinallySample.ts"))
        .expect("TryFinallySample");
    let class = file.get_default_class(registry).expect("default class");
    let method = class.get_methods(registry, true).into_iter().find(|method| method.get_name(registry) == "case1").expect("case1");
    let cfg_id = method.get_body().and_then(|body| body.get_cfg()).expect("case1 cfg");
    let cfg = &scene.cfgs[cfg_id as usize];
    let copies: Vec<i64> = cfg
        .get_stmts()
        .into_iter()
        .filter(|&stmt| scene.ir_arena.stmt_to_string(registry, stmt, string_type) == "r = 2")
        .map(|stmt| match &scene.ir_arena.stmt(stmt).common.get_origin_full_position() {
            Some(position) => i64::from(position.get_first_line()),
            None => 0,
        })
        .collect();
    assert!(copies.len() >= 2, "case1 must keep both the normal and the exceptional finally copy");
    assert!(copies.iter().all(|&line| line == 21), "finally copies must keep the source line, got {copies:?}");
}
