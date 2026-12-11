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
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for field in class.get_fields(&scene.registry) {
                for &stmt in field.get_initializer() {
                    assert!(
                        !matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::Dummy { .. }),
                        "Dummy leaked into {}",
                        field.get_name(&scene.registry)
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn conditional_initializer_cfgs_split_into_branches() {
    let scene = scene();
    let mut if_blocks = 0;
    for cfg in &scene.cfgs {
        for block in &cfg.blocks {
            let has_if = block.stmts.iter().any(|&stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::If { .. }));
            if has_if {
                if_blocks += 1;
                assert_eq!(block.successor_blocks.len(), 2, "an if block must branch into two successors");
            }
        }
    }
    assert!(if_blocks > 0, "the fixture has conditional initializers");
}

#[test]
fn branch_blocks_reach_the_return_block() {
    let scene = scene();
    let mut found = false;
    for cfg in &scene.cfgs {
        for block in &cfg.blocks {
            let has_return = block.stmts.iter().any(|&stmt| matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::ReturnVoid));
            if !has_return || cfg.blocks.len() < 4 {
                continue;
            }
            found = true;
            assert!(!block.predecessor_blocks.is_empty(), "the return block must be reachable");
        }
    }
    assert!(found, "expected a split conditional CFG");
}
