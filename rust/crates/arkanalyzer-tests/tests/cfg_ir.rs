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

mod common;

use common::{any_method, build_scene};

#[test]
fn every_method_body_builds_a_cfg() {
    let scene = build_scene();
    let mut checked = 0usize;
    for method in scene.get_methods() {
        let Some(body) = method.get_body() else { continue };
        let cfg_id = body.get_cfg().expect("body cfg");
        let cfg = &scene.cfgs[cfg_id as usize];
        assert!(!cfg.blocks.is_empty());
        assert!(!cfg.get_stmts().is_empty());
        assert!(cfg.starting_stmt.is_some());
        assert!(cfg.get_unreachable_blocks(&scene.ir_arena).is_empty());
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn branch_method_has_two_successors() {
    let scene = build_scene();
    let compute = any_method(&scene, "compute");
    let body = compute.get_body().expect("body");
    let cfg = &scene.cfgs[body.get_cfg().expect("cfg") as usize];
    assert!(cfg.blocks.len() >= 3);
    let branch = cfg.get_stmts().into_iter().find(|stmt| scene.ir_arena.stmt_is_branch(*stmt)).expect("branch stmt");
    assert_eq!(scene.ir_arena.stmt_expected_successor_count(branch), 2);
    let entry = cfg.block(cfg.block_order.get(0).expect("block 0"));
    assert_eq!(entry.successor_blocks.len(), 2);
}

#[test]
fn block_edges_are_symmetric() {
    let scene = build_scene();
    for method in scene.get_methods() {
        let Some(body) = method.get_body() else { continue };
        let Some(cfg_id) = body.get_cfg() else { continue };
        let cfg = &scene.cfgs[cfg_id as usize];
        for block_id in cfg.get_blocks() {
            let block = cfg.block(block_id);
            for successor in &block.successor_blocks {
                assert!(cfg.block(*successor).predecessor_blocks.contains(&block_id), "missing reverse edge {:?}->{:?}", block_id, successor);
            }
            for predecessor in &block.predecessor_blocks {
                assert!(cfg.block(*predecessor).successor_blocks.contains(&block_id), "missing forward edge {:?}->{:?}", predecessor, block_id);
            }
        }
    }
}

#[test]
fn statement_operands_reference_live_values() {
    let scene = build_scene();
    for method in scene.get_methods() {
        let Some(body) = method.get_body() else { continue };
        let Some(cfg_id) = body.get_cfg() else { continue };
        for stmt in scene.cfgs[cfg_id as usize].get_stmts() {
            let mut uses = Vec::new();
            scene.ir_arena.stmt_uses(stmt, &mut uses);
            for value in uses {
                assert!((value.get() as usize) < scene.ir_arena.values.len());
            }
            if let Some(def) = scene.ir_arena.stmt_def(stmt) {
                assert!((def.get() as usize) < scene.ir_arena.values.len());
            }
        }
    }
}

#[test]
fn locals_and_parameters_are_recorded() {
    let scene = build_scene();
    let compute = any_method(&scene, "compute");
    let body = compute.get_body().expect("body");
    let locals: Vec<&str> = body.get_locals().keys(&scene.ir_arena.strings).collect();
    assert!(locals.contains(&"x"));
    assert!(locals.contains(&"y"));
    assert_eq!(compute.get_parameters(&scene.registry).len(), 1);
}
