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
use arkanalyzer_core::module_builder::discover_project_modules;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn stmt_pool_len(scene: &Scene) -> u64 {
    scene.memory_objects().vec_holes.into_iter().find(|hole| hole.name == "cfg.stmt_pool").map(|hole| hole.len).unwrap_or(0)
}

fn live_block_stmt_count(scene: &Scene) -> u64 {
    scene.cfgs.iter().map(|cfg| cfg.blocks.iter().map(|block| block.stmts.len() as u64).sum::<u64>()).sum()
}

#[test]
fn dispose_compaction_rebuilds_the_sealed_cfg_stmt_pool() {
    let project = repo_root().join("tests/resources/moduleMainEntry");
    let project = project.to_string_lossy().to_string();
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    for module in discover_project_modules(std::path::Path::new(&project)) {
        scene.register_module(module);
    }
    scene.build_module_dep_graph();
    scene.assign_files_to_modules();
    let before_pool = stmt_pool_len(&scene);
    assert!(before_pool > 0, "the build seals block statements into the scene pool");
    assert_eq!(before_pool, live_block_stmt_count(&scene));
    let released = scene.dispose_all_modules();
    assert!(released > 0, "the module fixture must release files");
    let after_pool = stmt_pool_len(&scene);
    let live = live_block_stmt_count(&scene);
    assert!(after_pool > 0, "surviving blocks still point into the rebuilt pool");
    assert_eq!(after_pool, live, "the rebuilt pool covers exactly the surviving block statements");
    assert!(after_pool < before_pool, "compaction must release the stale pool slots");
    let stmt_count = scene.ir_arena.stmts.len() as u32;
    for cfg in &scene.cfgs {
        for block in &cfg.blocks {
            for &stmt in block.stmts.as_slice() {
                assert!(stmt.get() < stmt_count, "block slices must be remapped to live statement ids");
            }
        }
    }
}
