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
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;

#[test]
fn scene_main_module_ir() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let boundary = scene.registry.first_project_file_sig_id();
    let file = scene.registry.file_sig_canonicalizer.get_model(boundary as usize).unwrap().clone();
    let ir = dump_file_to_ir(&mut scene, &file);
    let expected = "class %dflt {\n  %dflt(): void {\n    label0:\n      this = this: @mainModule/main.ts: %dflt\n      return\n  }\n\n  main(): void {\n    label0:\n      this = this: @mainModule/main.ts: %dflt\n      i = 0\n      return\n  }\n}\n";
    assert_eq!(ir, expected);
}

#[test]
fn namespace_anonymous_object_class_nested_in_namespace_dump() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/nsAnonObject/mainModule");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let fid = scene.registry.first_project_file_sig_id();
    assert!(fid >= 0, "no project file built");
    let file = scene.registry.file_sig_canonicalizer.get_model(fid as usize).expect("project file model").clone();
    let ir = arkanalyzer_core::save::dump_file_to_ir(&mut scene, &file);
    assert!(ir.lines().any(|l| l.starts_with("  object %AC")), "anonymous object class not nested inside namespace:\n{}", ir);
    assert!(!ir.lines().any(|l| l.starts_with("object %AC")), "anonymous object class leaked to file top level:\n{}", ir);
}

#[test]
fn namespace_anonymous_class_number_is_namespace_scoped() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/nsAnonNumbering/mainModule");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let fid = scene.registry.first_project_file_sig_id();
    assert!(fid >= 0, "no project file built");
    let file = scene.registry.file_sig_canonicalizer.get_model(fid as usize).expect("project file model").clone();
    let ir = arkanalyzer_core::save::dump_file_to_ir(&mut scene, &file);
    let n = ir.lines().filter(|l| l.starts_with("  object %AC0$")).count();
    assert_eq!(n, 2, "each namespace should have its own anonymous class counter starting at 0:\n{}", ir);
}

#[test]
fn module_main_entry_resolves_export_alias_component() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/moduleMainEntry");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let start = scene.registry.first_project_file_sig_id();
    assert!(start >= 0, "no project file built");
    let size = scene.registry.file_sig_canonicalizer.size() as i32;
    let mut ir = String::new();
    for id in start..size {
        if let Some(f) = scene.registry.file_sig_canonicalizer.get_model(id as usize).cloned() {
            ir.push_str(&arkanalyzer_core::save::dump_file_to_ir(&mut scene, &f));
        }
    }
    assert!(
        ir.contains("new @moduleMainEntry/alib/Comp.ets: Comp"),
        "export-alias component must resolve to the aliased class (TS parity):\n{}",
        ir
    );
    assert!(!ir.contains("%unk.Alias()"), "export-alias component fell back to staticinvoke:\n{}", ir);
}

#[test]
fn generic_type_literal_constraint_has_declaring_signature() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/genericTypeLiteral/mainModule");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let fid = scene.registry.first_project_file_sig_id();
    assert!(fid >= 0, "no project file built");
    let file = scene.registry.file_sig_canonicalizer.get_model(fid as usize).expect("project file model").clone();
    let ir = arkanalyzer_core::save::dump_file_to_ir(&mut scene, &file);
    assert!(!ir.contains("@%unk/%unk: %AC"), "generic constraint/default type-literal class signature fell back to stub:\n{}", ir);
    assert!(ir.contains("typeliteral %AC0 {"), "empty type-literal class not wired into container (missing declaration):\n{}", ir);
    assert!(ir.contains("Ns.%AC"), "namespace function generic constraint not resolved to declaring namespace:\n{}", ir);
}

#[test]
fn conditional_expr_object_branches_drop_merge_goto() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/condExprTempBranch/mainModule");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let fid = scene.registry.first_project_file_sig_id();
    assert!(fid >= 0, "no project file built");
    let file = scene.registry.file_sig_canonicalizer.get_model(fid as usize).expect("project file model").clone();
    let ir = arkanalyzer_core::save::dump_file_to_ir(&mut scene, &file);
    assert!(ir.contains("return o"), "fixture method not built:\n{}", ir);
    assert!(
        !ir.lines().any(|l| l.trim_start().starts_with("goto label")),
        "conditional-expression object-literal branches should drop merge edge (no standalone goto) when temp replacement fails:\n{}",
        ir
    );
}

#[test]
fn empty_body_for_loop_keeps_incrementor_block() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emptyForLoop/mainModule");
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    let fid = scene.registry.first_project_file_sig_id();
    assert!(fid >= 0, "no project file built");
    let file = scene.registry.file_sig_canonicalizer.get_model(fid as usize).expect("project file model").clone();
    let ir = arkanalyzer_core::save::dump_file_to_ir(&mut scene, &file);
    assert!(ir.contains("i = i + 1"), "empty-body for loop dropped its incrementor:\n{}", ir);
    assert!(
        ir.lines().any(|l| l.contains("if i <") && l.contains("goto label")),
        "empty-body for condition lost its branch targets:\n{}",
        ir
    );
}
