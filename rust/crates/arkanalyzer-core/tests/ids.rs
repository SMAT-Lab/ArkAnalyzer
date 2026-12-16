use arkanalyzer_core::base::ids::{MethodId, StmtId, TypeId};
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

#[test]
fn id_newtypes_round_trip_and_do_not_mix() {
    let stmt = StmtId::from(7u32);
    let method = MethodId::new(7);
    assert_eq!(u32::from(stmt), 7);
    assert_eq!(u32::from(method), 7);
    let raw: u32 = stmt.into();
    assert_eq!(raw, 7);
}

#[test]
fn type_id_segments_match_is_unclear() {
    assert!(TypeId::new(0).is_unclear());
    assert!(!TypeId::new(0).is_formal());
    assert!(TypeId::new(3).is_formal());
    assert!(!TypeId::new(3).is_temp());
    let temp = TypeId::new(arkanalyzer_core::common::consts::TEMP_TYPE_BASE + 1);
    assert!(temp.is_temp());
    assert!(temp.is_unclear());
    assert!(!temp.is_formal());
}

#[test]
fn scene_get_type_accepts_both_id_forms() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let class = scene.get_class_with_name("Foo").expect("class");
    let field = class.get_fields(&scene.registry).into_iter().next().expect("field");
    let raw = field.get_type_id(&scene.registry);
    assert_eq!(scene.get_type(raw).is_some(), scene.get_type(TypeId::from(raw)).is_some());
    assert!(scene.get_type(TypeId::from(raw)).is_some());
}
