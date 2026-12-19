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
    // Ownership lives on the statements themselves; there is no build-phase side map to release.
    let map = cfg.get_stmt_to_block();
    assert_eq!(map.len(), cfg.get_stmts().len());
    assert!(cfg.get_stmts().iter().all(|&stmt| scene.ir_arena.stmt(stmt).common.block().is_some()));
    assert!(cfg.get_stmts().iter().all(|&stmt| cfg.stmt_cfg(&scene.ir_arena, stmt) == Some(cfg.id)));
    assert!(cfg.get_starting_block(&scene.ir_arena).is_some(), "the starting block must survive the build");
}

#[test]
fn get_stmt_to_block_is_fresh_and_reflects_the_current_structure() {
    let mut scene = build_scene();
    let method = scene.get_method_with_name("bar").expect("method");
    let cfg_id = method.get_cfg_id().expect("cfg id") as usize;
    let before = scene.cfgs[cfg_id].get_starting_block(&scene.ir_arena).expect("starting block");
    let first = scene.cfgs[cfg_id].get_stmt_to_block();
    let second = scene.cfgs[cfg_id].get_stmt_to_block();
    assert!(!first.is_empty());
    assert_eq!(first, second);
    assert_eq!(scene.cfgs[cfg_id].get_starting_block(&scene.ir_arena), Some(before));

    let starting = scene.cfgs[cfg_id].starting_stmt.expect("starting stmt");
    let inserted = scene.ir_arena.add_stmt(arkanalyzer_core::base::ir::StmtKind::ReturnVoid);
    assert_eq!(scene.cfgs[cfg_id].insert_after(&mut scene.ir_arena, &[inserted], starting), 1);
    let current = scene.cfgs[cfg_id].get_stmt_to_block();
    assert_eq!(current.get(&inserted), Some(&before));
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
