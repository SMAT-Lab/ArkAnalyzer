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

use super::callbacks::class_of_key;
use super::callbacks::constructor_from_new;
use super::callbacks::ensure_graph_node;
use super::callbacks::invoke_of_stmt;
use super::callbacks::invoked_fields;
use super::callbacks::process_callbacks;
use super::callbacks::should_synthesize_virtual_callback;
use super::hierarchy::build_class_info;
use super::hierarchy::callee_identity;
use super::hierarchy::compute_descendants;
use super::hierarchy::edge_kind_for;
use super::hierarchy::emit_pending;
use super::hierarchy::entry_method_ids;
use super::hierarchy::instantiations_in_method;
use super::hierarchy::is_sdk_method;
use super::model::CallbackEngine;
use super::model::ClassKey;
use super::model::InvokeKind;
use super::model::PendingDispatch;
use super::model::RtaEdge;
use super::model::RtaOptions;
use super::model::RtaOutcome;
use super::model::RtaResult;
use crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME;
use crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME;
use crate::graph::call_graph::CallEdgeKind;
use crate::graph::call_graph::CallGraph;
use crate::model::ark_class::class_category;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

pub fn analyze_rta(scene: &Scene, static_graph: &CallGraph, options: &RtaOptions) -> RtaOutcome {
    let info = build_class_info(scene);
    let mut graph = CallGraph::new();
    let entries = if options.whole_project { entry_method_ids(scene) } else { options.entries.clone() };
    graph.set_entries(entries);
    let invoked_field_ids = invoked_fields(scene);
    let mut state = RtaState {
        scene,
        info: &info,
        graph,
        instantiated: HashSet::new(),
        instantiated_names: Vec::new(),
        processed: HashSet::new(),
        pending: Vec::new(),
        virtual_edges: Vec::new(),
        queue: Vec::new(),
        descendant_cache: HashMap::new(),
        callbacks: CallbackEngine::default(),
        invoked_field_ids,
    };
    initialize_rta_worklist(&mut state, options);
    while let Some(method_id) = state.queue.pop() {
        process_rta_method(&mut state, static_graph, method_id);
    }
    let RtaState {
        graph,
        mut virtual_edges,
        mut instantiated_names,
        ..
    } = state;
    virtual_edges.sort_unstable_by_key(|edge| (edge.caller, edge.callee, edge.stmt));
    virtual_edges.dedup();
    instantiated_names.sort();
    instantiated_names.dedup();
    RtaOutcome {
        call_graph: graph,
        result: RtaResult {
            instantiated_classes: instantiated_names,
            virtual_edges,
        },
    }
}

struct RtaState<'a> {
    scene: &'a Scene,
    info: &'a super::model::ClassInfo,
    graph: CallGraph,
    instantiated: HashSet<ClassKey>,
    instantiated_names: Vec<String>,
    processed: HashSet<i32>,
    pending: Vec<PendingDispatch>,
    virtual_edges: Vec<RtaEdge>,
    queue: Vec<i32>,
    descendant_cache: HashMap<ClassKey, Vec<ClassKey>>,
    callbacks: CallbackEngine,
    invoked_field_ids: HashSet<i32>,
}

fn initialize_rta_worklist(state: &mut RtaState<'_>, options: &RtaOptions) {
    if options.whole_project {
        for method in state.scene.get_methods() {
            if let Some(sig_id) = method.get_method_sig_id() {
                let sig_id = sig_id as i32;
                ensure_graph_node(state.scene, &mut state.graph, sig_id);
                state.queue.push(sig_id);
            }
        }
    } else {
        for class in state.scene.get_classes() {
            if class.get_name(&state.scene.registry) != DEFAULT_ARK_CLASS_NAME {
                continue;
            }
            let Some(method) = class.get_method_with_name(&state.scene.registry, DEFAULT_ARK_METHOD_NAME) else {
                continue;
            };
            let Some(sig_id) = method.get_method_sig_id() else {
                continue;
            };
            let sig_id = sig_id as i32;
            ensure_graph_node(state.scene, &mut state.graph, sig_id);
            state.queue.push(sig_id);
        }
        for &entry in &options.entries {
            ensure_graph_node(state.scene, &mut state.graph, entry);
            state.queue.push(entry);
        }
    }
}

fn process_rta_method(state: &mut RtaState<'_>, static_graph: &CallGraph, method_id: i32) {
    if !state.processed.insert(method_id) {
        return;
    }
    if is_sdk_method(state.scene, method_id) {
        return;
    }
    let newly_instantiated = instantiate_rta_method(state, method_id);
    if !newly_instantiated.is_empty() {
        flush_pending_rta_dispatches(state, &newly_instantiated);
    }
    let (callback_edges, _handled_stmts) = process_callbacks(state.scene, method_id, &state.invoked_field_ids, &mut state.callbacks);
    process_rta_call_sites(state, static_graph, method_id);
    apply_rta_callback_edges(state, callback_edges);
}

fn instantiate_rta_method(state: &mut RtaState<'_>, method_id: i32) -> Vec<ClassKey> {
    let mut newly_instantiated: Vec<ClassKey> = Vec::new();
    for key in instantiations_in_method(state.scene, state.info, method_id) {
        if state.instantiated.insert(key) {
            newly_instantiated.push(key);
            if let Some(name) = state.info.names.get(&key) {
                state.instantiated_names.push(name.clone());
            }
        }
    }
    newly_instantiated
}

fn flush_pending_rta_dispatches(state: &mut RtaState<'_>, newly_instantiated: &[ClassKey]) {
    let mut still_pending: Vec<PendingDispatch> = Vec::new();
    for dispatch in state.pending.drain(..) {
        if newly_instantiated.contains(&dispatch.target_class) {
            emit_pending(state.info, &mut state.graph, &mut state.virtual_edges, &dispatch);
            state.queue.push(dispatch.target_sig);
        } else {
            still_pending.push(dispatch);
        }
    }
    state.pending = still_pending;
}

fn process_rta_call_sites(state: &mut RtaState<'_>, static_graph: &CallGraph, method_id: i32) {
    for site in static_graph.get_call_sites_of(method_id) {
        if state.scene.get_method(site.callee as u32).is_none() {
            continue;
        }
        let Some((invoke_kind, _value_id)) = invoke_of_stmt(state.scene, site.stmt) else {
            continue;
        };
        match invoke_kind {
            InvokeKind::Ptr => {}
            InvokeKind::Static => process_rta_static_call_site(state, method_id, site),
            InvokeKind::Instance => process_rta_instance_call_site(state, method_id, site),
        }
    }
}

fn process_rta_static_call_site(state: &mut RtaState<'_>, method_id: i32, site: &crate::graph::call_graph::CallSite) {
    ensure_graph_node(state.scene, &mut state.graph, site.callee);
    state.graph.add_call_site(method_id, site.callee, site.stmt, CallEdgeKind::Direct);
    state.queue.push(site.callee);
}

fn process_rta_instance_call_site(state: &mut RtaState<'_>, method_id: i32, site: &crate::graph::call_graph::CallSite) {
    if let Some(target) = constructor_from_new(state.scene, state.info, site.stmt) {
        ensure_graph_node(state.scene, &mut state.graph, target);
        state.graph.add_call_site(method_id, target, site.stmt, CallEdgeKind::Direct);
        state.queue.push(target);
        return;
    }
    let Some((declaring_class, method_name, _arity)) = callee_identity(state.scene, state.info, site.callee) else {
        return;
    };
    let Some(callee_method) = state.scene.get_method(site.callee as u32) else {
        return;
    };
    if callee_method.base.is_private() {
        ensure_graph_node(state.scene, &mut state.graph, site.callee);
        if state.instantiated.contains(&declaring_class) {
            let kind = edge_kind_for(state.info, declaring_class);
            state.graph.add_call_site(method_id, site.callee, site.stmt, kind);
            state.queue.push(site.callee);
        } else {
            state.pending.push(PendingDispatch {
                caller: method_id,
                declared: site.callee,
                stmt: site.stmt,
                target_class: declaring_class,
                target_sig: site.callee,
            });
        }
        return;
    }
    let candidates = match state.descendant_cache.get(&declaring_class) {
        Some(cached) => cached.clone(),
        None => {
            let computed = compute_descendants(declaring_class, state.info);
            state.descendant_cache.insert(declaring_class, computed.clone());
            computed
        }
    };
    for candidate in candidates {
        let Some(class) = class_of_key(state.scene, state.info, candidate) else {
            continue;
        };
        let Some(possible) = class.get_method_with_name(&state.scene.registry, &method_name) else {
            continue;
        };
        if possible.is_generated() && candidate != declaring_class {
            continue;
        }
        if possible.base.is_abstract() {
            continue;
        }
        let Some(target_sig) = possible.get_method_sig_id() else {
            continue;
        };
        let target_sig = target_sig as i32;
        ensure_graph_node(state.scene, &mut state.graph, target_sig);
        let unconditional = candidate == declaring_class && should_synthesize_virtual_callback(state.scene, target_sig);
        if unconditional || state.instantiated.contains(&candidate) {
            let kind = edge_kind_for(state.info, candidate);
            state.graph.add_call_site(method_id, target_sig, site.stmt, kind);
            if target_sig != site.callee {
                state.virtual_edges.push(RtaEdge {
                    caller: method_id,
                    callee: target_sig,
                    stmt: site.stmt,
                });
            }
            state.queue.push(target_sig);
        } else {
            state.pending.push(PendingDispatch {
                caller: method_id,
                declared: site.callee,
                stmt: site.stmt,
                target_class: candidate,
                target_sig,
            });
        }
    }
}

fn apply_rta_callback_edges(state: &mut RtaState<'_>, callback_edges: Vec<(i32, i32, u32)>) {
    for (subscriber, target, stmt) in callback_edges {
        ensure_graph_node(state.scene, &mut state.graph, subscriber);
        ensure_graph_node(state.scene, &mut state.graph, target);
        let kind = match state.scene.get_method(target as u32) {
            Some(method) => match state.scene.get_class(method.declaring_class_id) {
                Some(class) if class.get_category() == class_category::INTERFACE => CallEdgeKind::Interface,
                _ => CallEdgeKind::Virtual,
            },
            None => CallEdgeKind::Virtual,
        };
        state.graph.add_call_site(subscriber, target, stmt, kind);
        state.virtual_edges.push(RtaEdge {
            caller: subscriber,
            callee: target,
            stmt,
        });
        state.queue.push(target);
    }
}
