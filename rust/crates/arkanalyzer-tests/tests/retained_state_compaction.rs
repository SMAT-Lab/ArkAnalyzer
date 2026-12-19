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

use arkanalyzer::{ModuleBuildOptions, Scene};
use arkanalyzer_core::base::r#type::TypeData;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::registry::signature_canonicalizer::SignatureModelCanonicalizer;
use arkanalyzer_core::utils::canonicalizer::CanonKey;
use std::path::{Path, PathBuf};

#[derive(Clone)]
struct TestKey(u32);

impl CanonKey for TestKey {
    fn get_hash_code(&self) -> u32 {
        self.0
    }
    fn equals(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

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

#[test]
fn model_slots_compact_after_archive_and_remove_without_changing_ids() {
    let mut table: SignatureModelCanonicalizer<TestKey, u32> = SignatureModelCanonicalizer::new();
    let ids: Vec<usize> = (0..4).map(|value| table.get_or_create_id(&TestKey(value))).collect();
    for (slot, &id) in ids.iter().enumerate() {
        table.set_model(id, (slot + 10) as u32);
    }
    let before = table.model_buffer_bytes();
    assert_eq!(table.model_span().0, 4);
    assert!(table.archive_model(ids[1]), "archiving a live model succeeds");
    assert!(!table.archive_model(ids[1]), "a second archive of the same id is a no-op");
    table.remove_model(ids[3]);
    assert_eq!(table.model_span().0, 2, "the live list only holds live rows");
    assert_eq!(table.get_live_model(ids[1]), None);
    assert_eq!(table.get_model(ids[1]), Some(&11), "archive lookup keeps the original id");
    assert_eq!(table.get_live_model(ids[0]), Some(&10));
    assert_eq!(table.get_model(ids[2]), Some(&12));
    assert_eq!(table.get_model(ids[3]), None);
    let mut live = Vec::new();
    table.for_each_model(|model| live.push(*model));
    assert_eq!(live, vec![10, 12]);
    let mut archived = Vec::new();
    table.for_each_archived_model(|model| archived.push(*model));
    assert_eq!(archived, vec![11]);
    assert_eq!(table.archived_count(), 1);
    assert!(table.archived_buffer_bytes() > 0);
    table.shrink_to_fit();
    assert!(table.model_buffer_bytes() < before, "hole slots are gone from the live slab");

    table.set_model(ids[0], 20);
    assert_eq!(table.get_live_model(ids[0]), Some(&20), "replacement by id lands on the compact slot");
    let added = table.get_or_create_id(&TestKey(4));
    assert_eq!(added, 4, "new ids keep following the canonical signature list");
    table.set_model(added, 14);
    assert_eq!(table.get_live_model(added), Some(&14));
    table.set_model(ids[1], 21);
    assert_eq!(table.get_live_model(ids[1]), Some(&21), "a live model shadows the archived one by id");
    assert!(table.archive_model(ids[1]));
    assert_eq!(table.get_live_model(ids[1]), None);
    assert_eq!(table.get_model(ids[1]), Some(&21), "archiving replaces the archived payload for that id");
    assert_eq!(table.model_span().0, 3);
}

#[test]
fn archive_rows_report_durable_bindings_outside_live_rows() {
    let (mut scene, module_ids) = build_modules();
    let before = scene.memory_objects();
    assert!(before.archived_rows.is_empty(), "nothing is archived before a dispose");
    let entry = module_named(&scene, &module_ids, "entry").expect("entry module");
    assert!(scene.dispose_module(entry) > 0);
    let after = scene.memory_objects();
    let class_row = after.archived_rows.iter().find(|row| row.name == "archive.class").expect("archive.class row");
    assert_eq!(class_row.count as usize, scene.get_archived_classes().len());
    assert!(after.archived_bytes() > 0, "durable bindings are accounted separately");
    assert_eq!(
        after.accounted_bytes(),
        after.rows.iter().map(|row| row.slab_bytes + row.heap_bytes).sum::<u64>(),
        "archived rows stay out of the live accounted total"
    );
    assert!(after.accounted_bytes() < before.accounted_bytes(), "live rows still shrink after a dispose");
}

#[test]
fn archived_class_methods_stay_addressable_after_name_maps_are_released() {
    let (mut scene, module_ids) = build_modules();
    let entry = module_named(&scene, &module_ids, "entry").expect("entry module");
    assert!(scene.dispose_module(entry) > 0);
    let archived = scene.get_archived_classes();
    assert!(!archived.is_empty());
    let mut total_ids = 0usize;
    let mut total_methods = 0usize;
    for class in &archived {
        let ids = class.get_method_ids(&scene.registry, true);
        let methods = class.get_methods(&scene.registry, true);
        assert_eq!(ids.len(), methods.len(), "method ids and models agree for archived class {}", class.get_name(&scene.registry));
        for method in &methods {
            let name = method.get_name(&scene.registry);
            let static_lookup = method.is_static();
            let found = if static_lookup {
                class.get_static_method_with_name(&scene.registry, &name)
            } else {
                class.get_method_with_name(&scene.registry, &name)
            };
            assert!(found.is_some(), "by-name lookup still resolves {name} on archived class {}", class.get_name(&scene.registry));
            let found_ref = if static_lookup {
                class.get_static_method_ref_with_name(&scene.registry, &name)
            } else {
                class.get_method_ref_with_name(&scene.registry, &name)
            };
            assert!(found_ref.is_some(), "borrowed by-name lookup still resolves {name}");
        }
        total_ids += ids.len();
        total_methods += methods.len();
    }
    assert!(total_ids > 0, "the disposed module must keep its methods addressable");
    assert_eq!(total_ids, total_methods);
}

#[test]
fn dispose_retires_only_unreferenced_temp_method_signatures() {
    let (mut scene, module_ids) = build_modules();
    let entry = module_named(&scene, &module_ids, "entry").expect("entry module");
    let before_total = scene.registry.temp_method_sig_canonicalizer.total_registered();
    let before_live = scene.registry.temp_method_sig_canonicalizer.live_count();
    assert!(scene.dispose_module(entry) > 0);
    let canonicalizer = &scene.registry.temp_method_sig_canonicalizer;
    assert_eq!(canonicalizer.total_registered(), before_total, "issued temp ids stay stable");
    assert!(canonicalizer.live_count() <= before_live, "retirement never adds rows");
    assert_eq!(canonicalizer.list_span().0, canonicalizer.live_count(), "the payload list only holds live rows");

    for value in &scene.ir_arena.values {
        let temp_id = match value {
            arkanalyzer_core::base::ir::ValueData::InstanceInvokeExpr { invoke, .. }
            | arkanalyzer_core::base::ir::ValueData::StaticInvokeExpr { invoke }
            | arkanalyzer_core::base::ir::ValueData::PtrInvokeExpr { invoke, .. } => invoke.temp_method_sig_id,
            _ => None,
        };
        if let Some(id) = temp_id {
            assert!(canonicalizer.get_ref(id as usize).is_some(), "live invoke temp id {id} must stay resolvable");
        }
    }
    let mut check_type = |ty: &TypeData| {
        if let TypeData::Function { temp_sig_id, .. } | TypeData::Closure { temp_sig_id, .. } | TypeData::LexicalEnv { temp_sig_id, .. } = ty {
            if let Some(id) = temp_sig_id {
                assert!(canonicalizer.get_ref(*id as usize).is_some(), "live type temp id {id} must stay resolvable");
            }
        }
    };
    scene.registry.type_canonicalizer.for_each_formal(&mut check_type);
    scene.registry.type_canonicalizer.for_each_temp(&mut check_type);
}
