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

use arkanalyzer_core::base::ir::{StmtKind, ValueData, ValueId};
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::graph::dominance::{DominanceFinder, DominanceTree};
use arkanalyzer_core::model::ark_body::ArkBody;
use arkanalyzer_core::scene::Scene;
use arkanalyzer_core::transform::ssa::{SsaResult, transform_body, transform_to_ssa};

const SSA_EXPECT: &str = "this#0 = this: @ssa/main.ts: %dflt
v#1 = 3
a#2 = undefined
if v#1 > 0
a#3 = 10
a#4 = phi(a#3, a#5)
return a#4
a#5 = -10";

const SSA_LOOP_EXPECT: &str = "cond#0 = parameter0: boolean
this#1 = this: @ssa_loop/main.ts: %dflt
a#2 = 1
if cond#0 != 0
%0#3 = phi(%0#4)
%0#4 = a#2
return a#2";

const SSA_MULTI_EXPECT: &str = "cond#0 = parameter0: boolean
this#1 = this: @ssa_multi/main.ts: %dflt
a#2 = 1
b#3 = 2
if cond#0 != 0
a#4 = 10
b#5 = 20
b#6 = phi(b#5, b#10)
a#7 = phi(a#4, a#9)
%0#8 = a#7 + b#6
return %0#8
a#9 = 30
b#10 = 40";

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn build_fixture(name: &str) -> Scene {
    let project = format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn clone_cfg(source: &Cfg) -> Cfg {
    Cfg {
        blocks: source.blocks.clone(),
        block_order: source.block_order.clone(),
        entry_block: source.entry_block,
        starting_stmt: source.starting_stmt,
        ..Cfg::default()
    }
}

fn transform_fixture(scene: &mut Scene, file_name: &str, method_name: &str) -> (ArkBody, Cfg, SsaResult) {
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == file_name)
        .unwrap_or_else(|| panic!("missing file {file_name}"));
    let mut found = None;
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) != method_name {
                continue;
            }
            let Some(mut body) = method.get_body().cloned() else {
                continue;
            };
            let Some(cfg_id) = body.get_cfg() else {
                continue;
            };
            let mut cfg = clone_cfg(&scene.cfgs[cfg_id as usize]);
            let result = transform_body(&mut body, &mut cfg, &mut scene.ir_arena);
            found = Some((body, cfg, result));
        }
    }
    found.unwrap_or_else(|| panic!("missing method {method_name}"))
}

fn ssa_text(scene: &mut Scene, cfg: &Cfg) -> String {
    let string_type = scene.registry.string_type_id();
    cfg.get_stmts()
        .iter()
        .map(|&stmt| scene.ir_arena.stmt_to_string(&scene.registry, stmt, string_type))
        .collect::<Vec<_>>()
        .join("\n")
}

fn local_name(scene: &Scene, local: ValueId) -> &str {
    match scene.ir_arena.value(local) {
        ValueData::Local(data) => scene.ir_arena.strings.get(data.name_id),
        _ => panic!("value is not a local"),
    }
}

#[test]
fn dominance_tree_is_rooted_at_the_entry_block() {
    let scene = build();
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "branch.ts").expect("branch.ts");
    let mut checked = 0;
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            let Some(body) = method.get_body() else { continue };
            let Some(cfg_id) = body.get_cfg() else { continue };
            let cfg = &scene.cfgs[cfg_id as usize];
            let finder = DominanceFinder::new(cfg);
            let tree = DominanceTree::new(&finder, cfg);
            let preorder = tree.get_preorder();
            assert!(!preorder.is_empty());
            assert_eq!(preorder[0], cfg.entry_block.get().into());
            for &block in preorder.iter().skip(1) {
                assert!(finder.get_idom(block).is_some(), "every non-entry block has an immediate dominator");
                assert!(finder.is_dominated(block, cfg.entry_block.get().into()));
            }
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn ssa_inserts_phi_nodes_at_merge_blocks() {
    let mut scene = build();
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "branch.ts").expect("branch.ts");
    let mut inserted = 0;
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) != "classify" {
                continue;
            }
            let Some(body) = method.get_body() else { continue };
            let Some(cfg_id) = body.get_cfg() else { continue };
            let mut cfg = clone_cfg(&scene.cfgs[cfg_id as usize]);
            let result = transform_to_ssa(&mut cfg, &mut scene.ir_arena);
            assert!(!result.phi_blocks.is_empty(), "the branch must need phi nodes");
            assert!(result.renamed_locals > 0, "locals must be versioned");
            for (&block, locals) in &result.phi_blocks {
                assert!(!locals.is_empty());
                let first = arena_phi_count(&scene, &cfg, block.into());
                assert!(first >= locals.len(), "each phi local must add a phi statement");
                inserted += locals.len();
            }
        }
    }
    assert!(inserted > 0);
}

#[test]
fn ssa_matches_mainline_golden_for_main_ts() {
    let mut scene = build_fixture("ssa");
    let (body, cfg, result) = transform_fixture(&mut scene, "main.ts", "ssa");
    assert_eq!(ssa_text(&mut scene, &cfg), SSA_EXPECT);
    assert_eq!(result.renamed_locals, 6);
    assert_eq!(result.phi_blocks.len(), 1, "only the merge block receives a phi");
    let phi_locals: Vec<&Vec<String>> = result.phi_blocks.values().collect();
    assert_eq!(phi_locals, [&vec!["a".to_string()]]);

    let locals: Vec<String> = body.get_locals().keys(&scene.ir_arena.strings).map(str::to_string).collect();
    assert_eq!(locals, ["this", "v", "a", "this#0", "v#1", "a#2", "a#3", "a#4", "a#5"]);
    for (renamed, original) in [("this#0", "this"), ("v#1", "v"), ("a#2", "a"), ("a#3", "a"), ("a#4", "a"), ("a#5", "a")] {
        let local_id = *body.get_locals().get(&scene.ir_arena.strings, renamed).unwrap_or_else(|| panic!("missing renamed local {renamed}"));
        let value = ValueId::from(local_id);
        let ValueData::Local(data) = scene.ir_arena.value(value) else {
            panic!("{renamed} must be a local");
        };
        assert_eq!(data.type_id, 0, "{renamed} uses the unknown type like mainline new Local()");
        let origin = scene.ir_arena.local_original_value(value).unwrap_or_else(|| panic!("{renamed} has no original value"));
        assert_eq!(local_name(&scene, origin), original);
    }
    for original in ["this", "v", "a"] {
        let local_id = *body.get_locals().get(&scene.ir_arena.strings, original).unwrap_or_else(|| panic!("missing original local {original}"));
        let ValueData::Local(_) = scene.ir_arena.value(ValueId::from(local_id)) else {
            panic!("{original} must be a local");
        };
        assert!(
            scene.ir_arena.local_original_value(ValueId::from(local_id)).is_none(),
            "original local {original} must not be re-pointed"
        );
    }
}

#[test]
fn ssa_phi_args_and_arg_blocks_follow_predecessor_order() {
    let mut scene = build_fixture("ssa");
    let (_body, cfg, _result) = transform_fixture(&mut scene, "main.ts", "ssa");
    let phi_stmt = cfg
        .get_stmts()
        .into_iter()
        .find(|&stmt| matches!(&scene.ir_arena.stmt(stmt).kind, StmtKind::Assign { right, .. } if matches!(scene.ir_arena.value(*right), ValueData::PhiExpr(_))))
        .expect("phi statement");
    let StmtKind::Assign { left, right } = &scene.ir_arena.stmt(phi_stmt).kind else {
        panic!("phi statement must be an assignment");
    };
    assert_eq!(local_name(&scene, *left), "a#4");
    let ValueData::PhiExpr(phi) = scene.ir_arena.value(*right) else {
        panic!("phi assignment must use a PhiExpr");
    };
    let arg_names: Vec<&str> = phi.args.iter().map(|&arg| local_name(&scene, arg)).collect();
    assert_eq!(arg_names, ["a#3", "a#5"]);
    let mapped: Vec<(&str, u32)> = phi.arg_to_block.iter().map(|&(arg, block)| (local_name(&scene, arg), block.get())).collect();
    assert_eq!(mapped, [("a#3", 1), ("a#5", 2)]);
}

#[test]
fn ssa_matches_mainline_single_argument_phi_pruning() {
    let mut scene = build_fixture("ssa_loop");
    let (_body, cfg, result) = transform_fixture(&mut scene, "main.ts", "loop");
    assert_eq!(ssa_text(&mut scene, &cfg), SSA_LOOP_EXPECT);
    assert_eq!(result.renamed_locals, 5);
    let phi_locals: Vec<&Vec<String>> = result.phi_blocks.values().collect();
    assert_eq!(
        phi_locals,
        [&vec!["%0".to_string()]],
        "mainline removes one-argument phis from the insertion set but leaves their statement in the block"
    );
}

#[test]
fn ssa_places_phis_in_reverse_creation_order_with_predecessor_args() {
    let mut scene = build_fixture("ssa_multi");
    let (_body, cfg, result) = transform_fixture(&mut scene, "main.ts", "multi");
    assert_eq!(ssa_text(&mut scene, &cfg), SSA_MULTI_EXPECT);
    assert_eq!(result.renamed_locals, 11);
    let phi_locals: Vec<&Vec<String>> = result.phi_blocks.values().collect();
    assert_eq!(phi_locals, [&vec!["b".to_string(), "a".to_string()]]);
}

fn arena_phi_count(scene: &Scene, cfg: &arkanalyzer_core::graph::cfg::Cfg, block: u32) -> usize {
    cfg.blocks[block as usize]
        .stmts
        .iter()
        .filter(|&&stmt| {
            matches!(&scene.ir_arena.stmt(stmt).kind, arkanalyzer_core::base::ir::StmtKind::Assign { right, .. }
                if matches!(scene.ir_arena.value(*right), arkanalyzer_core::base::ir::ValueData::PhiExpr(_)))
        })
        .count()
}
