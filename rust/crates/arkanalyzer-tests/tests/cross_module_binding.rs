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
use arkanalyzer_core::base::ir::ValueData;
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::graph::call_graph::{CallGraph, ChaOptions, build_call_graph, build_cha_call_graph};
use arkanalyzer_core::graph::pta::config::{ContextType, PointerAnalysisConfig, PtaAnalysisScale, PtaFlags};
use arkanalyzer_core::graph::pta::glue::pointer_analysis_for_method;
use arkanalyzer_core::graph::pta::pag::{PagNode, PagNodeData, PagValue};
use arkanalyzer_core::graph::pta::pts_ds::PtsCollectionType;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

type EdgeSet = BTreeSet<(String, String)>;
type PtaRows = BTreeMap<(String, String), Vec<String>>;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("repository root")
}

fn module_main_entry() -> PathBuf {
    repo_root().join("tests/resources/moduleMainEntry")
}

fn config_for(project: &Path) -> SceneConfig {
    let project = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    config
}

fn temp_project(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("arkanalyzer-m65-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

fn module_named(scene: &Scene, name: &str) -> i32 {
    (0..scene.get_module_count() as i32)
        .find(|&id| scene.get_module(id).map(|module| module.get_module_name() == name).unwrap_or(false))
        .unwrap_or_else(|| panic!("module {name} is registered"))
}

fn cha_edges(scene: &Scene) -> EdgeSet {
    let graph = build_cha_call_graph(scene, &ChaOptions::whole_project());
    graph
        .get_call_sites()
        .iter()
        .map(|site| {
            (
                graph.signature_of(site.caller).unwrap_or_default().to_string(),
                graph.signature_of(site.callee).unwrap_or_default().to_string(),
            )
        })
        .collect()
}

fn module_files(scene: &Scene, module_id: i32) -> HashSet<i32> {
    scene.get_module(module_id).map(|module| module.get_file_sig_ids().iter().copied().collect()).unwrap_or_default()
}

fn caller_module_edges(scene: &Scene, module_id: i32) -> EdgeSet {
    let files = module_files(scene, module_id);
    let graph = build_cha_call_graph(scene, &ChaOptions::whole_project());
    let mut edges = BTreeSet::new();
    for site in graph.get_call_sites() {
        let Some(caller) = scene.get_method(site.caller as u32) else {
            continue;
        };
        let Some(class) = scene.get_class(caller.declaring_class_id) else {
            continue;
        };
        if !files.contains(&class.get_declaring_file_id()) {
            continue;
        }
        edges.insert((
            graph.signature_of(site.caller).unwrap_or_default().to_string(),
            graph.signature_of(site.callee).unwrap_or_default().to_string(),
        ));
    }
    edges
}

fn caller_module_static_edges(scene: &Scene, module_id: i32) -> EdgeSet {
    let files = module_files(scene, module_id);
    let graph = build_call_graph(scene);
    let mut edges = BTreeSet::new();
    for site in graph.get_call_sites() {
        let Some(caller) = scene.get_method(site.caller as u32) else {
            continue;
        };
        let Some(class) = scene.get_class(caller.declaring_class_id) else {
            continue;
        };
        if !files.contains(&class.get_declaring_file_id()) {
            continue;
        }
        edges.insert((
            graph.signature_of(site.caller).unwrap_or_default().to_string(),
            graph.signature_of(site.callee).unwrap_or_default().to_string(),
        ));
    }
    edges
}

fn write_two_module_fixture(root: &Path) {
    std::fs::create_dir_all(root.join("alib")).expect("alib dir");
    std::fs::create_dir_all(root.join("entry")).expect("entry dir");
    std::fs::write(
        root.join("build-profile.json5"),
        "{\"modules\":[{\"name\":\"entry\",\"srcPath\":\"./entry\"},{\"name\":\"alib\",\"srcPath\":\"./alib\"}]}\n",
    )
    .expect("profile");
    std::fs::write(root.join("alib/oh-package.json5"), "{\"name\":\"alib\",\"main\":\"Index.ets\"}\n").expect("alib package");
    std::fs::write(root.join("entry/oh-package.json5"), "{\"name\":\"entry\",\"main\":\"index.ets\"}\n").expect("entry package");
    std::fs::write(root.join("alib/Util.ets"), "export class Util {\n  static twice(x: number): number {\n    return x * 2;\n  }\n}\n").expect("Util.ets");
    std::fs::write(
        root.join("alib/Base.ets"),
        "import { Util } from './Util';\nexport class Base {\n  compute(x: number): number {\n    let u = new Util();\n    return u.twice(x) + this.extra(x);\n  }\n  extra(x: number): number {\n    return x + 1;\n  }\n}\n",
    )
    .expect("Base.ets");
    std::fs::write(
        root.join("alib/Animal.ets"),
        "export class Animal {\n  speak(): string {\n    return 'a';\n  }\n}\nexport class Dog extends Animal {\n  speak(): string {\n    return 'd';\n  }\n}\nexport class Cat extends Animal {\n  speak(): string {\n    return 'c';\n  }\n}\n",
    )
    .expect("Animal.ets");
    std::fs::write(
        root.join("alib/Index.ets"),
        "export { Base } from './Base';\nexport { Util } from './Util';\nexport { Animal, Dog, Cat } from './Animal';\n",
    )
    .expect("alib index");
    std::fs::write(
        root.join("entry/index.ets"),
        "import { Base, Animal, Dog } from 'alib';\nexport class Host {\n  run(a: Animal): string {\n    let b = new Base();\n    let d = new Dog();\n    return b.compute(2) + a.speak() + d.speak();\n  }\n}\n",
    )
    .expect("entry index");
}

#[test]
fn streaming_dispose_per_module_cha_union_matches_full_scene_baseline() {
    let project = temp_project("streaming-dispose-cha");
    write_two_module_fixture(&project);
    let config = config_for(&project);

    let mut baseline = Scene::new();
    baseline.build_scene_from_project_dir(&config);
    let baseline_edges = cha_edges(&baseline);
    let baseline_classes = baseline.get_all_classes().len();
    assert!(!baseline_edges.is_empty(), "fixture must produce CHA edges");

    let mut scene = Scene::new();
    let mut union = BTreeSet::new();
    let mut per_module = Vec::new();
    let report = scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
        |callback_scene, module| {
            let edges = caller_module_edges(callback_scene, module.module_id);
            per_module.push((module.module_name.clone(), edges.clone()));
            union.extend(edges);
        },
    );

    let alib = per_module.iter().find(|(name, _)| name == "alib").expect("alib callback").1.clone();
    let entry = per_module.iter().find(|(name, _)| name == "entry").expect("entry callback").1.clone();
    assert!(
        alib.iter().any(|(caller, callee)| caller.contains("Base.compute(") && callee.contains("Base.extra(")),
        "alib callback: {alib:#?}"
    );
    assert!(
        entry.iter().any(|(caller, callee)| caller.contains("Host.run(") && callee.contains("Base.compute(")),
        "entry callback must resolve the already-disposed alib class: {entry:#?}"
    );
    for target in ["Animal.speak()", "Dog.speak()", "Cat.speak()"] {
        assert!(
            entry.iter().any(|(caller, callee)| caller.contains("Host.run(") && callee.contains(target)),
            "entry callback must keep virtual dispatch through the disposed alib hierarchy for {target}: {entry:#?}"
        );
    }
    assert_eq!(
        union,
        baseline_edges,
        "per-module CHA union with dispose_modules:true differs from the full-scene baseline: missing {:?}, extra {:?}",
        baseline_edges.difference(&union).collect::<Vec<_>>(),
        union.difference(&baseline_edges).collect::<Vec<_>>()
    );
    assert_eq!(report.modules, 2);
    assert_eq!(report.files_built, 5);
    assert_eq!(report.files_disposed, 5);
    assert_eq!(report.skipped_modules, 0);
    assert_eq!(scene.get_files().len(), 0, "disposed modules leave no live file models");
    assert!(scene.get_class_with_name("Base").is_none(), "the name index still forgets the disposed class");
    assert_eq!(scene.get_archived_classes().len(), baseline_classes, "class bindings stay durable after dispose");
    let _ = std::fs::remove_dir_all(&project);
}

#[test]
fn streaming_dispose_keeps_module_main_entry_cross_module_edge() {
    let project = module_main_entry();
    let config = config_for(&project);
    let mut baseline = Scene::new();
    baseline.build_scene_from_project_dir(&config);
    let baseline_edges = cha_edges(&baseline);
    assert_eq!(baseline_edges.len(), 1, "moduleMainEntry has one cross-module CHA edge: {baseline_edges:#?}");

    let mut scene = Scene::new();
    let mut union = BTreeSet::new();
    let report = scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
        |callback_scene, module| {
            union.extend(caller_module_edges(callback_scene, module.module_id));
        },
    );
    assert_eq!(report.files_built, 3);
    assert_eq!(report.files_disposed, 3);
    assert_eq!(union, baseline_edges, "entry's call into the disposed alib module must stay resolvable");
    assert!(union.iter().any(|(_, callee)| callee.contains("Comp.constructor(")), "{union:#?}");
    assert_eq!(scene.get_files().len(), 0);
    assert_eq!(scene.get_methods().len(), 0);
}

#[test]
fn disposed_module_classes_and_methods_are_still_recallable_for_later_dependents() {
    let project = temp_project("dispose-recall");
    write_two_module_fixture(&project);
    let config = config_for(&project);
    let mut baseline = Scene::new();
    baseline.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let entry_module = module_named(&baseline, "entry");
    let alib_module = module_named(&baseline, "alib");
    let expected_entry_edges = caller_module_edges(&baseline, entry_module);
    let expected_alib_edges = caller_module_edges(&baseline, alib_module);
    assert!(expected_entry_edges.len() >= 4, "entry should call Base, Animal, Dog and Cat: {expected_entry_edges:#?}");
    assert!(!expected_alib_edges.is_empty());
    let alib_files = module_files(&baseline, alib_module);
    let total_classes = baseline.get_all_classes().len();
    let alib_classes = baseline.get_all_classes().iter().filter(|class| alib_files.contains(&class.declaring_file_id)).count();

    let removed = baseline.dispose_module(alib_module);
    assert_eq!(removed, 4, "alib owns Index, Base, Util and Animal files");
    assert_eq!(baseline.dispose_module(alib_module), 0, "dispose stays idempotent");
    assert!(baseline.get_files().iter().all(|file| !file.get_absolute_file_path().contains("/alib/")));
    assert!(baseline.get_class_with_name("Base").is_none(), "live class index forgets disposed classes");
    assert!(baseline.get_class_with_name("Host").is_some(), "entry stays live");
    assert_eq!(baseline.get_archived_classes().len(), alib_classes);

    let entry_edges = cha_edges(&baseline);
    assert_eq!(
        entry_edges, expected_entry_edges,
        "entry callers must resolve Base.compute and the Animal/Dog/Cat dispatch set after alib was disposed"
    );
    assert!(entry_edges.len() >= 4, "virtual dispatch through the archived class hierarchy survives: {entry_edges:#?}");
    assert_eq!(baseline.dispose_module(entry_module), 1);
    assert_eq!(baseline.get_archived_classes().len(), total_classes);
    let _ = std::fs::remove_dir_all(&project);
}

fn pta_target_descriptor(scene: &Scene, node: &PagNode) -> String {
    match &node.value {
        PagValue::NewExpr { value_id } => match scene.ir_arena.values.get(*value_id as usize) {
            Some(ValueData::NewExpr { class_type_id }) => format!("new:{}", type_to_string(&scene.registry, *class_type_id)),
            other => format!("new:<unresolved:{other:?}>"),
        },
        PagValue::SyntheticNewExpr { type_name, .. } => format!("new:{type_name}"),
        PagValue::NewArrayExpr { value_id } => match scene.ir_arena.values.get(*value_id as usize) {
            Some(ValueData::NewArrayExpr { base_type_id, .. }) => format!("newarray:{}", type_to_string(&scene.registry, *base_type_id)),
            other => format!("newarray:<unresolved:{other:?}>"),
        },
        _ => match &node.data {
            PagNodeData::Func(func) => match func.method_sig_id.and_then(|id| scene.get_method(id as u32)) {
                Some(method) => format!(
                    "fn:{}",
                    method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).unwrap_or_default()
                ),
                None => format!("fn-unknown:{:?}", node.value),
            },
            _ => format!("other:{:?}", node.value),
        },
    }
}

fn pta_entry_rows(scene: &Scene, graph: &CallGraph, entry: i32, signature_filter: &str, out_dir: &str) -> PtaRows {
    let config = PointerAnalysisConfig::new(
        1,
        ContextType::CallSite,
        std::env::temp_dir().join(format!("{out_dir}-{}", std::process::id())),
        PtaFlags::default(),
        PtaAnalysisScale::WholeProgram,
        PtsCollectionType::Set,
    )
    .expect("valid PTA config");
    let outcome = pointer_analysis_for_method(scene, graph, entry, &config).expect("PTA analysis for the live entry method");
    let pag = outcome.analysis.pag();
    let mut rows: PtaRows = BTreeMap::new();
    for method in scene.get_all_methods() {
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let Some(signature) = method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)) else {
            continue;
        };
        if !signature.contains(signature_filter) {
            continue;
        }
        for (name, local_id) in body.get_locals().iter(&scene.ir_arena.strings) {
            let value = PagValue::Local {
                value_id: *local_id,
                name: name.to_string(),
            };
            let Some(nodes) = pag.get_nodes_by_value(&value) else {
                continue;
            };
            let mut target_ids: Vec<i32> = Vec::new();
            target_ids.extend(nodes.values().filter_map(|node_id| pag.get_node(*node_id)).flat_map(|node| node.get_point_to().iter_items()));
            target_ids.sort_unstable();
            target_ids.dedup();
            let mut targets: Vec<String> = target_ids
                .into_iter()
                .filter_map(|target| pag.get_node(target as usize))
                .map(|node| pta_target_descriptor(scene, node))
                .collect();
            targets.sort();
            if !targets.is_empty() {
                rows.insert((signature.clone(), name.to_string()), targets);
            }
        }
    }
    rows
}

fn method_with_signature_part(scene: &Scene, part: &str) -> i32 {
    scene
        .get_all_methods()
        .into_iter()
        .find(|method| {
            method
                .get_signature(&scene.registry)
                .map(|signature| signature.to_string_repr(&scene.registry).contains(part))
                .unwrap_or(false)
        })
        .and_then(|method| method.get_method_sig_id())
        .map(|id| id as i32)
        .unwrap_or_else(|| panic!("method containing {part} is built"))
}

#[test]
fn pta_entry_targets_match_baseline_after_dependency_module_disposed() {
    let project = temp_project("pta-dispose");
    write_two_module_fixture(&project);
    let config = config_for(&project);
    let mut baseline = Scene::new();
    baseline.build_scene_by_module(&config, &ModuleBuildOptions::default());
    let entry_module = module_named(&baseline, "entry");
    let baseline_entry = method_with_signature_part(&baseline, "Host.run(");
    let baseline_graph = build_call_graph(&baseline);
    let baseline_rows = pta_entry_rows(&baseline, &baseline_graph, baseline_entry, "Host.run(", "arkanalyzer-m65-pta-baseline");
    assert!(
        baseline_rows.values().any(|targets| targets.iter().any(|target| target.contains("Dog"))),
        "fixture must materialize a Dog allocation in Host.run: {baseline_rows:#?}"
    );
    let baseline_static_edges = caller_module_static_edges(&baseline, entry_module);
    drop(baseline);

    let mut scene = Scene::new();
    let mut during: Option<(PtaRows, EdgeSet)> = None;
    scene.build_scene_streaming(
        &config,
        &ModuleBuildOptions {
            dispose_modules: true,
            ..Default::default()
        },
        |callback_scene, module| {
            if module.module_name != "entry" {
                return;
            }
            let graph = build_call_graph(callback_scene);
            let entry = method_with_signature_part(callback_scene, "Host.run(");
            let rows = pta_entry_rows(callback_scene, &graph, entry, "Host.run(", "arkanalyzer-m65-pta-disposed");
            let edges = caller_module_static_edges(callback_scene, module.module_id);
            during = Some((rows, edges));
        },
    );
    let (rows, static_edges) = during.expect("entry callback ran");
    assert_eq!(rows, baseline_rows, "PTA entry local targets must match the full-scene baseline after alib disposal");
    assert_eq!(static_edges, baseline_static_edges, "static call graph edges for entry must resolve through archived alib signatures");
    assert_eq!(scene.get_files().len(), 0);
    let _ = std::fs::remove_dir_all(&project);
}
