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

use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::model::ark_export::{ExportInfo, ExportRef};
use arkanalyzer_core::model::ark_import::ImportInfo;
use std::path::Path;

fn exports_scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/exports");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn file_named(scene: &Scene, name: &str) -> arkanalyzer_core::model::ark_file::ArkFile {
    scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}

#[test]
fn interned_import_strings_share_the_arena_table() {
    let scene = exports_scene();
    let file = file_named(&scene, "exportSample.ts");
    let infos = file.get_import_infos();
    let dfs = infos.iter().find(|info| info.get_import_clause_name() == "dfs").expect("dfs import");
    let something = infos.iter().find(|info| info.get_import_clause_name() == "something").expect("something import");
    assert_eq!(dfs.get_from(), Some("./else"));
    assert_eq!(something.get_from(), Some("./else"));
    assert!(dfs.import_from.as_ref().expect("dfs from").ptr_eq(something.import_from.as_ref().expect("something from")));
    assert!(scene.ir_arena.strings.find("./else").is_some(), "import_from must live in the arena string table");
    let (key, info) = file.import_infos.get_key_value("dfs").expect("dfs key");
    assert!(key.ptr_eq(&info.import_clause_name), "the map key must reuse the entry string");
}

#[test]
fn interned_export_strings_share_the_arena_table() {
    let scene = exports_scene();
    let file = file_named(&scene, "from/exportAllFromOtherFile.ts");
    let mut shared: Vec<_> = file.export_infos.values().filter(|info| info.get_from() == Some("./exportAllFromThisFile")).collect();
    assert_eq!(shared.len(), 2);
    shared.sort_by_key(|info| info.get_export_clause_name().starts_with("newName"));
    assert!(shared[0].export_from.as_ref().expect("from").ptr_eq(shared[1].export_from.as_ref().expect("from")));
    assert!(scene.ir_arena.strings.find("./exportAllFromThisFile").is_some());
    let (key, info) = file.export_infos.get_key_value("newName").expect("newName key");
    assert!(key.ptr_eq(&info.export_clause_name), "the map key must reuse the entry string");
}

#[test]
fn import_and_export_entries_stay_compact() {
    assert_eq!(std::mem::size_of::<ImportInfo>(), 88, "ImportInfo holds four interned shared strings");
    assert_eq!(std::mem::size_of::<ExportInfo>(), 96, "ExportInfo holds four interned shared strings and a compact ExportRef");
    assert_eq!(std::mem::size_of::<ExportRef>(), 16, "ExportRef::Local shares an interned string");
    assert_eq!(std::mem::size_of::<Option<ExportRef>>(), 16);
}
