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
use arkanalyzer_core::base::ir::StmtKind;
use arkanalyzer_core::config::SceneConfig;
use std::path::Path;

fn scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/model/field");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn field_initializers_have_no_dummy_statements() {
    let scene = scene();
    let mut checked = 0;
    let fields: Vec<_> = scene
        .get_files()
        .into_iter()
        .flat_map(|file| file.get_classes(&scene.registry))
        .flat_map(|class| class.get_fields(&scene.registry))
        .collect();
    for field in fields {
        for &stmt in field.get_initializer() {
            assert!(
                !matches!(scene.ir_arena.stmt(stmt.into()).kind, StmtKind::Dummy { .. }),
                "Dummy leaked into {}",
                field.get_name(&scene.registry)
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn conditional_initializer_cfgs_are_flattened() {
    let scene = scene();
    let mut flattened = 0;
    for cfg in &scene.cfgs {
        for block in &cfg.blocks {
            let has_dummy = block.stmts.iter().any(|&stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::Dummy { .. }));
            assert!(!has_dummy, "dummy statements must not appear in initializer CFGs");
            let has_if = block.stmts.iter().any(|&stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::If { .. }));
            if has_if && block.successor_blocks.len() <= 1 {
                flattened += 1;
            }
        }
    }
    assert!(flattened > 0, "conditional initializers are flattened like the TypeScript baseline");
}

#[test]
fn initializer_cfgs_reach_the_return_block() {
    let scene = scene();
    let mut found = false;
    for cfg in &scene.cfgs {
        let return_blocks: Vec<usize> = (0..cfg.blocks.len())
            .filter(|&index| cfg.blocks[index].stmts.iter().any(|&stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::ReturnVoid)))
            .collect();
        let Some(&return_index) = return_blocks.last() else {
            continue;
        };
        if cfg.blocks.len() != 1 {
            continue;
        }
        found = true;
        assert_eq!(return_index, 0, "the flattened initializer CFG keeps the return in the single block");
        assert!(cfg.block(0).stmts.iter().any(|&stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::ReturnVoid)));
    }
    assert!(found, "expected a flattened initializer CFG");
}
