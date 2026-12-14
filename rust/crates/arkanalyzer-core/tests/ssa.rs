use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::dominance::{DominanceFinder, DominanceTree};
use arkanalyzer_core::scene::Scene;
use arkanalyzer_core::transform::ssa::transform_to_ssa;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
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
            assert_eq!(preorder[0], cfg.entry_block.get());
            for &block in preorder.iter().skip(1) {
                assert!(finder.get_idom(block).is_some(), "every non-entry block has an immediate dominator");
                assert!(finder.is_dominated(block, cfg.entry_block.get()));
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
            let source = &scene.cfgs[cfg_id as usize];
            let mut cfg = arkanalyzer_core::graph::cfg::Cfg {
                blocks: source.blocks.clone(),
                block_order: source.block_order.clone(),
                entry_block: source.entry_block,
                starting_stmt: source.starting_stmt,
                ..arkanalyzer_core::graph::cfg::Cfg::default()
            };
            let result = transform_to_ssa(&mut cfg, &mut scene.ir_arena);
            assert!(!result.phi_blocks.is_empty(), "the branch must need phi nodes");
            assert!(result.renamed_locals > 0, "locals must be versioned");
            for (&block, locals) in &result.phi_blocks {
                assert!(!locals.is_empty());
                let first = arena_phi_count(&scene, &cfg, block);
                assert!(first >= locals.len(), "each phi local must add a phi statement");
                inserted += locals.len();
            }
        }
    }
    assert!(inserted > 0);
}

fn arena_phi_count(scene: &Scene, cfg: &arkanalyzer_core::graph::cfg::Cfg, block: u32) -> usize {
    cfg.blocks[block as usize]
        .stmts
        .iter()
        .filter(|&&stmt| {
            matches!(&scene.ir_arena.stmt(stmt).kind, arkanalyzer_core::base::ir::StmtKind::Assign { right, .. }
                if matches!(scene.ir_arena.value(*right), arkanalyzer_core::base::ir::ValueData::PhiExpr { .. }))
        })
        .count()
}
