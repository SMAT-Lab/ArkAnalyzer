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
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");

fn build_project(project: &str) -> Scene {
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

fn temp_project(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("arkan-import-cache-it-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::canonicalize(&root).unwrap()
}

fn write_project_file(root: &std::path::Path, relative: &str, text: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

#[test]
fn iter_stmts_matches_get_stmts_in_block_order() {
    let scene = build_project(FIXTURE);
    let mut non_empty = 0usize;
    for cfg in &scene.cfgs {
        let expected = cfg.get_stmts();
        let collected: Vec<_> = cfg.iter_stmts().collect();
        assert_eq!(collected, expected);
        let reversed: Vec<_> = cfg.iter_stmts().rev().collect();
        assert_eq!(reversed, expected.iter().rev().copied().collect::<Vec<_>>());
        non_empty += usize::from(!expected.is_empty());
    }
    assert!(non_empty > 0, "fixture built no non-empty CFGs");
}

#[test]
fn iter_stmts_of_empty_cfg_is_empty() {
    let cfg = Cfg::new();
    assert!(cfg.get_stmts().is_empty());
    assert!(cfg.iter_stmts().next().is_none());
    assert!(cfg.iter_stmts().next_back().is_none());
}

#[test]
fn repeated_scene_builds_keep_cross_file_imports_resolved() {
    let mut first = build_project(FIXTURE);
    let first_ir = dump(&mut first, "base.ts");
    let mut second = build_project(FIXTURE);
    let second_ir = dump(&mut second, "base.ts");
    assert!(first_ir.contains("Animal.move(number)"), "first build lost imported superclass resolution:\n{first_ir}");
    assert_eq!(first_ir, second_ir);
}

#[test]
fn forward_relative_import_resolves_after_later_file_is_indexed() {
    let root = temp_project("forward");
    write_project_file(&root, "a.ts", "import { B } from './b';\nexport class A {\n    make(): B {\n        return new B();\n    }\n}\n");
    write_project_file(&root, "b.ts", "export class B {\n    value: number = 1;\n}\n");
    let project_name = root.file_name().unwrap().to_string_lossy().to_string();
    let mut scene = build_project(&root.to_string_lossy());
    let ir = dump(&mut scene, "a.ts");
    assert!(ir.contains(&format!("new @{project_name}/b.ts: B")), "forward import did not resolve after b.ts was indexed:\n{ir}");
    let _ = std::fs::remove_dir_all(&root);
}
