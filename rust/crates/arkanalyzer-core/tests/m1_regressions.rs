use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn dump(scene: &mut Scene, name: &str) -> String {
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("missing file {name}"));
    dump_file_to_ir(scene, &file)
}

#[test]
fn object_literal_accessors_are_parsed_as_methods() {
    let mut scene = build();
    let ir = dump(&mut scene, "fields.ts");
    assert!(ir.contains("get accessor(): string"), "{ir}");
    assert!(ir.contains("set accessor("), "{ir}");
    assert!(!ir.contains("\n  get\n"), "{ir}");
}

#[test]
fn private_field_declarations_drop_the_marker() {
    let mut scene = build();
    let ir = dump(&mut scene, "fields.ts");
    assert!(ir.contains("private static userCount: number"), "{ir}");
    assert!(ir.contains("User.[static]userCount") || ir.contains("[static]userCount = 0"), "{ir}");
    assert!(!ir.contains("static #userCount: number"), "{ir}");
}

#[test]
fn reading_an_accessor_becomes_a_getter_invoke() {
    let mut scene = build();
    let ir = dump(&mut scene, "fields.ts");
    assert!(ir.contains("Get-accessor()"), "{ir}");
}

#[test]
fn super_calls_resolve_to_the_parent_declaration() {
    let mut scene = build();
    let ir = dump(&mut scene, "base.ts");
    assert!(ir.contains("instanceinvoke super.<@project/base.ts: Animal.move(number)>"), "{ir}");
}

#[test]
fn inherited_fields_resolve_to_the_declaring_class() {
    let mut scene = build();
    let ir = dump(&mut scene, "base.ts");
    assert!(ir.contains("<@project/base.ts: Account.id>"), "{ir}");
    assert!(!ir.contains("User.id"), "{ir}");
}

#[test]
fn export_equals_is_rendered_as_a_default_export() {
    let mut scene = build();
    let ir = dump(&mut scene, "equals.ts");
    assert!(ir.contains("export {MathUtils as default};"), "{ir}");
}

#[test]
fn export_star_expands_class_members() {
    let mut scene = build();
    let ir = dump(&mut scene, "reexport.ts");
    assert!(ir.contains("export {ZipCodeValidator};"), "{ir}");
    assert!(ir.contains("export {ZipCodeValidator as mainValidator};"), "{ir}");
}

#[test]
fn dynamic_import_members_resolve_to_module_fields() {
    let mut scene = build();
    let ir = dump(&mut scene, "dynamic.ts");
    assert!(ir.contains("ptrinvoke import"), "{ir}");
    assert!(ir.contains("@project/mod.ts:"), "{ir}");
    assert!(!ir.contains("%unk.ZipCodeValidator"), "{ir}");
}

#[test]
fn project_namespace_variables_are_not_modelled_as_fields() {
    let mut scene = build();
    let ir = dump(&mut scene, "namespace.ts");
    assert!(ir.contains("namespace Caser"), "{ir}");
    assert!(!ir.contains("localRegex: @built-in"), "{ir}");
}

#[test]
fn starting_block_is_always_available() {
    let mut scene = build();
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "base.ts").expect("base.ts");
    let mut checked = 0;
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            let Some(body) = method.get_body() else {
                continue;
            };
            let Some(cfg_id) = body.get_cfg() else {
                continue;
            };
            let cfg = &scene.cfgs[cfg_id as usize];
            assert!(cfg.get_starting_block().is_some(), "method {} has no starting block", method.get_name(&scene.registry));
            checked += 1;
        }
    }
    assert!(checked > 0);
}
