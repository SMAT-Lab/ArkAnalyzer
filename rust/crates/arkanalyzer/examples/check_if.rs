use arkanalyzer::{Scene, build_scene_config_from_project};

fn main() {
    let mut config = build_scene_config_from_project("../tests/resources/ifds", None, None);
    config.options.enable_built_in = false;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    for class in scene.get_classes() {
        for method in class.get_methods(&scene.registry, true) {
            let Some(cfg_id) = method.get_cfg_id() else { continue };
            let cfg = &scene.cfgs[cfg_id as usize];
            for block in &cfg.blocks {
                for &stmt in &block.stmts {
                    if let arkanalyzer::base::ir::StmtKind::If { condition_expr } = &scene.ir_arena.stmts[stmt as usize].kind {
                        println!(
                            "if in {}.{} cond={:?}",
                            class.get_name(&scene.registry),
                            method.get_name(&scene.registry),
                            scene.ir_arena.values[*condition_expr as usize]
                        );
                        if let arkanalyzer::base::ir::ValueData::ConditionExpr { binop } = &scene.ir_arena.values[*condition_expr as usize] {
                            println!("  op1={:?}", scene.ir_arena.values[binop.op1 as usize]);
                            println!("  op2={:?}", scene.ir_arena.values[binop.op2 as usize]);
                        }
                    }
                }
            }
        }
    }
}
