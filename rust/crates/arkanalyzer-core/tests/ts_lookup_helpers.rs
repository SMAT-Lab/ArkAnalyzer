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

use arkanalyzer_core::base::r#type::TypeData;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::cfg::BasicBlock;
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::model::ark_body::ArkBody;
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::registry::Registry;
use arkanalyzer_core::scene::Scene;

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn build(name: &str) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&fixture(name), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn file_and_namespace_name_lookups_reach_nested_classes() {
    let scene = build("query");
    let reg = &scene.registry;
    let file = scene.get_files().into_iter().next().expect("project file");

    let baz = file.get_class_with_name(reg, "Baz").expect("top-level class by name");
    assert_eq!(baz.get_name(reg), "Baz");
    let foo = file.get_class_with_name(reg, "Foo").expect("class in a namespace by name");
    assert_eq!(foo.get_name(reg), "Foo");

    assert_eq!(file.get_top_class_count(), 2, "%dflt + Baz");
    assert_eq!(file.get_top_class_count(), file.get_classes(reg).len());
    let baz_id = baz.get_class_sig_id();
    assert!(file.has_top_class_with_id(baz_id as u32));
    assert_eq!(file.get_top_class_by_id(reg, baz_id as u32).map(|c| c.get_name(reg)), Some("Baz".to_string()));
    assert_eq!(file.get_class(reg, baz_id).map(|c| c.get_name(reg)), Some("Baz".to_string()));
    assert!(file.get_class(reg, foo.get_class_sig_id()).is_none(), "Foo is not a top-level class of the file");

    let namespace = file.get_namespace_with_name(reg, "ns").expect("namespace by name");
    let ns_id = namespace.get_namespace_sig_id();
    assert_eq!(file.get_top_namespace_count(), file.get_namespaces(reg).len());
    assert!(file.get_top_namespace_count() >= 1);
    assert!(file.has_top_namespace_with_id(ns_id as u32));
    assert_eq!(file.get_top_namespace_by_id(reg, ns_id as u32).map(|n| n.get_name(reg)), Some("ns".to_string()));
    assert_eq!(file.get_namespace(reg, ns_id).map(|n| n.get_name(reg)), Some("ns".to_string()));

    assert_eq!(namespace.get_top_class_count(), namespace.get_classes(reg).len());
    assert!(namespace.get_top_class_count() >= 1);
    assert!(namespace.has_top_class_with_id(foo.get_class_sig_id() as u32));
    assert!(namespace.get_top_class_by_id(reg, foo.get_class_sig_id() as u32).is_some());
    assert!(namespace.get_class(reg, foo.get_class_sig_id()).is_some());
    assert!(namespace.get_class_with_name(reg, "Foo").is_some());
    assert!(namespace.get_all_classes_under_this_namespace(reg).iter().any(|c| c.get_name(reg) == "Foo"));
    assert!(!namespace.get_all_methods_under_this_namespace(reg).is_empty());
    assert!(namespace.get_all_namespaces_under_this_namespace(reg).is_empty());
    assert!(namespace.get_line() > 0);
    assert!(namespace.get_column() >= 0);
    assert!(!namespace.get_line_col_pairs().is_empty());
}

#[test]
fn file_source_text_lookup_slices_by_position() {
    let scene = build("query");
    let reg = &scene.registry;
    let file = scene.get_files().into_iter().next().expect("project file");
    let baz = file.get_class_with_name(reg, "Baz").expect("class");
    let position = baz.get_origin_full_position().expect("class position");
    let text = file.get_source_text_by_full_position(&position).expect("source text");
    assert!(text.contains("class Baz"), "sliced source text was: {text}");
    assert!(file.get_source_text_by_full_position(&baz.get_origin_full_position().unwrap().clone()).is_some());
}

#[test]
fn import_and_export_lookups_match_clause_names() {
    let scene = build("moduleMainEntry");
    let reg = &scene.registry;
    let file = scene.get_files().into_iter().find(|file| file.get_absolute_file_path().ends_with("index.ets")).expect("entry file");
    let import = file.get_import_info_by("Alias").expect("import by clause name");
    assert_eq!(import.import_clause_name.as_str(), "Alias");
    let export = file.get_export_info_by(reg, "Host").expect("export by clause name");
    assert_eq!(export.export_clause_name.as_str(), "Host");

    let namespaces = build("nsAnonNumbering");
    let ns_file = namespaces.get_files().into_iter().next().expect("ns file");
    assert!(ns_file.get_export_info_by(&namespaces.registry, "A").is_some());
    assert!(ns_file.get_export_info_by(&namespaces.registry, "A.missing").is_none());
}

#[test]
fn scene_helpers_expose_languages_and_entry_points() {
    let scene = build("scene");
    let languages = scene.get_file_languages();
    assert!(!languages.is_empty());
    assert!(languages.iter().any(|(path, language)| path.ends_with("main.ts") && *language >= 0));
    assert!(scene.has_main_method());
    let entry_points = scene.get_entry_points();
    assert!(!entry_points.is_empty());
    assert!(entry_points.windows(2).all(|pair| pair[0] <= pair[1]), "entry points stay sorted");
}

#[test]
fn class_generic_type_getters_resolve_ids_to_type_data() {
    let mut reg = Registry::new();
    let mut class = ArkClass::new(0, None);
    assert!(class.get_generics_types(&reg).is_none());
    assert!(class.get_real_types(&reg).is_none());
    class.set_generic_type_ids(Some(vec![reg.number_type_id()]));
    class.set_real_type_ids(Some(vec![reg.string_type_id()]));
    assert!(matches!(class.get_generics_types(&reg).as_deref(), Some([TypeData::Number])));
    assert!(matches!(class.get_real_types(&reg).as_deref(), Some([TypeData::String])));
}

#[test]
fn view_tree_wrappers_build_from_class_and_method() {
    let scene = build("viewtree/project");
    let reg = &scene.registry;
    let class = scene.get_classes().into_iter().find(|class| class.get_name(reg) == "Page").expect("Page component class");
    assert!(class.get_view_tree(&scene).get_root().is_some());
    assert!(class.has_view_tree(&scene));
    let method = class.get_methods(reg, false).into_iter().find(|method| method.get_name(reg) == "build").expect("build method");
    assert!(method.get_view_tree(&scene).get_root().is_some());
    assert!(method.has_view_tree(&scene));

    let plain = build("query");
    let plain_reg = &plain.registry;
    let baz = plain.get_files()[0].get_class_with_name(plain_reg, "Baz").expect("plain class");
    assert!(!baz.has_view_tree(&plain), "a class without a build method has no view tree");
    let qux = baz.get_methods(plain_reg, false).into_iter().find(|method| method.get_name(plain_reg) == "qux").expect("qux method");
    assert!(!qux.has_view_tree(&plain));
}

#[test]
fn basic_block_remove_predecessor_block_at_and_alias_helpers() {
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let mut cfg = Cfg::new();
    let a = cfg.add_block(&mut arena, BasicBlock::new());
    let b = cfg.add_block(&mut arena, BasicBlock::new());
    cfg.link_basic_block(a, b);
    assert_eq!(cfg.block(b).predecessor_blocks.as_slice().len(), 1);
    assert!(cfg.block_mut(b).remove_predecessor_block_at(0));
    assert!(cfg.block(b).predecessor_blocks.as_slice().is_empty());
    assert!(!cfg.block_mut(b).remove_predecessor_block_at(0));

    let mut reg = Registry::new();
    let mut body = ArkBody::default();
    assert!(body.get_alias_type_by_name(&reg, "T").is_none());
    assert!(body.get_alias_type_map_ids().is_none());
    body.set_alias_type("T", reg.number_type_id(), 0);
    assert!(matches!(body.get_alias_type_by_name(&reg, "T"), Some(TypeData::Number)));
    assert!(body.get_alias_type_map_ids().is_some_and(|map| map.contains_key("T")));
    assert!(body.get_alias_type_by_name(&reg, "missing").is_none());
}
