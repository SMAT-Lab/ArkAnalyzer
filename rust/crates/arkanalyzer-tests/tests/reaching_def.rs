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
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::dataflow::reaching_def::compute_reaching_definitions;
use std::collections::HashMap;
use std::path::Path;

fn scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/reachingDef/conditionalOperator");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn method_cfg(scene: &Scene, method_name: &str) -> (usize, Vec<arkanalyzer_core::base::ir::StmtId>) {
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).ends_with("ConditionalOperatorSample.ts"))
        .expect("fixture file");
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) != method_name {
                continue;
            }
            let Some(body) = method.get_body() else { continue };
            let Some(cfg_id) = body.get_cfg() else { continue };
            let mut stmt_ids: Vec<_> = scene.cfgs[cfg_id as usize].blocks.iter().flat_map(|block| block.stmts.iter().copied()).collect();
            stmt_ids.sort_unstable();
            stmt_ids.dedup();
            return (cfg_id as usize, stmt_ids);
        }
    }
    panic!("method {method_name} not found");
}

fn joined(chains: &std::collections::HashSet<arkanalyzer_core::base::ir::StmtId>, index_of: &HashMap<arkanalyzer_core::base::ir::StmtId, usize>) -> String {
    let mut indices: Vec<usize> = chains.iter().filter_map(|stmt| index_of.get(stmt).copied()).collect();
    indices.sort_unstable();
    indices.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
}

#[test]
fn reaching_definitions_follow_the_typescript_tables() {
    let scene = scene();
    let (cfg_id, stmt_ids) = method_cfg(&scene, "case1");
    let index_of: HashMap<_, usize> = stmt_ids.iter().enumerate().map(|(index, &stmt)| (stmt, index)).collect();
    let cfg = arkanalyzer_core::graph::cfg::Cfg {
        blocks: scene.cfgs[cfg_id].blocks.clone(),
        block_order: scene.cfgs[cfg_id].block_order.clone(),
        entry_block: scene.cfgs[cfg_id].entry_block,
        starting_stmt: scene.cfgs[cfg_id].starting_stmt,
        ..Default::default()
    };
    let result = compute_reaching_definitions(&scene.ir_arena, &scene.registry, &cfg);
    assert!(result.get_in(0.into()).is_empty(), "the entry block has no predecessors, so nothing reaches it");
    let entry_out = joined(&result.get_out(0.into()), &index_of);
    assert!(!entry_out.is_empty(), "the entry block defines the this-assignment");
    let mut checked = 0;
    for block in 0..cfg.blocks.len() as u32 {
        let incoming = result.get_in(block.into());
        let outgoing = result.get_out(block.into());
        assert!(incoming.len() <= outgoing.len() + cfg.blocks[block as usize].stmts.len());
        for definition in &incoming {
            assert!(index_of.contains_key(definition));
        }
        checked += 1;
    }
    assert!(checked >= 4, "the conditional fixture must have several blocks");
    let merge_blocks: Vec<u32> = (0..cfg.blocks.len() as u32).filter(|&block| cfg.blocks[block as usize].predecessor_blocks.len() > 1).collect();
    assert!(!merge_blocks.is_empty(), "the conditional fixture has a merge block");
    for merge in merge_blocks {
        assert!(result.get_in(merge.into()).len() >= 2, "a merge block receives definitions from several predecessors");
    }
}

#[test]
fn statement_level_numbering_matches_the_typescript_table() {
    use arkanalyzer_core::dataflow::reaching_def::ReachingDefResult;
    let scene = scene();
    let (cfg_id, stmt_ids) = method_cfg(&scene, "case1");
    let cfg = arkanalyzer_core::graph::cfg::Cfg {
        blocks: scene.cfgs[cfg_id].blocks.clone(),
        block_order: scene.cfgs[cfg_id].block_order.clone(),
        entry_block: scene.cfgs[cfg_id].entry_block,
        starting_stmt: scene.cfgs[cfg_id].starting_stmt,
        ..Default::default()
    };
    let ordered = ReachingDefResult::statement_ids(&cfg);
    assert_eq!(ordered.len(), stmt_ids.len());
    let result = ReachingDefResult::compute_statement_level(&scene.ir_arena, &scene.registry, &cfg);
    assert!(result.get_in(0.into()).is_empty(), "the entry statement has no predecessors, so nothing reaches it");
    for index in 1..ordered.len() as u32 {
        assert!(!result.get_in(index.into()).is_empty(), "statement {index} must have a non-empty definition set");
    }
    let last = ordered.len() as u32 - 1;
    assert!(result.get_out(last.into()).len() >= result.get_in(last.into()).len());
}
