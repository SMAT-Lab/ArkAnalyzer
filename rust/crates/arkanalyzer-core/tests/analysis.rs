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
use arkanalyzer_core::dataflow::reaching_def::compute_reaching_definitions;
use arkanalyzer_core::graph::vfg::build_vfg;
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene.build_def_use_chains();
    scene
}

#[test]
fn vfg_has_nodes_and_edges_for_flow_code() {
    let scene = build();
    let graph = build_vfg(&scene);
    assert!(graph.node_count() > 0);
    assert!(graph.edge_count() > 0);
    let dot = graph.dump_dot();
    assert!(dot.starts_with("digraph \"VFG\" {"), "{dot}");
    assert!(dot.trim_end().ends_with('}'));
}

#[test]
fn reaching_definitions_fixpoint_over_a_branch() {
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "branch.ts").expect("branch.ts");
    let mut checked = 0;
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            let Some(body) = method.get_body() else { continue };
            let Some(cfg_id) = body.get_cfg() else { continue };
            let cfg = &scene.cfgs[cfg_id as usize];
            let result = compute_reaching_definitions(&scene.ir_arena, &scene.registry, cfg);
            let merge_block = (0..cfg.blocks.len() as u32).find(|&block| cfg.blocks[block as usize].predecessor_blocks.len() > 1);
            if let Some(merge) = merge_block {
                let incoming = result.get_in(merge.into());
                assert!(!incoming.is_empty(), "merge block must have reaching definitions");
                let defs: Vec<String> = incoming.iter().map(|&stmt| scene.ir_arena.stmt_to_string(&scene.registry, stmt, 0)).collect();
                assert!(defs.iter().all(|text| !text.is_empty()), "{defs:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "expected at least one merge block");
}

#[test]
fn empty_scene_has_empty_vfg() {
    let scene = Scene::new();
    let graph = build_vfg(&scene);
    assert_eq!(graph.node_count(), 0);
    assert_eq!(graph.edge_count(), 0);
}
