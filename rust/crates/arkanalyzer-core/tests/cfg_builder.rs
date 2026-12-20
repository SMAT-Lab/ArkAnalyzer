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

use arkanalyzer_core::base::ir::{IrArena, StmtId, StmtKind};
use arkanalyzer_core::frontend::arkts::cfg_builder::CfgBuilder;
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::registry::Registry;

fn build_cfg(src: &str, parameters: &[(String, u32)], this_type_id: u32) -> (Registry, IrArena, Cfg) {
    let mut reg = Registry::new();
    let mut arena = IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let body: Vec<arkanalyzer_parser::ast::NodeId> = ast.children(root);
    let mut cb = CfgBuilder::new();
    cb.build_statement_graph(&body, &ast, &utf16);
    let (cfg, _, _) = cb.build_cfg(&mut arena, &mut reg, &ast, &utf16, parameters, this_type_id);
    (reg, arena, cfg)
}

#[test]
fn linear_single_block() {
    let (_reg, arena, cfg) = build_cfg("const x = 5; foo(); return x;", &[], 0);
    assert_eq!(cfg.blocks.len(), 1);
    assert_eq!(cfg.block(0).stmts.len(), 4);
    let stmts = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[1]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[2]).kind, StmtKind::Invoke { .. }));
    assert!(matches!(arena.stmt(stmts[3]).kind, StmtKind::Return { .. }));
}

#[test]
fn empty_body_return_void() {
    let (_reg, arena, cfg) = build_cfg("", &[], 0);
    assert_eq!(cfg.blocks.len(), 1);
    assert_eq!(cfg.block(0).stmts.len(), 2);
    let stmts = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(*stmts.last().unwrap()).kind, StmtKind::ReturnVoid));
}

#[test]
fn no_return_appends_return_void() {
    let (_reg, arena, cfg) = build_cfg("const x = 5;", &[], 0);
    assert_eq!(cfg.blocks.len(), 1);
    assert_eq!(cfg.block(0).stmts.len(), 3);
    let stmts = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(*stmts.last().unwrap()).kind, StmtKind::ReturnVoid));
    assert!(matches!(arena.stmt(stmts[1]).kind, StmtKind::Assign { .. }));
}

#[test]
fn prebuild_with_parameters() {
    let num = Registry::new().number_type_id();
    let (_reg, arena, cfg) = build_cfg("return a;", &[("a".to_string(), num), ("b".to_string(), num)], num);
    assert_eq!(cfg.blocks.len(), 1);
    assert_eq!(cfg.block(0).stmts.len(), 4);
    let stmts = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[1]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[2]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[3]).kind, StmtKind::Return { .. }));
}

#[test]
fn starting_block_set() {
    let (_reg, arena, cfg) = build_cfg("const x = 5; return x;", &[], 0);
    assert_eq!(cfg.get_starting_block(&arena), Some(0.into()));
}

#[test]
fn if_else_four_blocks() {
    let (_reg, arena, cfg) = build_cfg("if (c) { a = 1; } else { a = 2; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    assert_eq!(cfg.block(0).stmts.len(), 2);
    let stmts0 = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 2);
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
    assert_eq!(cfg.block(3).predecessor_blocks.len(), 2);
}

#[test]
fn if_without_else_three_blocks() {
    let (_reg, arena, cfg) = build_cfg("if (c) { a = 1; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 3);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 2);
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn if_relational_condition() {
    let (_reg, arena, cfg) = build_cfg("if (a < b) { x = 1; } return x;", &[], 0);
    assert_eq!(cfg.blocks.len(), 3);
    let stmts0 = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    let stmts2 = &cfg.block(2).stmts;
    assert!(matches!(arena.stmt(*stmts2.last().unwrap()).kind, StmtKind::Return { .. }));
}

#[test]
fn while_loop_back_edge() {
    let (_reg, arena, cfg) = build_cfg("while (c) { a = 1; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    assert_eq!(cfg.block(0).stmts.len(), 1);
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(1).successor_blocks.len(), 2);
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Assign { .. }));
    assert_eq!(cfg.block(2).successor_blocks.len(), 1);
    assert_eq!(cfg.block(2).successor_blocks[0], 1.into());
    assert_eq!(cfg.block(1).predecessor_blocks.len(), 2);
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn while_relational_condition() {
    let (_reg, arena, cfg) = build_cfg("while (a < b) { a = 1; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(2).successor_blocks[0], 1.into());
    let stmts3 = &cfg.block(3).stmts;
    assert!(matches!(arena.stmt(*stmts3.last().unwrap()).kind, StmtKind::Return { .. }));
}

#[test]
fn break_exits_loop_no_back_edge() {
    let (_reg, arena, cfg) = build_cfg("while (c) { a = 1; break; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(1).successor_blocks.len(), 2);
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Assign { .. }));
    assert_eq!(cfg.block(2).successor_blocks.len(), 1);
    assert_eq!(cfg.block(2).successor_blocks[0], 3.into());
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn continue_keeps_back_edge() {
    let (_reg, arena, cfg) = build_cfg("while (c) { a = 1; continue; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(1).successor_blocks.len(), 2);
    assert_eq!(cfg.block(2).successor_blocks.len(), 1);
    assert_eq!(cfg.block(2).successor_blocks[0], 1.into());
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn if_else_fallthrough_shared_return() {
    let (_reg, arena, cfg) = build_cfg("if (c) { a = 1; } else { a = 2; }", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::Assign { .. }));
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Assign { .. }));
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::ReturnVoid));
    assert_eq!(cfg.block(3).predecessor_blocks.len(), 2);
    assert_eq!(cfg.block(1).successor_blocks.len(), 1);
    assert_eq!(cfg.block(1).successor_blocks[0], 3.into());
    assert_eq!(cfg.block(2).successor_blocks.len(), 1);
    assert_eq!(cfg.block(2).successor_blocks[0], 3.into());
}

#[test]
fn if_no_else_fallthrough_shared_return() {
    let (_reg, arena, cfg) = build_cfg("if (c) { a = 1; }", &[], 0);
    assert_eq!(cfg.blocks.len(), 3);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::Assign { .. }));
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::ReturnVoid));
    assert_eq!(cfg.block(2).predecessor_blocks.len(), 2);
    assert_eq!(cfg.block(1).successor_blocks.len(), 1);
    assert_eq!(cfg.block(1).successor_blocks[0], 2.into());
}

#[test]
fn for_loop_initializer_merged_incrementor_split() {
    let (_reg, arena, cfg) = build_cfg("for (let i = 0; i < 3; i = i + 1) { a = 1; } return a;", &[], 0);
    assert_eq!(cfg.block_order.len(), 4);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(stmts0[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts0[1]).kind, StmtKind::Assign { .. }));
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::If { .. }));
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 2);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts2[1]).kind, StmtKind::Assign { .. }));
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 1);
    assert_eq!(cfg.block(0).successor_blocks[0], 1.into());
    assert_eq!(cfg.block(2).successor_blocks.len(), 1);
    assert_eq!(cfg.block(2).successor_blocks[0], 1.into());
    assert_eq!(cfg.get_stmts().len(), 6);
}

#[test]
fn for_loop_no_initializer() {
    let (_reg, arena, cfg) = build_cfg("for (; i < 3; i = i + 1) { a = 1; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 4);
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 1);
    assert!(matches!(arena.stmt(stmts1[0]).kind, StmtKind::If { .. }));
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 2);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts2[1]).kind, StmtKind::Assign { .. }));
    assert_eq!(cfg.block(2).successor_blocks.len(), 1);
    assert_eq!(cfg.block(2).successor_blocks[0], 1.into());
    assert_eq!(cfg.get_stmts().len(), 5);
}

#[test]
fn if_and_condition_split() {
    let (_reg, arena, cfg) = build_cfg("if (a && b) { x = 1; } else { x = 2; } return x;", &[], 0);
    assert_eq!(cfg.blocks.len(), 5);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 2);
    assert_eq!(cfg.block(0).successor_blocks[0], 4.into());
    let stmts4 = &cfg.block(4).stmts;
    assert_eq!(stmts4.len(), 1);
    assert!(matches!(arena.stmt(stmts4[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(4).successor_blocks.len(), 2);
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn if_or_condition_split() {
    let (_reg, arena, cfg) = build_cfg("if (a || b) { x = 1; } else { x = 2; } return x;", &[], 0);
    assert_eq!(cfg.blocks.len(), 5);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 2);
    assert_eq!(cfg.block(0).successor_blocks[0], 1.into());
    let stmts4 = &cfg.block(4).stmts;
    assert_eq!(stmts4.len(), 1);
    assert!(matches!(arena.stmt(stmts4[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(4).successor_blocks.len(), 2);
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn do_while_body_executes_first() {
    let (_reg, arena, cfg) = build_cfg("do { a = 1; } while (c); return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 3);
    assert_eq!(cfg.block(0).stmts.len(), 1);
    assert_eq!(cfg.block(0).successor_blocks.len(), 1);
    assert_eq!(cfg.block(0).successor_blocks[0], 1.into());
    let stmts1 = &cfg.block(1).stmts;
    assert_eq!(stmts1.len(), 2);
    assert!(matches!(arena.stmt(*stmts1.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(1).successor_blocks.len(), 2);
    assert_eq!(cfg.block(1).successor_blocks[0], 1.into());
    assert_eq!(cfg.block(1).successor_blocks[1], 2.into());
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn switch_single_case() {
    let (_reg, arena, cfg) = build_cfg("switch (x) { case 1: a = 1; break; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 3);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 2);
    let stmts2 = &cfg.block(2).stmts;
    assert_eq!(stmts2.len(), 1);
    assert!(matches!(arena.stmt(stmts2[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn switch_two_cases_if_block_split() {
    let (_reg, arena, cfg) = build_cfg("switch (x) { case 1: a = 1; break; case 2: a = 2; break; } return a;", &[], 0);
    assert_eq!(cfg.blocks.len(), 5);
    let stmts0 = &cfg.block(0).stmts;
    assert_eq!(stmts0.len(), 2);
    assert!(matches!(arena.stmt(*stmts0.last().unwrap()).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(0).successor_blocks.len(), 2);
    let stmts4 = &cfg.block(4).stmts;
    assert_eq!(stmts4.len(), 1);
    assert!(matches!(arena.stmt(stmts4[0]).kind, StmtKind::If { .. }));
    assert_eq!(cfg.block(4).successor_blocks.len(), 2);
    let stmts3 = &cfg.block(3).stmts;
    assert_eq!(stmts3.len(), 1);
    assert!(matches!(arena.stmt(stmts3[0]).kind, StmtKind::Return { .. }));
}

#[test]
fn try_catch_foundation_builds() {
    let (_reg, arena, cfg) = build_cfg("try { a = 1; } catch (e) { a = 2; } return a;", &[], 0);
    println!("blocks.len() = {}", cfg.blocks.len());
    assert!(cfg.blocks.len() >= 3);
    let mut caught_exception_refs = 0usize;
    for stmt in cfg.get_stmts() {
        let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(stmt).kind else {
            continue;
        };
        if matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::CaughtExceptionRef { .. }) {
            caught_exception_refs += 1;
        }
    }
    println!("caught_exception_refs = {}", caught_exception_refs);
    assert!(caught_exception_refs >= 1);
}

#[test]
fn try_catch_exceptional_edge() {
    let (_reg, arena, cfg) = build_cfg("try { a = 1; } catch (e) { a = 2; } return a;", &[], 0);
    let mut catch_block: Option<u32> = None;
    for (i, block) in cfg.blocks.iter().enumerate() {
        for stmt in &block.stmts {
            let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*stmt).kind else {
                continue;
            };
            if matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::CaughtExceptionRef { .. }) {
                catch_block = Some(i as u32);
            }
        }
    }
    assert!(catch_block.is_some());
    let cb = catch_block.unwrap();
    let mut has_exceptional_successor = false;
    for i in 0..cfg.blocks.len() as u32 {
        if cfg.block(i).exceptional_successor_blocks().as_ref().map(|v| v.contains(&cb.into())).unwrap_or(false) {
            has_exceptional_successor = true;
        }
    }
    assert!(has_exceptional_successor);
    assert!(cfg.block(cb).exceptional_predecessor_blocks().as_ref().map(|v| !v.is_empty()).unwrap_or(false));
}

#[test]
fn diag_cfg_structure() {
    let case1 = "try { a = 1; } catch (e) { a = 2; } return a;";
    let case2 = "for (const x of arr) { sum = sum + x; }";
    for (name, src) in [("CASE1", case1), ("CASE2", case2)] {
        let (_reg, arena, cfg) = build_cfg(src, &[], 0);
        println!("=== {} src = {:?} ===", name, src);
        println!("{} blocks.len() = {}", name, cfg.blocks.len());
        println!("{} block_order = {:?}", name, cfg.block_order);
        println!("{} starting_stmt = {:?}", name, cfg.starting_stmt.map(|stmt| stmt.get()));
        for i in 0..cfg.blocks.len() as u32 {
            let block = cfg.block(i);
            println!("{} block {} stmts.len() = {}", name, i, block.stmts.len());
            for s in &block.stmts {
                println!("{} block {} stmt {:?} kind = {:?}", name, i, s, arena.stmt(*s).kind);
            }
            println!("{} block {} successor_blocks = {:?}", name, i, block.successor_blocks);
            println!("{} block {} predecessor_blocks = {:?}", name, i, block.predecessor_blocks);
            println!("{} block {} exceptional_successor_blocks = {:?}", name, i, block.exceptional_successor_blocks());
            if name == "CASE2" {
                print_block_invokes(&arena, &block.stmts, name, i);
            }
        }
    }
}

use arkanalyzer_core::base::ir::{InvokeExprData, ValueData};

fn invoke_name(reg: &Registry, invoke: &InvokeExprData) -> String {
    if invoke.method_sig_id >= 0 {
        if let Some(s) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            return s.method_sub_signature.method_name.to_string();
        }
    }
    if let Some(t) = invoke.temp_method_sig_id {
        if let Some(s) = reg.temp_method_sig_canonicalizer.get(t as usize) {
            return s.method_sub_signature.method_name.to_string();
        }
    }
    String::new()
}

#[test]
fn try_catch_no_finally_prune_fallthrough() {
    let (_reg, arena, cfg) = build_cfg("try { a = 1; } catch (e) { a = 2; } return a;", &[], 0);
    let mut catch_block: Option<u32> = None;
    for i in 0..cfg.blocks.len() as u32 {
        for s in &cfg.block(i).stmts {
            let StmtKind::Assign { right, .. } = arena.stmt(*s).kind else {
                continue;
            };
            if matches!(arena.value(right), ValueData::CaughtExceptionRef { .. }) {
                catch_block = Some(i);
            }
        }
    }
    assert!(catch_block.is_some());
    let cb = catch_block.unwrap();
    let mut return_block: Option<u32> = None;
    for i in 0..cfg.blocks.len() as u32 {
        if cfg.block(i).stmts.iter().any(|s| matches!(arena.stmt(*s).kind, StmtKind::Return { .. })) {
            return_block = Some(i);
        }
    }
    assert!(return_block.is_some());
    let rb = return_block.unwrap();
    assert!(cfg.get_blocks().all(|b| !cfg.block(b).stmts.is_empty()));
    assert!(cfg.block(cb).successor_blocks.contains(&rb.into()));
    let mut has_exceptional_successor = false;
    for i in 0..cfg.blocks.len() as u32 {
        if cfg.block(i).exceptional_successor_blocks().as_ref().map(|v| v.contains(&cb.into())).unwrap_or(false) {
            has_exceptional_successor = true;
        }
    }
    assert!(has_exceptional_successor);
    assert_eq!(cfg.block_order.len(), cfg.blocks.len() - 1);
}

#[test]
fn for_of_iterator_structure() {
    let (reg, arena, cfg) = build_cfg("for (const x of arr) { sum = sum + x; }", &[], 0);
    let mut cond_block: Option<u32> = None;
    for i in 0..cfg.blocks.len() as u32 {
        if cfg.block(i).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::If { .. })) {
            cond_block = Some(i);
        }
    }
    assert!(cond_block.is_some());
    let cond = cond_block.unwrap();
    assert_eq!(cfg.block(cond).successor_blocks.len(), 2);
    let body = cfg.block(cond).successor_blocks[0];
    let exit = cfg.block(cond).successor_blocks[1];
    assert!(cfg.block(body).successor_blocks.contains(&cond.into()));
    assert!(cfg.block(exit).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::ReturnVoid)));
    let mut body_has_cast = false;
    for s in &cfg.block(body).stmts {
        if let StmtKind::Assign { right, .. } = arena.stmt(*s).kind {
            if matches!(arena.value(right), ValueData::CastExpr { .. }) {
                body_has_cast = true;
            }
        }
    }
    assert!(body_has_cast);
    let stmts = &cfg.block(cond).stmts;
    let last = stmts.last().unwrap();
    assert!(matches!(arena.stmt(*last).kind, StmtKind::If { .. }));
    let assign_count = stmts[..stmts.len() - 1].iter().filter(|&&s| matches!(arena.stmt(s).kind, StmtKind::Assign { .. })).count();
    assert!(assign_count >= 2);
    let mut cond_has_next = false;
    for s in &cfg.block(cond).stmts {
        let StmtKind::Assign { right, .. } = arena.stmt(*s).kind else {
            continue;
        };
        let ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(right) else {
            continue;
        };
        if invoke_name(&reg, invoke) == "next" {
            cond_has_next = true;
        }
    }
    assert!(cond_has_next);
    let mut pre_block: Option<u32> = None;
    for p in 0..cfg.blocks.len() as u32 {
        if p == cond || p == body.get() || cfg.block(p).successor_blocks.as_slice() != [cond.into()] {
            continue;
        }
        if block_invokes(&reg, &arena, cfg.block(p), "Symbol.iterator") {
            pre_block = Some(p);
        }
    }
    assert!(pre_block.is_some());
}

#[test]
fn for_in_iterator_structure() {
    let (reg, arena, cfg) = build_cfg("for (const k in obj) { sum = sum + k; }", &[], 0);
    let mut cond_block: Option<u32> = None;
    for i in 0..cfg.blocks.len() as u32 {
        if cfg.block(i).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::If { .. })) {
            cond_block = Some(i);
        }
    }
    assert!(cond_block.is_some());
    let cond = cond_block.unwrap();
    assert_eq!(cfg.block(cond).successor_blocks.len(), 2);
    let body = cfg.block(cond).successor_blocks[0];
    assert!(cfg.block(body).successor_blocks.contains(&cond.into()));
    let mut cond_has_next = false;
    for s in &cfg.block(cond).stmts {
        let StmtKind::Assign { right, .. } = arena.stmt(*s).kind else {
            continue;
        };
        let ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(right) else {
            continue;
        };
        if invoke_name(&reg, invoke) == "next" {
            cond_has_next = true;
        }
    }
    assert!(cond_has_next);
    let mut pre_block: Option<u32> = None;
    for p in 0..cfg.blocks.len() as u32 {
        if p == cond || p == body.get() || cfg.block(p).successor_blocks.as_slice() != [cond.into()] {
            continue;
        }
        if block_invokes(&reg, &arena, cfg.block(p), "Symbol.iterator") {
            pre_block = Some(p);
        }
    }
    assert!(pre_block.is_some());
}

#[test]
fn diag_finally_structure() {
    let case3 = "try { a = 1; } catch (e) { a = 2; } finally { a = 3; } return a;";
    let case4 = "try { a = 1; } finally { a = 3; } return a;";
    for (name, src) in [("CASE3", case3), ("CASE4", case4)] {
        let (_reg, arena, cfg) = build_cfg(src, &[], 0);
        println!("=== {} src = {:?} ===", name, src);
        println!("{} blocks.len() = {}", name, cfg.blocks.len());
        println!("{} block_order = {:?}", name, cfg.block_order);
        println!("{} removed_blocks = {:?}", name, cfg.removed_blocks);
        println!("{} starting_stmt = {:?}", name, cfg.starting_stmt.map(|stmt| stmt.get()));
        for i in 0..cfg.blocks.len() as u32 {
            let block = cfg.block(i);
            println!("{} block {} stmts.len() = {}", name, i, block.stmts.len());
            for s in &block.stmts {
                println!("{} block {} stmt {:?} kind = {:?}", name, i, s, arena.stmt(*s).kind);
            }
            println!("{} block {} successor_blocks = {:?}", name, i, block.successor_blocks);
            println!("{} block {} predecessor_blocks = {:?}", name, i, block.predecessor_blocks);
            println!("{} block {} exceptional_successor_blocks = {:?}", name, i, block.exceptional_successor_blocks());
            println!("{} block {} exceptional_predecessor_blocks = {:?}", name, i, block.exceptional_predecessor_blocks());
            print_finally_block_diagnostics(&arena, &block.stmts, i);
        }
    }
}

#[test]
fn try_catch_finally_structure() {
    let (_reg, arena, cfg) = build_cfg("try { a = 1; } catch (e) { a = 2; } finally { a = 3; } return a;", &[], 0);
    let has_caught = |b: u32| {
        cfg.block(b)
            .stmts
            .iter()
            .any(|&s| matches!(&arena.stmt(s).kind, StmtKind::Assign { right, .. } if matches!(arena.value(*right), ValueData::CaughtExceptionRef { .. })))
    };
    let has_throw = |b: u32| cfg.block(b).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::Throw { .. }));
    let mut catch_block: Option<u32> = None;
    for b in 0..cfg.blocks.len() as u32 {
        if has_caught(b) && !cfg.block(b).successor_blocks.is_empty() {
            catch_block = Some(b);
        }
    }
    assert!(catch_block.is_some());
    let cb = catch_block.unwrap();
    let mut exc_finally_block: Option<u32> = None;
    for b in 0..cfg.blocks.len() as u32 {
        if has_caught(b) && has_throw(b) && cfg.block(b).successor_blocks.is_empty() {
            exc_finally_block = Some(b);
        }
    }
    assert!(exc_finally_block.is_some());
    let ef = exc_finally_block.unwrap();
    assert_ne!(cb, ef);
    assert!(cfg.block(cb).exceptional_successor_blocks().as_ref().map(|v| v.contains(&ef.into())).unwrap_or(false));
    assert!(cfg.block(cb).exceptional_predecessor_blocks().as_ref().map(|v| !v.is_empty()).unwrap_or(false));
    assert!(!cfg.block(cb).successor_blocks.is_empty());
    let fb = cfg.block(cb).successor_blocks[0];
    let mut found_return = false;
    for r in 0..cfg.blocks.len() as u32 {
        if cfg.block(r).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::Return { .. })) && cfg.block(fb).successor_blocks.contains(&r.into()) {
            found_return = true;
        }
    }
    assert!(found_return);
    assert!(cfg.block(fb).predecessor_blocks.contains(&cb.into()));
    assert!(has_throw(ef));
    assert!(cfg.removed_blocks.is_empty());
}

#[test]
fn try_finally_no_catch_structure() {
    let (_reg, arena, cfg) = build_cfg("try { a = 1; } finally { a = 3; } return a;", &[], 0);
    let has_caught = |b: u32| {
        cfg.block(b)
            .stmts
            .iter()
            .any(|&s| matches!(&arena.stmt(s).kind, StmtKind::Assign { right, .. } if matches!(arena.value(*right), ValueData::CaughtExceptionRef { .. })))
    };
    let has_throw = |b: u32| cfg.block(b).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::Throw { .. }));
    let mut exc_finally_block: Option<u32> = None;
    for b in 0..cfg.blocks.len() as u32 {
        if has_caught(b) && has_throw(b) && cfg.block(b).successor_blocks.is_empty() {
            exc_finally_block = Some(b);
        }
    }
    assert!(exc_finally_block.is_some());
    let ef = exc_finally_block.unwrap();
    assert!(cfg.block(ef).exceptional_predecessor_blocks().as_ref().map(|v| !v.is_empty()).unwrap_or(false));
    let tb = cfg.block(ef).exceptional_predecessor_blocks().as_ref().unwrap()[0];
    assert!(!cfg.block(tb).successor_blocks.is_empty());
    let fb = cfg.block(tb).successor_blocks[0];
    let mut found_return = false;
    for r in 0..cfg.blocks.len() as u32 {
        if cfg.block(r).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::Return { .. })) && cfg.block(fb).successor_blocks.contains(&r.into()) {
            found_return = true;
        }
    }
    assert!(found_return);
    assert!(has_throw(ef));
    assert!(cfg.block(ef).predecessor_blocks.is_empty());
}

#[test]
fn conditional_diamond() {
    let (_reg, arena, cfg) = build_cfg("let x = a ? b : c;", &[], 0);
    let mut top: Option<u32> = None;
    for i in 0..cfg.blocks.len() as u32 {
        if cfg.block(i).stmts.iter().any(|&s| matches!(arena.stmt(s).kind, StmtKind::If { .. })) {
            top = Some(i);
        }
    }
    assert!(top.is_some());
    let top = top.unwrap();
    assert_eq!(cfg.block(top).successor_blocks.len(), 2);
    let mut rights: Vec<String> = Vec::new();
    for &succ in &cfg.block(top).successor_blocks {
        assert_eq!(cfg.block(succ).stmts.len(), 1);
        if let StmtKind::Assign { left, right } = arena.stmt(cfg.block(succ).stmts[0]).kind {
            let left_name = match arena.value(left) {
                ValueData::Local(l) => Some(l.name_id),
                _ => None,
            };
            assert_eq!(left_name.map(|id| arena.strings.get(id)), Some("x"));
            let right_name = match arena.value(right) {
                ValueData::Local(l) => Some(l.name_id),
                _ => None,
            };
            let Some(right_name) = right_name else {
                panic!("expected local right");
            };
            rights.push(arena.strings.get(right_name).to_string());
        } else {
            panic!("expected assign");
        }
    }
    let mut has_conditional_dummy = false;
    for i in 0..cfg.blocks.len() as u32 {
        for s in &cfg.block(i).stmts {
            let Some(marker) = arena.stmt_dummy_marker(*s) else {
                continue;
            };
            if marker.starts_with("ConditionalOperator") {
                has_conditional_dummy = true;
            }
        }
    }
    assert!(!has_conditional_dummy);
    let actual: std::collections::BTreeSet<String> = rights.into_iter().collect();
    let expected: std::collections::BTreeSet<String> = ["b".to_string(), "c".to_string()].into_iter().collect();
    assert_eq!(actual, expected);
}

#[test]
fn arrow_in_body_without_declaring_class_falls_back() {
    let src = "const f = () => 1;";
    let mut reg = Registry::new();
    let mut arena = IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let body: Vec<arkanalyzer_parser::ast::NodeId> = ast.children(root);
    let mut cb = CfgBuilder::new();
    cb.build_statement_graph(&body, &ast, &utf16);
    let (_cfg, _, _) = cb.build_cfg(&mut arena, &mut reg, &ast, &utf16, &[], 0);
    assert_eq!(cb.nested_methods.len(), 1);
    assert!(!cb.nested_methods[0].1.blocks.is_empty());
}

fn print_block_invokes(arena: &IrArena, stmts: &[StmtId], name: &str, block_index: u32) {
    for s in stmts {
        let StmtKind::Assign { right, .. } = arena.stmt(*s).kind else {
            continue;
        };
        let ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(right) else {
            continue;
        };
        println!("{} block {} invoke = {:?}", name, block_index, invoke);
    }
}

fn print_finally_block_diagnostics(arena: &IrArena, stmts: &[StmtId], block_index: u32) {
    for s in stmts {
        match arena.stmt(*s).kind {
            StmtKind::Assign { right, .. } => {
                if matches!(arena.value(right), ValueData::CaughtExceptionRef { .. }) {
                    println!("  caughtexception assign in block {}", block_index);
                }
            }
            StmtKind::Throw { op } => println!("  throw in block {} op={}", block_index, op.get()),
            _ => {}
        }
    }
}

fn block_invokes(reg: &Registry, arena: &IrArena, block: &arkanalyzer_core::graph::cfg::BasicBlock, name: &str) -> bool {
    for s in &block.stmts {
        let StmtKind::Assign { right, .. } = arena.stmt(*s).kind else {
            continue;
        };
        let ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(right) else {
            continue;
        };
        if invoke_name(reg, invoke) == name {
            return true;
        }
    }
    false
}
