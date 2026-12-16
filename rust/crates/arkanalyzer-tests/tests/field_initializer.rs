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
fn field_initializers_are_attached_without_dummy_statements() {
    let scene = scene();
    let mut checked = 0;
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for field in class.get_fields(&scene.registry) {
                let initializer = field.get_initializer();
                if initializer.is_empty() {
                    continue;
                }
                for &stmt in initializer {
                    assert!(
                        !matches!(scene.ir_arena.stmt(stmt).kind, StmtKind::Dummy { .. }),
                        "a Dummy statement leaked into the initializer of {}",
                        field.get_name(&scene.registry)
                    );
                }
                let last = *initializer.last().expect("initializer");
                assert!(
                    matches!(scene.ir_arena.stmt(last).kind, StmtKind::Assign { .. }),
                    "the last initializer statement must be an assignment, got {}",
                    scene.ir_arena.stmt_to_string(&scene.registry, last, 0)
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "at least one field must expose an initializer");
}
