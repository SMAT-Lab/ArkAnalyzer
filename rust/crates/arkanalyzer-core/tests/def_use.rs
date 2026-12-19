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

use arkanalyzer_core::base::ir::StmtKind;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn def_use_chains_link_uses_to_definitions() {
    let mut scene = build();
    let method_chains = collect(&mut scene, "flow.ts");
    let combine = method_chains.get("combine").cloned().unwrap_or_default();
    assert_eq!(combine.len(), 4, "combine should expose four def-use chains");
    let string_type_id = scene.registry.string_type_id();
    let mut rendered: Vec<String> = combine
        .iter()
        .map(|chain| {
            format!(
                "{}|{}",
                scene.ir_arena.value_to_string(&scene.registry, chain.value.into(), string_type_id),
                scene.ir_arena.stmt_to_string(&scene.registry, chain.def.into(), string_type_id)
            )
        })
        .collect();
    rendered.sort();
    assert!(rendered.iter().any(|entry| entry.starts_with("first|first = instanceinvoke")), "{rendered:?}");
    assert!(rendered.iter().any(|entry| entry.starts_with("second|second = first + 1")), "{rendered:?}");
}

#[test]
fn def_use_chains_are_consistent_with_the_ir() {
    let mut scene = build();
    let method_chains = collect(&mut scene, "flow.ts");
    let mut checked = 0;
    for chains in method_chains.values() {
        for chain in chains {
            let StmtKind::Assign { left, .. } = scene.ir_arena.stmt(chain.def.into()).kind else {
                panic!("a def statement must be an assignment");
            };
            assert_eq!(left, chain.value.into());
            assert_ne!(scene.ir_arena.stmt_def(chain.r#use.into()), Some(chain.value.into()));
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn def_use_chains_walk_predecessor_blocks() {
    let mut scene = build();
    let method_chains = collect(&mut scene, "flow.ts");
    let cross = method_chains.get("cross").cloned().unwrap_or_default();
    assert!(!cross.is_empty(), "cross should expose at least one chain");
    let string_type_id = scene.registry.string_type_id();
    let def_texts: Vec<String> = cross.iter().map(|chain| scene.ir_arena.stmt_to_string(&scene.registry, chain.def.into(), string_type_id)).collect();
    assert!(def_texts.iter().any(|text| text.starts_with("box = parameter0")), "{def_texts:?}");
}

fn collect(scene: &mut Scene, file_name: &str) -> std::collections::HashMap<String, Vec<arkanalyzer_core::base::def_use_chain::DefUseChain>> {
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == file_name).expect("flow.ts");
    let mut result: std::collections::HashMap<String, Vec<arkanalyzer_core::base::def_use_chain::DefUseChain>> = std::collections::HashMap::new();
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            let Some(body) = method.get_body() else {
                continue;
            };
            let Some(cfg_id) = body.get_cfg() else {
                continue;
            };
            scene.cfgs[cfg_id as usize].build_def_use_chains(&scene.ir_arena, &mut scene.registry);
            let chains = scene.cfgs[cfg_id as usize].def_use_chains.clone();
            result.entry(method.get_name(&scene.registry)).or_default().extend(chains);
        }
    }
    result
}

#[test]
fn scene_level_helper_builds_every_chain() {
    let mut scene = build();
    scene.infer_types(1);
    scene.build_def_use_chains();
    let total: usize = scene.cfgs.iter().map(|cfg| cfg.get_def_use_chains().len()).sum();
    assert!(total > 0);
    let before = total;
    scene.build_def_use_chains();
    let rebuilt: usize = scene.cfgs.iter().map(|cfg| cfg.get_def_use_chains().len()).sum();
    assert_eq!(before, rebuilt, "rebuilding must not duplicate chains");
}
