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

use arkanalyzer::{IrReleaseStats, ModuleBuildOptions, Scene};
use arkanalyzer_core::base::position::FullPosition;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir_with;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn build_modules() -> (Scene, Vec<i32>) {
    let project = repo_root().join("tests/resources/moduleMainEntry");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    let stats = scene.build_scene_by_module(
        &config,
        &ModuleBuildOptions {
            dispose_modules: false,
            ..Default::default()
        },
    );
    let module_ids: Vec<i32> = stats.iter().map(|entry| entry.module_id).collect();
    (scene, module_ids)
}

fn module_named(scene: &Scene, ids: &[i32], name: &str) -> Option<i32> {
    ids.iter().copied().find(|id| scene.get_module(*id).map(|module| module.get_module_name() == name).unwrap_or(false))
}

fn file_ending_with(scene: &Scene, suffix: &str) -> arkanalyzer::ArkFile {
    scene
        .get_files()
        .into_iter()
        .find(|file| file.get_absolute_file_path().ends_with(suffix))
        .unwrap_or_else(|| panic!("fixture must contain {suffix}"))
}

fn file_position_snapshot(scene: &Scene, file: &arkanalyzer::ArkFile) -> Vec<(Option<Vec<FullPosition>>, FullPosition)> {
    let mut positions = Vec::new();
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            let Some(cfg_id) = method.get_cfg_id() else {
                continue;
            };
            for block in &scene.cfgs[cfg_id as usize].blocks {
                positions.extend(
                    block
                        .stmts
                        .iter()
                        .map(|&stmt| (scene.ir_arena.get_operand_original_positions(stmt), scene.ir_arena.get_stmt_invoke_full_position(stmt))),
                );
            }
        }
    }
    positions
}

#[test]
fn dispose_module_releases_models_ir_and_keeps_other_modules() {
    let (mut scene, module_ids) = build_modules();
    let entry = module_named(&scene, &module_ids, "entry").expect("entry module");
    let entry_files: Vec<i32> = scene.get_module(entry).map(|module| module.get_file_sig_ids().to_vec()).unwrap_or_default();
    assert!(!entry_files.is_empty(), "entry module should own files");

    assert!(scene.get_class_with_name("Host").is_some(), "fixture class should be built");
    let retained = file_ending_with(&scene, "alib/Comp.ets");
    let string_type_id = scene.registry.string_type_id();
    let retained_ir_before = dump_file_to_ir_with(&scene, &retained, string_type_id);
    assert!(!retained_ir_before.is_empty());
    let retained_positions_before = file_position_snapshot(&scene, &retained);
    assert!(!retained_positions_before.is_empty());

    let before = scene.memory_usage();
    let before_objects = scene.memory_objects();
    let released = scene.dispose_module(entry);
    assert_eq!(released, entry_files.len(), "every file of the module is released");

    let after = scene.memory_usage();
    assert!(after.models < before.models, "models should shrink: {before:?} -> {after:?}");
    assert!(after.values < before.values, "values should shrink: {before:?} -> {after:?}");
    assert!(after.stmts < before.stmts, "statements should shrink: {before:?} -> {after:?}");
    assert!(after.cfgs < before.cfgs, "cfgs should shrink: {before:?} -> {after:?}");
    assert!(scene.get_class_with_name("Host").is_none(), "released class must not resolve through the name index");
    assert!(scene.get_class_with_name("Comp").is_some(), "other modules stay intact");

    let retained_after = file_ending_with(&scene, "alib/Comp.ets");
    let retained_ir_after = dump_file_to_ir_with(&scene, &retained_after, string_type_id);
    assert_eq!(retained_ir_before, retained_ir_after, "remaining module IR must stay byte-identical");
    assert_eq!(
        retained_positions_before,
        file_position_snapshot(&scene, &retained_after),
        "operand and invoke positions must survive compaction"
    );
    let retained_method = scene
        .get_class_with_name("Comp")
        .expect("retained class")
        .get_methods(&scene.registry, true)
        .into_iter()
        .find(|method| method.get_body().is_some())
        .expect("retained method body");
    assert!(retained_method.get_cfg_id().is_some());
    let retained_cfg = &scene.cfgs[retained_method.get_cfg_id().unwrap() as usize];
    assert!(!retained_cfg.blocks.is_empty(), "retained CFG must keep its blocks");

    let after_objects = scene.memory_objects();
    assert!(
        after_objects.accounted_bytes() < before_objects.accounted_bytes(),
        "live allocations should shrink: {} -> {}",
        before_objects.accounted_bytes(),
        after_objects.accounted_bytes()
    );
    let values_row = after_objects.rows.iter().find(|row| row.name == "ir.values").expect("ir.values row");
    assert_eq!(values_row.count as usize, after.values);
    assert!(scene.ir_arena.values.capacity() < before.values, "value slab capacity should follow the live length");
    assert!(scene.ir_arena.stmts.capacity() < before.stmts, "statement slab capacity should follow the live length");

    assert_eq!(scene.dispose_module(entry), 0, "dispose is idempotent");
    let again = scene.memory_usage();
    assert_eq!(again.models, after.models);
    assert_eq!(again.values, after.values);
    assert_eq!(again.stmts, after.stmts);
    assert_eq!(again.cfgs, after.cfgs);
}

#[test]
fn release_module_ir_drops_arena_but_keeps_models() {
    let (mut scene, module_ids) = build_modules();
    let entry = module_named(&scene, &module_ids, "entry").expect("entry module");
    let before = scene.memory_usage();
    let stats = scene.release_module_ir(entry);
    assert!(stats.methods > 0, "method bodies should be dropped: {stats:?}");
    assert!(stats.cfgs > 0, "cfgs should be dropped: {stats:?}");
    assert!(stats.values > 0, "values should be dropped: {stats:?}");
    assert!(stats.stmts > 0, "stmts should be dropped: {stats:?}");

    let after = scene.memory_usage();
    assert_eq!(after.models, before.models, "release_module_ir only drops IR");
    assert!(after.values < before.values, "{before:?} -> {after:?}");
    assert!(after.stmts < before.stmts, "{before:?} -> {after:?}");
    assert!(after.cfgs < before.cfgs, "{before:?} -> {after:?}");

    let host = scene.get_class_with_name("Host").expect("class model stays");
    let method = host.get_method_with_name(&scene.registry, "m").expect("method model stays");
    assert!(method.get_body().is_none(), "released method body must be gone");
    assert_eq!(scene.release_module_ir(entry), IrReleaseStats::default(), "release is idempotent");

    assert!(scene.dispose_module(entry) > 0, "models can still be disposed after IR release");
    assert!(scene.get_class_with_name("Host").is_none());
    let disposed = scene.memory_usage();
    assert!(disposed.models < after.models);
    assert!(disposed.values <= after.values);
    assert!(disposed.stmts <= after.stmts);
    assert!(disposed.cfgs <= after.cfgs);
}

fn build_project_by_module(project: &Path) -> (Scene, Vec<i32>) {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    let stats = scene.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let module_ids: Vec<i32> = stats.iter().map(|entry| entry.module_id).collect();
    (scene, module_ids)
}

#[test]
fn module_build_dispose_option_releases_ir() {
    let project = repo_root().join("tests/resources/moduleMainEntry");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut kept = Scene::new();
    kept.build_scene_by_module(
        &config,
        &ModuleBuildOptions {
            dispose_modules: false,
            ..Default::default()
        },
    );
    let mut disposed = Scene::new();
    let stats = disposed.build_scene_by_module(
        &config,
        &ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
    );
    assert_eq!(stats.iter().map(|entry| entry.files_disposed).sum::<usize>(), 3);
    let kept_usage = kept.memory_usage();
    let disposed_usage = disposed.memory_usage();
    assert!(disposed_usage.values < kept_usage.values, "{kept_usage:?} -> {disposed_usage:?}");
    assert!(disposed_usage.stmts < kept_usage.stmts, "{kept_usage:?} -> {disposed_usage:?}");
    assert!(disposed_usage.cfgs < kept_usage.cfgs, "{kept_usage:?} -> {disposed_usage:?}");
    assert!(disposed_usage.models < kept_usage.models, "{kept_usage:?} -> {disposed_usage:?}");
    assert_eq!(disposed.get_files().len(), 0);
    assert_eq!(disposed.ir_arena.values.capacity(), disposed.ir_arena.values.len());
    assert_eq!(disposed.ir_arena.stmts.capacity(), disposed.ir_arena.stmts.len());
}

#[test]
fn dispose_all_modules_releases_a_closure_fixture() {
    let project = repo_root().join("tests/resources/localClass");
    let (mut scene, module_ids) = build_project_by_module(&project);
    assert_eq!(module_ids.len(), 1);
    let before = scene.memory_usage();
    let before_objects = scene.memory_objects();
    let released = scene.dispose_all_modules();
    assert!(released > 0, "the fallback project module should own its files");
    let after = scene.memory_usage();
    assert!(after.values < before.values, "values should shrink: {before:?} -> {after:?}");
    assert!(after.stmts < before.stmts, "statements should shrink: {before:?} -> {after:?}");
    assert!(after.cfgs < before.cfgs, "cfgs should shrink: {before:?} -> {after:?}");
    assert!(after.models < before.models, "models should shrink: {before:?} -> {after:?}");
    assert!(scene.get_files().is_empty());
    let after_objects = scene.memory_objects();
    assert!(
        after_objects.accounted_bytes() < before_objects.accounted_bytes(),
        "live allocations should shrink: {} -> {}",
        before_objects.accounted_bytes(),
        after_objects.accounted_bytes()
    );
}

#[test]
fn dispose_all_modules_releases_every_module_once() {
    let (mut scene, module_ids) = build_modules();
    assert!(module_ids.len() >= 2, "fixture should have at least two modules");
    let before = scene.memory_usage();
    let mut released = 0;
    for module_id in &module_ids {
        released += scene.dispose_module(*module_id);
    }
    assert!(released > 0, "dispose_all should release files");
    let after = scene.memory_usage();
    assert!(after.models < before.models);
    assert!(after.values < before.values, "IR arena should shrink: {before:?} -> {after:?}");
    assert!(after.stmts < before.stmts, "statement arena should shrink: {before:?} -> {after:?}");
    assert!(after.cfgs < before.cfgs, "cfg liveness should shrink: {before:?} -> {after:?}");
    for module_id in &module_ids {
        assert_eq!(scene.dispose_module(*module_id), 0);
    }
    let after_all = scene.memory_usage();
    assert!(after_all.values < before.values, "project values should be gone: {before:?} -> {after_all:?}");
    assert!(after_all.stmts < before.stmts, "project statements should be gone: {before:?} -> {after_all:?}");
    assert!(after_all.cfgs < before.cfgs, "project CFGs should be gone: {before:?} -> {after_all:?}");
    assert!(after_all.models < before.models, "project models should be gone: {before:?} -> {after_all:?}");
    assert_eq!(after_all.values, 65, "only the shared SDK IR should remain: {after_all:?}");
    assert_eq!(after_all.cfgs, 8, "only the shared SDK CFGs should remain: {after_all:?}");
    assert_eq!(scene.dispose_all_modules(), 0, "nothing left to release");
    assert_eq!(scene.get_files().len(), 0);
    let objects = scene.memory_objects();
    assert_eq!(objects.rows.iter().find(|row| row.name == "ir.values").expect("ir.values row").count as usize, after_all.values);
    assert_eq!(scene.ir_arena.values.capacity(), scene.ir_arena.values.len(), "freed value slab must release its allocation");
    assert_eq!(scene.ir_arena.stmts.capacity(), scene.ir_arena.stmts.len(), "freed statement slab must release its allocation");
}
