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

use arkanalyzer_core::graph::call_graph::{CallEdgeKind, CallGraph, build_call_graph};

use arkanalyzer_core::graph::rta::build_rta_call_graph;

use arkanalyzer_core::graph::rta::{RtaOptions, RtaResult, analyze_rta, apply_rta, collect_instantiated_classes, pick_entries, run_rta};

use arkanalyzer_core::scene::Scene;

#[test]
fn collects_only_new_ed_classes() {
    let scene = build_scene(SHARED_FIXTURE);
    assert_eq!(collect_instantiated_classes(&scene), vec!["Cat".to_string(), "Dog".to_string()]);
}

#[test]
fn resolves_virtual_dispatch_to_instantiated_overrides() {
    let scene = build_scene(SHARED_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "%dflt.makeSound"), vec!["Cat.sound".to_string(), "Dog.sound".to_string()]);
}

#[test]
fn resolves_super_call_to_instantiated_overrides() {
    let scene = build_scene(SHARED_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "Dog.sound"), vec!["Cat.sound".to_string(), "Dog.sound".to_string()]);
}

#[test]
fn skips_uninstantiated_subclass() {
    let scene = build_scene(SHARED_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    let targets = all_dispatch_targets(&result, &graph);
    assert!(!targets.contains(&"Pig.sound".to_string()), "uninstantiated Pig must not be dispatched: {targets:?}");
    assert!(!targets.iter().any(|name| name.starts_with("Pig.")), "no Pig target expected: {targets:?}");
}

#[test]
fn dispatches_through_interface_to_instantiated_implementor() {
    let scene = build_scene(INTERFACE_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "%dflt.makeSound"), vec!["Dog.sound".to_string()]);
}

#[test]
fn resolves_override_declared_with_class_typed_parameter() {
    let scene = build_scene(TYPED_PARAM_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "%dflt.feed"), vec!["Cow.eat".to_string()]);
}

#[test]
fn never_dispatches_base_constructor_to_subclass_constructor() {
    let scene = build_scene(CONSTRUCTOR_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "%dflt.useBase"), vec!["Derived.greet".to_string()]);
    assert!(dispatch_targets(&result, &graph, "%dflt.useDerived").is_empty());
    let targets = all_dispatch_targets(&result, &graph);
    assert!(
        !targets
            .iter()
            .any(|name| name.ends_with(".constructor") || name.ends_with(".%instInit") || name.ends_with(".%statInit")),
        "{targets:?}"
    );
}

#[test]
fn resolves_override_of_generic_base_class() {
    let scene = build_scene(GENERIC_BASE_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert_eq!(dispatch_targets(&result, &graph, "%dflt.fill"), vec!["NumberBox.put".to_string()]);
}

#[test]
fn virtual_edges_reference_existing_nodes() {
    let scene = build_scene(SHARED_FIXTURE);
    let graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    assert!(!result.virtual_edges.is_empty(), "expected virtual dispatch edges");
    for edge in &result.virtual_edges {
        assert!(graph.get_node(edge.caller).is_some());
        assert!(graph.get_node(edge.callee).is_some());
        assert!(result.has_virtual_edge(edge.caller, edge.callee));
    }
}

#[test]
fn apply_rta_attaches_call_sites_to_the_dispatch_stmt() {
    let scene = build_scene(SHARED_FIXTURE);
    let mut graph = build_call_graph(&scene);
    let result = run_rta(&scene, &graph);
    apply_rta(&scene, &mut graph, &result);

    let make_sound = method_id(&scene, "%dflt", "makeSound");
    let animal_sound = method_id(&scene, "Animal", "sound");
    let dog_sound = method_id(&scene, "Dog", "sound");
    let site = graph
        .get_callees(make_sound)
        .into_iter()
        .find(|site| site.callee == dog_sound)
        .expect("rta edge makeSound -> Dog.sound");
    assert_eq!(site.kind, CallEdgeKind::Virtual);

    let at_stmt = graph.call_sites_at_stmt(site.stmt);
    assert!(at_stmt.iter().any(|site| site.callee == animal_sound), "declared edge must share the stmt");
    assert!(at_stmt.iter().any(|site| site.callee == dog_sound), "rta edge must share the stmt");
}

#[test]
fn build_rta_call_graph_keeps_only_rta_resolved_edges() {
    let scene = build_scene(SHARED_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());

    let main = method_id(&scene, "%dflt", "main");
    let make_sound = method_id(&scene, "%dflt", "makeSound");
    let animal_sound = method_id(&scene, "Animal", "sound");
    let dog_sound = method_id(&scene, "Dog", "sound");
    let cat_sound = method_id(&scene, "Cat", "sound");

    assert!(graph.has_edge(main, make_sound), "static invoke stays direct");
    assert!(graph.has_edge(make_sound, dog_sound));
    assert!(graph.has_edge(make_sound, cat_sound));
    assert!(!graph.has_edge(make_sound, animal_sound), "declared target must be dropped when Animal is not instantiated");
    assert!(graph.detect_reachable(main, cat_sound));

    let direct = graph.get_callees(main).into_iter().find(|site| site.callee == make_sound).expect("main -> makeSound");
    assert_eq!(direct.kind, CallEdgeKind::Direct);
}

#[test]
fn entry_mode_ignores_unreachable_instantiations() {
    let scene = build_scene(UNREACHABLE_FIXTURE);
    let main = method_id(&scene, "%dflt", "main");
    let use_base = method_id(&scene, "%dflt", "useBase");
    let ghost_greet = method_id(&scene, "Ghost", "greet");

    let entry = build_rta_call_graph(&scene, &RtaOptions::from_entries(vec![main]));
    assert!(entry.detect_reachable(main, use_base));
    assert!(!entry.has_edge(use_base, ghost_greet), "Ghost is only instantiated in an unreachable method");

    let whole = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    assert!(whole.has_edge(use_base, ghost_greet));
}

#[test]
fn instantiated_classes_follow_the_reachability_mode() {
    let scene = build_scene(UNREACHABLE_FIXTURE);
    let static_graph = build_call_graph(&scene);
    let main = method_id(&scene, "%dflt", "main");

    let entry = analyze_rta(&scene, &static_graph, &RtaOptions::from_entries(vec![main]));
    assert_eq!(entry.result.instantiated_classes, vec!["Base".to_string()]);

    let whole = analyze_rta(&scene, &static_graph, &RtaOptions::whole_project());
    assert_eq!(whole.result.instantiated_classes, vec!["Base".to_string(), "Ghost".to_string()]);
}

#[test]
fn pick_entries_prefers_main_and_falls_back_to_concrete_methods() {
    let with_main = build_scene(SHARED_FIXTURE);
    let entries = pick_entries(&with_main);
    assert_eq!(entries, vec![method_id(&with_main, "%dflt", "main")]);

    let without_main = build_scene(NO_ENTRY_FIXTURE);
    let fallback = pick_entries(&without_main);
    assert!(!fallback.is_empty(), "fallback entries expected");
    assert!(fallback.iter().all(|id| without_main.get_method(*id as u32).is_some()));
}

#[test]
fn namespaced_classes_do_not_cross_dispatch() {
    let scene = build_scene(NAMESPACE_FIXTURE);
    let static_graph = build_call_graph(&scene);
    let result = run_rta(&scene, &static_graph);

    let use_a = method_id(&scene, "%dflt", "useA");
    let use_b = method_id(&scene, "%dflt", "useB");
    let a_impl_greet = namespaced_method_id(&scene, "A", "Impl", "greet");
    let b_impl_greet = namespaced_method_id(&scene, "B", "Impl", "greet");

    let a_targets = rta_targets(&result, use_a);
    let b_targets = rta_targets(&result, use_b);
    assert!(a_targets.contains(&a_impl_greet), "{a_targets:?}");
    assert!(!a_targets.contains(&b_impl_greet), "A.call must not dispatch into B.Impl: {a_targets:?}");
    assert!(b_targets.contains(&b_impl_greet), "{b_targets:?}");
    assert!(!b_targets.contains(&a_impl_greet), "B.call must not dispatch into A.Impl: {b_targets:?}");
}

#[test]
fn call_graph_sees_namespace_nested_classes() {
    let scene = build_scene(NAMESPACE_FIXTURE);
    let graph = build_call_graph(&scene);
    let use_a = method_id(&scene, "%dflt", "useA");
    let base_greet = namespaced_method_id(&scene, "A", "Base", "greet");
    assert!(graph.get_node(base_greet).is_some(), "A.Base.greet must be a call graph node");
    assert!(!graph.get_call_sites_of(use_a).is_empty(), "namespace-nested dispatch must be recorded");
}

#[test]
fn binds_function_arguments_to_the_parameter_call_site() {
    let scene = build_scene(CALLBACK_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let invoke = method_id(&scene, "%dflt", "invoke");
    assert_eq!(graph_callee_names(&graph, invoke), vec!["%dflt.first".to_string(), "%dflt.second".to_string()]);
}

#[test]
fn forwards_callback_parameters_into_the_next_callee() {
    let scene = build_scene(CALLBACK_FORWARD_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let schedule = method_id(&scene, "%dflt", "schedule");
    assert_eq!(graph_callee_names(&graph, schedule), vec!["%dflt.job".to_string()]);
}

#[test]
fn array_literals_instantiate_the_builtin_array() {
    let scene = build_scene(ARRAY_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let use_array = method_id(&scene, "%dflt", "useArray");
    let callees = graph_callee_names(&graph, use_array);
    assert!(callees.iter().any(|name| name == "Array.push"), "{callees:?}");
}

#[test]
fn connects_instance_callback_fields_to_the_invocation_site() {
    let scene = build_scene(FIELD_CALLBACK_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let invoke = method_id(&scene, "Holder", "invoke");
    assert_eq!(graph_callee_names(&graph, invoke), vec!["%dflt.onReady".to_string()]);
}

#[test]
fn unresolved_calls_are_dropped_from_the_rta_graph_like_mainline() {
    let scene = build_scene(UNRESOLVED_FIXTURE);
    let use_promise = method_id(&scene, "%dflt", "callUnknown");
    let static_graph = build_call_graph(&scene);
    let static_sites = static_graph.get_callees(use_promise);
    assert!(
        static_sites
            .iter()
            .filter_map(|site| static_graph.get_node(site.callee))
            .any(|node| node.kind == arkanalyzer_core::graph::call_graph::CallGraphNodeKind::Virtual),
        "the static graph keeps unresolved virtual callees"
    );
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    assert!(graph.get_call_sites_of(use_promise).is_empty(), "mainline RTA records no edge for an unresolved callee");
}

#[test]
fn binds_function_arguments_to_callback_class_typed_slots() {
    let scene = build_scene(CLASS_CALLBACK_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let notify = method_id(&scene, "%dflt", "notify");
    assert_eq!(graph_callee_names(&graph, notify), vec!["%dflt.onReady".to_string()]);
}

#[test]
fn resolves_captured_callback_parameters_through_the_closure_environment() {
    let scene = build_scene(CLOSURE_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let run_later = method_id(&scene, "%dflt", "runLater");
    assert_eq!(graph_callee_names(&graph, run_later), vec!["%dflt.%AM1$runLater".to_string()]);
    let wrapper = method_id(&scene, "%dflt", "%AM1$runLater");
    assert_eq!(graph_callee_names(&graph, wrapper), vec!["%dflt.job".to_string()]);
}

#[test]
fn sdk_calls_resolve_after_inference() {
    let scene = build_scene(SDK_GATE_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let use_promise = method_id(&scene, "%dflt", "usePromise");
    let callees = graph_callee_names(&graph, use_promise);
    assert_eq!(callees, vec!["%dflt.%AM0$usePromise".to_string(), "Promise.then".to_string(), "PromiseConstructor.resolve".to_string()]);
}

#[test]
fn container_writes_do_not_bind_callbacks() {
    let scene = build_scene(CONTAINER_FIXTURE);
    let graph = build_rta_call_graph(&scene, &RtaOptions::whole_project());
    let use_array = method_id(&scene, "%dflt", "useArray");
    assert_eq!(graph_callee_names(&graph, use_array), vec!["Array.push".to_string()]);
}

const ARRAY_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_array");

const CALLBACK_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_callback");

const CALLBACK_FORWARD_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_callback_forward");

const CLASS_CALLBACK_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_class_callback");

const CLOSURE_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_closure");

const CONSTRUCTOR_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_constructor");

const CONTAINER_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_container");

const FIELD_CALLBACK_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_field_callback");

const GENERIC_BASE_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_generic_base");

const INTERFACE_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_interface");

const NAMESPACE_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_namespace");

const NO_ENTRY_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rta/project");

const SDK_GATE_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_sdk_gate");

const SHARED_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/cha_rta_test");

const TYPED_PARAM_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_typed_param");

const UNREACHABLE_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_unreachable");

const UNRESOLVED_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/callgraph/rta_unresolved");

fn all_dispatch_targets(result: &RtaResult, graph: &CallGraph) -> Vec<String> {
    let mut targets = Vec::new();
    for edge in &result.virtual_edges {
        if let Some(callee_node) = graph.get_node(edge.callee) {
            if let Some(name) = class_and_method(&callee_node.signature) {
                targets.push(name);
            }
        }
    }
    targets.sort();
    targets.dedup();
    targets
}

fn build_scene(project: &str) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn class_and_method(signature_text: &str) -> Option<String> {
    let paren = signature_text.find('(')?;
    let head = &signature_text[..paren];
    let dot = head.rfind('.')?;
    let start = head[..dot]
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$' || c == '%'))
        .map(|index| index + 1)
        .unwrap_or(0);
    Some(format!("{}.{}", &head[start..dot], &head[dot + 1..]))
}

fn dispatch_targets(result: &RtaResult, graph: &CallGraph, caller: &str) -> Vec<String> {
    let mut targets = Vec::new();
    for edge in &result.virtual_edges {
        let Some(caller_node) = graph.get_node(edge.caller) else {
            continue;
        };
        if class_and_method(&caller_node.signature).as_deref() != Some(caller) {
            continue;
        }
        if let Some(callee_node) = graph.get_node(edge.callee) {
            if let Some(name) = class_and_method(&callee_node.signature) {
                targets.push(name);
            }
        }
    }
    targets.sort();
    targets.dedup();
    targets
}

fn graph_callee_names(graph: &CallGraph, caller: i32) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for site in graph.get_callees(caller) {
        if let Some(node) = graph.get_node(site.callee) {
            if let Some(name) = class_and_method(&node.signature) {
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

fn method_id(scene: &arkanalyzer_core::scene::Scene, class_name: &str, method_name: &str) -> i32 {
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            if class.get_name(&scene.registry) != class_name {
                continue;
            }
            let found = class
                .get_methods(&scene.registry, true)
                .into_iter()
                .find(|method| method.get_name(&scene.registry) == method_name)
                .map(|method| method.get_method_sig_id().expect("method sig id") as i32);
            if let Some(id) = found {
                return id;
            }
        }
    }
    panic!("method not found: {class_name}.{method_name}");
}

fn namespaced_method_id(scene: &arkanalyzer_core::scene::Scene, namespace: &str, class_name: &str, method_name: &str) -> i32 {
    let mut namespace_id: Option<i32> = None;
    for candidate in scene.get_namespaces() {
        if candidate.get_name(&scene.registry) == namespace {
            namespace_id = Some(candidate.get_namespace_sig_id());
        }
    }
    let namespace_id = namespace_id.expect("namespace must exist");
    for class in scene.get_all_classes() {
        if class.get_name(&scene.registry) != class_name || class.declaring_namespace_sig_id != Some(namespace_id) {
            continue;
        }
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) == method_name {
                return method.get_method_sig_id().expect("method sig id") as i32;
            }
        }
    }
    panic!("method not found: {namespace}.{class_name}.{method_name}");
}

fn rta_targets(result: &RtaResult, caller: i32) -> Vec<i32> {
    let mut targets: Vec<i32> = result.virtual_edges.iter().filter(|edge| edge.caller == caller).map(|edge| edge.callee).collect();
    targets.sort();
    targets.dedup();
    targets
}
