use arkanalyzer_core::base::ir::ValueData;
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

fn main() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/arkIRTransformer");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    for value in &scene.ir_arena.values {
        if let ValueData::Local(local) = value {
            if local.name == "t" || local.name == "kind" {
                println!("{name} type={} ({})", local.type_id, type_to_string(&scene.registry, local.type_id), name = local.name);
            }
        }
    }
    for id in 0..scene.registry.field_sig_canonicalizer.size() {
        if let Some(sig) = scene.registry.field_sig_canonicalizer.get(id) {
            if sig.field_name == "APP" || sig.field_name == "ATOMIC_SERVICE" {
                println!(
                    "field {} type={} ({}) static={}",
                    sig.field_name,
                    sig.type_id,
                    type_to_string(&scene.registry, sig.type_id),
                    sig.static_flag
                );
            }
        }
    }
}
