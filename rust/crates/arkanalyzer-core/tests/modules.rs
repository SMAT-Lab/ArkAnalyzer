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

use arkanalyzer_core::graph::module_dep_graph::{DEPENDENCY_TYPE_DEPENDENCIES, DEPENDENCY_TYPE_DEV_DEPENDENCIES, ModuleDepGraph};
use arkanalyzer_core::model::ark_module::{ArkModule, LOAD_STATE_BODIES, LOAD_STATE_NOT_LOADED, MODULE_TYPE_OH_MODULES, MODULE_TYPE_PROJECT};
use arkanalyzer_core::module_builder::{build_module_dep_graph, discover_project_modules};
use std::path::Path;

fn project_dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/modules/project"))
}

#[test]
fn discovers_modules_from_the_build_profile() {
    let modules = discover_project_modules(project_dir());
    assert_eq!(modules.len(), 2);
    let names: Vec<&str> = modules.iter().map(|module| module.get_module_name()).collect();
    assert_eq!(names, vec!["entry", "library"]);
    let packages: Vec<&str> = modules.iter().map(|module| module.get_package_name()).collect();
    assert_eq!(packages, vec!["@ohos/entry", "@ohos/library"]);
    for module in &modules {
        assert!(module.get_module_path().ends_with("/entry") || module.get_module_path().ends_with("/library"));
        assert!(module.get_module_path().starts_with('/'), "module paths must be absolute");
        assert_eq!(module.get_module_type(), MODULE_TYPE_PROJECT);
        assert_eq!(module.get_load_state(), LOAD_STATE_NOT_LOADED);
    }
    let entry = modules.iter().find(|module| module.get_module_name() == "entry").expect("entry module");
    assert_eq!(entry.get_unresolved_dependencies().len(), 1);
    assert_eq!(entry.get_unresolved_dependencies().get("@ohos/library").map(String::as_str), Some("file:../library"));
}

#[test]
fn falls_back_to_a_single_project_module() {
    let empty = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/modules/empty"));
    let modules = discover_project_modules(empty);
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].get_module_type(), MODULE_TYPE_PROJECT);
}

#[test]
fn builds_module_dependency_edges_and_topological_order() {
    let graph = build_module_dep_graph(project_dir());
    assert_eq!(graph.get_module_count(), 2);
    assert_eq!(graph.get_edge_count(), 1);
    assert!(!graph.has_cycle());
    let entry_id = graph.try_get_node_id(&module_path("entry")).expect("entry");
    let library_id = graph.try_get_node_id(&module_path("library")).expect("library");
    assert_eq!(graph.get_succ_module_ids(entry_id), vec![library_id]);
    assert_eq!(graph.get_pred_module_ids(library_id), vec![entry_id]);
    assert_eq!(graph.get_edge_type(entry_id, library_id), Some(DEPENDENCY_TYPE_DEPENDENCIES));
    assert!(graph.has_dependency_edge(entry_id, library_id));
    assert_eq!(graph.get_topo_order(), Some(vec![entry_id, library_id]));
}

#[test]
fn detects_dependency_cycles() {
    let mut graph = ModuleDepGraph::new();
    graph.add_module(0, ArkModule::new("/a"));
    graph.add_module(1, ArkModule::new("/b"));
    graph.add_dependency_edge(0, 1, DEPENDENCY_TYPE_DEPENDENCIES);
    graph.add_dependency_edge(1, 0, DEPENDENCY_TYPE_DEV_DEPENDENCIES);
    assert!(graph.has_cycle());
    assert_eq!(graph.get_topo_order(), None);
    assert_eq!(graph.get_cycle_modules(), vec![0, 1]);
    assert_eq!(graph.get_scc_groups().len(), 1);
    assert_eq!(graph.get_scc_groups()[0], vec![0, 1]);
    graph.remove_dependency_edge(1, 0);
    assert!(!graph.has_cycle());
    assert_eq!(graph.get_topo_order(), Some(vec![0, 1]));
}

#[test]
fn module_tags_encode_load_state_and_type() {
    let mut module = ArkModule::new("/mod");
    assert_eq!(module.get_tags(), 0);
    module.set_load_state(LOAD_STATE_BODIES);
    module.set_module_type(MODULE_TYPE_OH_MODULES);
    assert_eq!(module.get_load_state(), LOAD_STATE_BODIES);
    assert_eq!(module.get_module_type(), MODULE_TYPE_OH_MODULES);
    module.set_load_state(LOAD_STATE_NOT_LOADED);
    assert_eq!(module.get_load_state(), LOAD_STATE_NOT_LOADED);
    assert_eq!(module.get_module_type(), MODULE_TYPE_OH_MODULES);
    assert!(!module.is_loaded());
    module.add_file(7);
    module.add_file(7);
    module.add_file(9);
    assert_eq!(module.get_file_count(), 2);
}

fn module_path(name: &str) -> String {
    let mut path = project_dir().to_string_lossy().to_string();
    if !path.ends_with('/') {
        path.push('/');
    }
    path.push_str(name);
    path
}

fn build_scene(project: &Path) -> arkanalyzer_core::scene::Scene {
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn scene_registers_modules_and_links_dependencies() {
    let mut scene = arkanalyzer_core::scene::Scene::new();
    for module in discover_project_modules(project_dir()) {
        scene.register_module(module);
    }
    assert_eq!(scene.get_module_count(), 2);
    let entry_path = module_path("entry");
    let entry_id = scene.get_module_id_by_path(&entry_path).expect("entry id");
    assert_eq!(scene.get_module_by_path(&entry_path).map(|module| module.get_module_name()), Some("entry"));
    assert_eq!(scene.get_module_id_by_path("/nope"), None);
    let graph = scene.build_module_dep_graph();
    assert_eq!(graph.get_edge_count(), 1);
    let library_path = module_path("library");
    let library_id = scene.get_module_id_by_path(&library_path).expect("library id");
    assert_eq!(scene.module_topo_order(), Some(vec![entry_id, library_id]));
    let _ = library_id;
}

#[test]
fn registering_the_same_module_twice_keeps_one_entry() {
    let mut scene = arkanalyzer_core::scene::Scene::new();
    let modules = discover_project_modules(project_dir());
    let first = scene.register_module(modules[0].clone());
    let mut renamed = modules[0].clone();
    renamed.set_module_name("renamed");
    let second = scene.register_module(renamed);
    assert_eq!(first, second);
    assert_eq!(scene.get_module_count(), 1);
    assert_eq!(scene.get_module(second).map(|module| module.get_module_name()), Some("renamed"));
}

#[test]
fn files_are_assigned_to_the_longest_matching_module() {
    let mut scene = build_scene(project_dir());
    let file_count = scene.get_files().len();
    assert!(file_count >= 2, "fixture must build project files");
    for module in discover_project_modules(project_dir()) {
        scene.register_module(module);
    }
    scene.build_module_dep_graph();
    let assigned = scene.assign_files_to_modules();
    assert_eq!(assigned, file_count);
    let mut per_module: Vec<usize> = scene.modules.iter().map(|module| module.get_file_count()).collect();
    per_module.sort_unstable();
    assert!(per_module.iter().all(|&count| count > 0), "{per_module:?}");
    assert_eq!(per_module.iter().sum::<usize>(), file_count);
    assert!(scene.modules.iter().all(|module| module.get_load_state() == LOAD_STATE_BODIES));
}

#[test]
fn disposing_a_module_releases_its_files() {
    let mut scene = build_scene(project_dir());
    for module in discover_project_modules(project_dir()) {
        scene.register_module(module);
    }
    scene.build_module_dep_graph();
    scene.assign_files_to_modules();
    let library_id = scene.get_module_id_by_path(&module_path("library")).expect("library id");
    let library_files = scene.get_module(library_id).map(|module| module.get_file_count()).unwrap_or(0);
    assert!(library_files > 0);
    let before = scene.get_files().len();
    let released = scene.dispose_module(library_id);
    assert_eq!(released, library_files);
    assert_eq!(scene.get_files().len(), before - released);
    let module = scene.get_module(library_id).expect("module still registered");
    assert_eq!(module.get_file_count(), 0);
    assert_eq!(module.get_load_state(), LOAD_STATE_NOT_LOADED);
    assert_eq!(scene.dispose_module(library_id), 0);
    let remaining = scene.dispose_all_modules();
    assert_eq!(remaining, before - released);
    assert_eq!(scene.get_files().len(), 0);
}

#[test]
fn builds_files_module_by_module_in_topological_order() {
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&project_dir().to_string_lossy(), &[]);
    let file_count = config.get_project_files().len();
    assert_eq!(file_count, 2, "fixture must expose one file per module");
    let mut scene = arkanalyzer_core::scene::Scene::new();
    let stats = scene.build_scene_by_module(&config, &arkanalyzer_core::scene::ModuleBuildOptions::default());
    assert_eq!(stats.len(), 2);
    let names: Vec<&str> = stats.iter().map(|entry| entry.module_name.as_str()).collect();
    assert_eq!(names, vec!["library", "entry"], "dependencies must be built before their dependents");
    assert_eq!(stats.iter().map(|entry| entry.files_built).sum::<usize>(), file_count);
    assert!(stats.iter().all(|entry| entry.files_built == 1), "{stats:?}");
    assert!(stats.iter().all(|entry| entry.files_disposed == 0));
    assert_eq!(scene.get_files().len(), file_count);
    assert_eq!(scene.module_topo_order().map(|order| order.len()), Some(2));
    let entry_id = scene.get_module_id_by_path(&module_path("entry")).expect("entry");
    assert_eq!(scene.get_module(entry_id).map(|module| module.get_file_count()), Some(1));
}

#[test]
fn module_build_can_dispose_modules_afterwards() {
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&project_dir().to_string_lossy(), &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    let stats = scene.build_scene_by_module(
        &config,
        &arkanalyzer_core::scene::ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
    );
    assert_eq!(stats.iter().map(|entry| entry.files_disposed).sum::<usize>(), 2);
    assert!(stats.iter().all(|entry| entry.files_built == entry.files_disposed));
    assert_eq!(scene.get_files().len(), 0);
    assert!(scene.modules.iter().all(|module| module.get_load_state() == LOAD_STATE_NOT_LOADED));
}

#[test]
fn module_build_keeps_files_outside_modules() {
    let outside = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project"));
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&outside.to_string_lossy(), &[]);
    let file_count = config.get_project_files().len();
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.register_module(arkanalyzer_core::model::ark_module::ArkModule::new("/modules/elsewhere"));
    let stats = scene.build_scene_by_module(&config, &arkanalyzer_core::scene::ModuleBuildOptions::default());
    assert_eq!(stats.len(), 1);
    assert_eq!(stats[0].files_built, 0, "no module owns these files");
    assert_eq!(scene.get_files().len(), file_count, "unowned files must still be built");
}

#[test]
fn renders_the_module_dependency_graph_as_dot() {
    use arkanalyzer_core::save::graph_printer::dump_module_dep_graph_dot;
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&project_dir().to_string_lossy(), &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_by_module(&config, &arkanalyzer_core::scene::ModuleBuildOptions::default());
    let dot = dump_module_dep_graph_dot(&scene);
    assert!(dot.starts_with("digraph \"moduleDepGraph\" {"), "{dot}");
    assert!(dot.contains("@ohos/library"), "{dot}");
    assert!(dot.contains("@ohos/entry"), "{dot}");
    let entry_id = scene.get_module_id_by_path(&module_path("entry")).expect("entry");
    let library_id = scene.get_module_id_by_path(&module_path("library")).expect("library");
    assert!(dot.contains(&format!("n{entry_id} -> n{library_id};")), "{dot}");
    assert!(dot.trim_end().ends_with('}'));
}

#[test]
fn renders_the_file_dependency_graph_as_dot() {
    use arkanalyzer_core::save::graph_printer::dump_file_dep_graph_dot;
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    config.build_from_project_dir(&project_dir().to_string_lossy(), &[]);
    let mut scene = arkanalyzer_core::scene::Scene::new();
    scene.build_scene_by_module(&config, &arkanalyzer_core::scene::ModuleBuildOptions::default());
    let dot = dump_file_dep_graph_dot(&scene);
    assert!(dot.starts_with("digraph \"fileDepGraph\" {"), "{dot}");
    assert!(dot.contains("Main.ts"), "{dot}");
    assert!(dot.contains("Greet.ts"), "{dot}");
    let without_graph = {
        let empty = arkanalyzer_core::scene::Scene::new();
        dump_file_dep_graph_dot(&empty)
    };
    assert_eq!(without_graph, "digraph \"fileDepGraph\" {\n}\n");
}
