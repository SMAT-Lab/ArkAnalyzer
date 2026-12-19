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
use arkanalyzer_core::save::dump_file_to_ir;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn dump(project: &Path) -> String {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "t.ts").expect("fixture file");
    dump_file_to_ir(&mut scene, &file)
}

#[test]
fn nested_finally_copies_are_not_duplicated() {
    let ir = dump(&fixture("try_finally"));
    let throws = ir.matches("throw %").count();
    assert_eq!(throws, 2, "each finally needs exactly one exception copy:\n{ir}");
}

#[test]
fn nested_finally_copies_follow_the_typescript_order() {
    let ir = dump(&fixture("try_finally"));
    let inner = ir.find("r = 2").expect("inner finally copy");
    let outer = ir.find("r = 4").expect("outer finally copy");
    assert!(inner < outer, "the inner finally copy comes first in TypeScript:\n{ir}");
}

#[test]
fn a_catch_block_keeps_a_single_successor() {
    let ir = dump(&fixture("try_finally"));
    let guarded = ir.lines().filter(|line| line.trim().starts_with("if ")).count();
    assert_eq!(guarded, 0, "the fixture has no conditional, so nothing may branch:\n{ir}");
}

#[test]
fn a_nested_return_runs_the_outer_finally_first() {
    let ir = dump(&fixture("try_finally_nested_return"));
    let inner = ir.find("r = 2").expect("inner finally");
    let outer = ir.find("r = 3").expect("outer finally");
    let ret = ir.find("return %1").expect("return after both finallys");
    assert!(inner < outer, "the inner finally runs before the outer one:\n{ir}");
    assert!(outer < ret, "the return must not bypass the outer finally:\n{ir}");
    assert_eq!(ir.matches("throw %").count(), 2, "each finally needs one exception copy:\n{ir}");
}

#[test]
fn sibling_tries_run_the_finallys_in_source_order() {
    let ir = dump(&fixture("try_finally_siblings"));
    let first = ir.find("r = 2").expect("first finally");
    let second = ir.find("r = 4").expect("second finally");
    let outer = ir.find("r = 5").expect("outer finally");
    let ret = ir.find("return %2").expect("return after the finallys");
    assert!(first < second && second < outer && outer < ret, "finallys must run in source order before the return:\n{ir}");
    assert_eq!(ir.matches("throw %").count(), 3, "each finally needs one exception copy:\n{ir}");
}

#[test]
fn a_break_out_of_a_try_runs_the_finally_once() {
    let ir = dump(&fixture("try_finally_break"));
    assert!(ir.contains("if i < 1 goto label2 label3"), "the loop branch order must match TypeScript:\n{ir}");
    let try_body = ir.find("r = 1").expect("try body");
    let finally = ir.find("r = 2").expect("finally");
    let ret = ir.find("return r").expect("return after the loop");
    assert!(try_body < finally && finally < ret, "break must pass through the finally:\n{ir}");
    assert!(!ir.contains("= r\n"), "the return must read the variable directly instead of snapshotting it:\n{ir}");
}

#[test]
fn a_try_inside_the_finally_body_runs_before_the_return() {
    let ir = dump(&fixture("try_finally_finally_try"));
    let inner = ir.find("r = 2").expect("inner finally body");
    let outer = ir.find("r = 3").expect("inner try finally");
    let ret = ir.find("return %2").expect("return after the finally body");
    assert!(inner < outer && outer < ret, "the finally body try must complete before the return:\n{ir}");
    assert_eq!(ir.matches("throw %").count(), 3, "each finally needs one exception copy:\n{ir}");
}

#[test]
fn a_continue_out_of_a_catch_merges_the_incrementor_into_the_finally_copy() {
    let ir = dump(&fixture("try_finally_continue"));
    assert!(ir.contains("r = 2\n      i = i + 1"), "the finally copy precedes the incrementor:\n{ir}");
    assert!(!ir.contains("i = i + 1\n      r = 2"), "the incrementor must not run before the finally:\n{ir}");
}
