use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn scene_locates_files_by_signature_path_and_name() {
    let scene = build_scene();
    let path = format!("{PROJECT}/project.ts");
    let file = scene.get_file_by_path(&path).expect("file by absolute path");
    assert_eq!(scene.get_file_by_path("project.ts").expect("file by suffix").get_file_sig_id(), file.get_file_sig_id());
    assert_eq!(scene.get_file_by_name("project.ts").expect("file by name").get_file_sig_id(), file.get_file_sig_id());

    let signature = file.get_file_signature(&scene.registry).clone();
    assert_eq!(scene.get_file_by_sig(&signature).expect("file by signature").get_file_sig_id(), file.get_file_sig_id());
    assert!(scene.get_file_by_path("missing.ts").is_none());
}

#[test]
fn scene_locates_classes_methods_and_namespaces_by_name() {
    let scene = build_scene();
    let class = scene.get_class_with_name("Foo").expect("class Foo");
    let method = scene.get_method_with_name("bar").expect("method bar");
    let namespace = scene.get_namespace_with_name("ns").expect("namespace ns");

    let file = scene.get_file_by_name("project.ts").expect("file");
    assert_eq!(class.get_declaring_ark_file(&scene.registry).expect("class file").get_file_sig_id(), file.get_file_sig_id());
    assert_eq!(method.get_declaring_ark_class(&scene.registry).expect("method class").get_class_sig_id(), class.get_class_sig_id());
    assert_eq!(method.get_declaring_ark_file(&scene.registry).expect("method file").get_file_sig_id(), file.get_file_sig_id());
    assert_eq!(namespace.get_declaring_ark_file(&scene.registry).expect("namespace file").get_file_sig_id(), file.get_file_sig_id());
}

#[test]
fn scene_resolves_type_ids() {
    let scene = build_scene();
    let class = scene.get_class_with_name("Foo").expect("class");
    let field = class.get_fields(&scene.registry).into_iter().next().expect("field");
    let type_id = field.get_type_id(&scene.registry);
    assert!(matches!(scene.get_type(type_id), Some(arkanalyzer_core::base::r#type::TypeData::Number)));
    assert!(scene.get_type(u32::MAX).is_none());
}

#[test]
fn models_expose_source_text_from_the_declaring_file() {
    let scene = build_scene();
    let file = scene.get_file_by_name("project.ts").expect("file");
    assert!(file.get_source_code().is_none(), "source is dropped when not retained");
    let code = file.load_code().expect("file code");
    assert!(code.contains("class Foo"));

    let class = scene.get_class_with_name("Foo").expect("class");
    assert!(class.get_code(&scene.registry).expect("class code").contains("class Foo"));

    let method = scene.get_method_with_name("bar").expect("method");
    assert!(method.get_code(&scene.registry).expect("method code").contains("return this.field"));

    let namespace = scene.get_namespace_with_name("ns").expect("namespace");
    assert!(namespace.get_code(&scene.registry).expect("namespace code").contains("namespace ns"));
}

#[test]
fn method_resolves_its_cfg_and_the_starting_block_survives_the_build() {
    let scene = build_scene();
    let method = scene.get_method_with_name("bar").expect("method");
    let cfg = method.get_cfg(&scene).expect("cfg");
    assert!(!cfg.blocks.is_empty());
    assert!(cfg.stmt_to_block.is_empty(), "the build releases the statement index");
    assert!(cfg.get_starting_block().is_some(), "the starting block must survive the build");
}

#[test]
fn rebuilding_the_statement_index_restores_per_statement_lookups() {
    let mut scene = build_scene();
    let method = scene.get_method_with_name("bar").expect("method");
    let cfg_id = method.get_cfg_id().expect("cfg id") as usize;
    let before = scene.cfgs[cfg_id].get_starting_block().expect("starting block");
    scene.cfgs[cfg_id].rebuild_stmt_maps();
    let cfg = &scene.cfgs[cfg_id];
    assert!(!cfg.stmt_to_block.is_empty());
    assert_eq!(cfg.get_starting_block(), Some(before));
}

#[test]
fn class_name_index_covers_every_registered_class() {
    let mut scene = build_scene();
    scene.rebuild_class_name_index();
    let mut registered = 0usize;
    for id in 0..scene.registry.class_sig_canonicalizer.size() {
        if scene.registry.class_sig_canonicalizer.get_model(id).is_some() {
            registered += 1;
        }
    }
    let indexed: usize = scene.class_name_index.values().map(|ids| ids.len()).sum();
    assert_eq!(indexed, registered);
    assert!(scene.class_ids_by_name("Foo").is_some());
}
