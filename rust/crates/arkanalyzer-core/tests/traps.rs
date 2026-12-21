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

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/traps");

fn build() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn cfg_records_try_and_catch_regions() {
    let scene = build();
    let mut total = 0usize;
    for (id, cfg) in scene.cfgs.iter().enumerate() {
        for trap in &cfg.traps {
            assert!(!trap.get_try_blocks().is_empty(), "trap {id} must have try blocks");
            assert!(!trap.get_catch_blocks().is_empty(), "trap {id} must have catch blocks");
            for &block in trap.get_try_blocks().iter().chain(trap.get_catch_blocks().iter()) {
                assert!((block as usize) < cfg.blocks.len(), "block {block} out of range in cfg {id}");
            }
            total += 1;
        }
    }
    assert!(total >= 2, "expected at least the catch and nested-catch traps, got {total}");
}

#[test]
fn bodies_carry_the_traps_of_their_cfg() {
    let scene = build();
    let method = scene.get_method_with_name("risky").expect("method risky");
    let body = method.get_body().expect("body");
    let traps = body.get_traps().expect("traps on body");
    assert!(!traps.is_empty());
    let cfg = method.get_cfg(&scene).expect("cfg");
    assert_eq!(traps.len(), cfg.traps.len());
}

#[test]
fn nested_try_regions_are_kept_separately() {
    let scene = build();
    let method = scene.get_method_with_name("nested").expect("method nested");
    let body = method.get_body().expect("body");
    let traps = body.get_traps().expect("traps");
    assert!(traps.len() >= 2, "nested try must record its inner region too: {}", traps.len());
}

#[test]
fn source_printer_renders_try_and_catch_blocks() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    let file = scene.get_file_by_name("project.ts").expect("file");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("try {"), "{source}");
    assert!(source.contains("} catch (e) {"), "{source}");
    assert!(source.contains("console.log('a');"), "{source}");
    assert!(source.contains("console.log(e);"), "{source}");
    assert!(source.contains("console.log('done');"), "{source}");
    assert!(source.matches("try {").count() >= 2, "nested try must stay nested: {source}");
    assert!(source.contains("} catch (inner) {"), "{source}");
    assert!(source.contains("} catch (outer) {"), "{source}");
    assert!(source.contains("console.log(inner);"), "{source}");
    assert!(source.contains("console.log(outer);"), "{source}");
    assert!(source.contains("} finally {"), "catch/finally must stay structural: {source}");
    assert!(source.contains("try {\n    console.log('x');\n  } finally {"), "try/finally without catch: {source}");
    let finally_at = source.find("} finally {").expect("finally");
    let done_at = source.find("console.log('done');").expect("done");
    assert!(finally_at < done_at, "finally body must follow the keyword: {source}");
}
