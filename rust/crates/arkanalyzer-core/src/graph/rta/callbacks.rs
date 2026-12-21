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

use super::hierarchy::class_key_of_type;
use super::hierarchy::class_name_of_type;
use super::hierarchy::is_sdk_method;
use super::hierarchy::normalize_key;
use super::model::BindingNode;
use super::model::CallbackEngine;
use super::model::ClassInfo;
use super::model::ClassKey;
use super::model::InvokeKind;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::names::source::CONSTRUCTOR_NAME;
use crate::base::r#type::TypeData;
use crate::graph::call_graph::CallGraph;
use crate::graph::call_graph::CallGraphNodeKind;
use crate::model::ark_class::ArkClass;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;

pub(in crate::graph) fn function_sig_of_type(scene: &Scene, type_id: u32) -> Option<i32> {
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } => {
            if method_sig_id >= 0 {
                Some(method_sig_id)
            } else {
                None
            }
        }
        TypeData::AliasType { original_type_id, .. } => function_sig_of_type(scene, original_type_id),
        _ => None,
    }
}

fn lexical_offset(scene: &Scene, method_id: i32) -> usize {
    let Some(signature) = scene.registry.method_sig_canonicalizer.get(method_id as usize) else {
        return 0;
    };
    let Some(first) = signature.method_sub_signature.parameters.first() else {
        return 0;
    };
    match scene.registry.type_canonicalizer.get(first.type_id) {
        Some(TypeData::LexicalEnv { .. }) => 1,
        _ => 0,
    }
}

fn parameter_type_id(scene: &Scene, method_id: i32, arg_index: usize) -> Option<u32> {
    let signature = scene.registry.method_sig_canonicalizer.get(method_id as usize)?;
    let index = arg_index + lexical_offset(scene, method_id);
    signature.method_sub_signature.parameters.get(index).map(|parameter| parameter.type_id)
}

fn function_slot_sig(scene: &Scene, method_id: i32, arg_index: usize) -> Option<i32> {
    let type_id = parameter_type_id(scene, method_id, arg_index)?;
    function_sig_of_type(scene, type_id)
}

fn is_callback_class_type(scene: &Scene, type_id: u32) -> bool {
    let mut current = type_id;
    for _ in 0..8 {
        match scene.registry.type_canonicalizer.get(current) {
            Some(TypeData::AliasType { original_type_id, .. }) => current = original_type_id,
            _ => break,
        }
    }
    let Some(name) = class_name_of_type(scene, current) else {
        return false;
    };
    let short_name = match name.rfind('.') {
        Some(dot) => &name[dot + 1..],
        None => name.as_str(),
    };
    matches!(short_name, "Callback" | "AsyncCallback" | "ErrorCallback" | "Function")
}

fn local_def_map(scene: &Scene, method_id: i32) -> HashMap<String, u32> {
    let mut defs: HashMap<String, u32> = HashMap::new();
    let Some(method) = scene.get_method(method_id as u32) else {
        return defs;
    };
    let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
        return defs;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return defs;
    };
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let StmtKind::Assign { left, right } = scene.ir_arena.stmt(stmt_id).kind else {
                continue;
            };
            if let ValueData::Local(local) = scene.ir_arena.value(left) {
                defs.entry(crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string()).or_insert(right.into());
            }
        }
    }
    defs
}

fn resolve_origin(scene: &Scene, cache: &mut HashMap<i32, HashMap<String, u32>>, method_id: i32, value_id: u32) -> Option<BindingNode> {
    let mut method = method_id;
    let mut current = value_id;
    for _ in 0..8 {
        match scene.ir_arena.value(current.into()) {
            ValueData::ParameterRef { index, .. } => {
                let offset = lexical_offset(scene, method);
                let index = *index as usize;
                return if index >= offset { Some(BindingNode::Param(method, index - offset)) } else { None };
            }
            ValueData::InstanceFieldRef { field, .. } => return Some(BindingNode::Field(field.get_field_sig_id())),
            ValueData::ClosureFieldRef { field_name_id, .. } => {
                let field_name_id = *field_name_id;
                let owner = scene.get_method(method as u32).and_then(|method| method.outer_method_sig_id)? as i32;
                let field_name = scene.ir_arena.strings.get(field_name_id);
                let captured = cache.entry(owner).or_insert_with(|| local_def_map(scene, owner)).get(field_name).copied()?;
                method = owner;
                current = captured;
            }
            ValueData::Local(local) => {
                let defined = cache
                    .entry(method)
                    .or_insert_with(|| local_def_map(scene, method))
                    .get(crate::base::ir::local_str(&scene.ir_arena.strings, local))
                    .copied()?;
                current = defined;
            }
            _ => return None,
        }
    }
    None
}

fn resolve_method_named(scene: &Scene, class_id: i32, name: &str) -> Option<i32> {
    if let Some(class) = scene.get_class(class_id) {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) == name
                && let Some(sig_id) = method.get_method_sig_id()
            {
                return Some(sig_id as i32);
            }
        }
    }
    let mut hit: Option<i32> = None;
    for class in scene.get_all_classes() {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) != name {
                continue;
            }
            let Some(sig_id) = method.get_method_sig_id() else {
                continue;
            };
            let sig_id = sig_id as i32;
            if hit.is_some() && hit != Some(sig_id) {
                return None;
            }
            hit = Some(sig_id);
        }
    }
    hit
}

fn declared_class_name(scene: &Scene, sig_id: i32) -> Option<String> {
    let signature = scene.registry.method_sig_canonicalizer.get(sig_id as usize)?;
    if let Some(temp_id) = signature.declaring_class_temp_sig_id {
        return scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.class_name.clone());
    }
    if signature.declaring_class_sig_id > 0 {
        return scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id as usize)
            .map(|signature| signature.class_name.clone());
    }
    None
}

fn is_container_non_invoking(class_name: &str, method_name: &str) -> bool {
    match class_name {
        "Array" => matches!(method_name, "push" | "unshift" | "splice" | "indexOf" | "lastIndexOf" | "includes"),
        "Map" | "WeakMap" => matches!(method_name, "set" | "get" | "has" | "delete"),
        "Set" | "WeakSet" => matches!(method_name, "add" | "has" | "delete"),
        _ => false,
    }
}

fn method_has_body(scene: &Scene, sig_id: i32) -> bool {
    scene.get_method(sig_id as u32).map(|method| method.get_body().is_some()).unwrap_or(false)
}

fn no_cfg_callback_target(scene: &Scene, caller_class_id: i32, value_id: u32, slot_sig: Option<i32>) -> Option<i32> {
    let ValueData::Local(local) = scene.ir_arena.value(value_id.into()) else {
        return None;
    };
    if let Some(target) = resolve_method_named(scene, caller_class_id, crate::base::ir::local_str(&scene.ir_arena.strings, local)) {
        if method_has_body(scene, target) {
            return Some(target);
        }
    }
    let typed = function_sig_of_type(scene, local.type_id)?;
    if Some(typed) == slot_sig || !method_has_body(scene, typed) {
        return None;
    }
    Some(typed)
}

fn resolve_function_value(scene: &Scene, class_id: i32, value_id: u32) -> Option<i32> {
    let ValueData::Local(local) = scene.ir_arena.value(value_id.into()) else {
        return None;
    };
    if let Some(sig) = function_sig_of_type(scene, local.type_id) {
        return Some(sig);
    }
    resolve_method_named(scene, class_id, crate::base::ir::local_str(&scene.ir_arena.strings, local))
}

pub(super) fn invoked_fields(scene: &Scene) -> HashSet<i32> {
    let mut fields: HashSet<i32> = HashSet::new();
    for class in scene.get_all_classes() {
        for method in class.get_methods(&scene.registry, true) {
            collect_invoked_fields(scene, &method, &mut fields);
        }
    }
    fields
}

fn collect_invoked_fields(scene: &Scene, method: &crate::model::ark_method::ArkMethod, fields: &mut HashSet<i32>) {
    let Some(sig_id) = method.get_method_sig_id() else {
        return;
    };
    let mut cache: HashMap<i32, HashMap<String, u32>> = HashMap::new();
    let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
        return;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return;
    };
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            collect_stmt_invoked_fields(scene, stmt_id, sig_id as i32, &mut cache, fields);
        }
    }
}

fn collect_stmt_invoked_fields(scene: &Scene, stmt_id: StmtId, method_id: i32, cache: &mut HashMap<i32, HashMap<String, u32>>, fields: &mut HashSet<i32>) {
    let value_id = match scene.ir_arena.stmt(stmt_id).kind {
        StmtKind::Invoke { invoke_expr } => invoke_expr,
        StmtKind::Assign { right, .. } => right,
        _ => return,
    };
    let ValueData::PtrInvokeExpr { ptr, .. } = scene.ir_arena.value(value_id) else {
        return;
    };
    let Some(BindingNode::Field(field)) = resolve_origin(scene, cache, method_id, (*ptr).into()) else {
        return;
    };
    fields.insert(field);
}

pub(super) fn process_callbacks(scene: &Scene, method_id: i32, invoked: &HashSet<i32>, engine: &mut CallbackEngine) -> (Vec<(i32, i32, u32)>, HashSet<u32>) {
    let mut edges: Vec<(i32, i32, u32)> = Vec::new();
    let mut handled: HashSet<u32> = HashSet::new();
    let Some(method) = scene.get_method(method_id as u32) else {
        return (edges, handled);
    };
    let caller_class_id = method.declaring_class_id;
    let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
        return (edges, handled);
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return (edges, handled);
    };
    let mut defs_cache: HashMap<i32, HashMap<String, u32>> = HashMap::new();
    let mut context = CallbackScanContext {
        scene,
        method_id,
        caller_class_id,
        invoked,
        engine,
        defs_cache: &mut defs_cache,
        edges: &mut edges,
        handled: &mut handled,
    };
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let value_id = match scene.ir_arena.stmt(stmt_id).kind {
                StmtKind::Invoke { invoke_expr } => invoke_expr,
                StmtKind::Assign { right, .. } => right,
                _ => continue,
            };
            process_callback_stmt(&mut context, stmt_id, value_id);
        }
    }
    (edges, handled)
}

struct CallbackScanContext<'a> {
    scene: &'a Scene,
    method_id: i32,
    caller_class_id: i32,
    invoked: &'a HashSet<i32>,
    engine: &'a mut CallbackEngine,
    defs_cache: &'a mut HashMap<i32, HashMap<String, u32>>,
    edges: &'a mut Vec<(i32, i32, u32)>,
    handled: &'a mut HashSet<u32>,
}

fn process_callback_stmt(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, value_id: ValueId) {
    if process_callback_named_or_field_stmt(context, stmt_id, value_id) {
        return;
    }
    match context.scene.ir_arena.value(value_id) {
        ValueData::PtrInvokeExpr { ptr, .. } => process_callback_ptr_invoke(context, stmt_id, *ptr),
        ValueData::StaticInvokeExpr { invoke } | ValueData::InstanceInvokeExpr { invoke, .. } => process_callback_direct_invoke(context, stmt_id, invoke),
        _ => {}
    }
}

fn process_callback_named_or_field_stmt(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, value_id: ValueId) -> bool {
    if process_named_callback_invoke(context, stmt_id, value_id) {
        return true;
    }
    process_field_callback_assign(context, stmt_id, value_id)
}

fn process_named_callback_invoke(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, value_id: ValueId) -> bool {
    let (ValueData::StaticInvokeExpr { invoke } | ValueData::InstanceInvokeExpr { invoke, .. }) = context.scene.ir_arena.value(value_id) else {
        return false;
    };
    if invoke.method_sig_id >= 0 {
        return false;
    }
    let Some(name) = invoke.method_name.as_deref() else {
        return false;
    };
    let defined = {
        let defs = context.defs_cache.entry(context.method_id).or_insert_with(|| local_def_map(context.scene, context.method_id));
        defs.get(name).copied()
    };
    let origin = defined.and_then(|value_id| resolve_origin(context.scene, context.defs_cache, context.method_id, value_id));
    let Some(node) = origin else {
        return false;
    };
    context.edges.extend(context.engine.add_site(node, context.method_id, stmt_id.into()));
    context.handled.insert(stmt_id.into());
    true
}

fn process_field_callback_assign(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, value_id: ValueId) -> bool {
    let StmtKind::Assign { left, .. } = context.scene.ir_arena.stmt(stmt_id).kind else {
        return false;
    };
    let ValueData::InstanceFieldRef { field, .. } = context.scene.ir_arena.value(left) else {
        return false;
    };
    if !context.invoked.contains(&field.get_field_sig_id()) {
        return false;
    }
    match resolve_origin(context.scene, context.defs_cache, context.method_id, value_id.into()) {
        Some(origin) => context.edges.extend(context.engine.link(origin, BindingNode::Field(field.get_field_sig_id()))),
        None => {
            if let Some(target) = resolve_function_value(context.scene, context.caller_class_id, value_id.into()) {
                context.edges.extend(context.engine.add_target(BindingNode::Field(field.get_field_sig_id()), target));
            }
        }
    }
    true
}

fn process_callback_ptr_invoke(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, ptr: ValueId) {
    if let ValueData::Local(local) = context.scene.ir_arena.value(ptr) {
        if let Some(target) = function_sig_of_type(context.scene, local.type_id) {
            if method_has_body(context.scene, target) {
                context.edges.push((context.method_id, target, stmt_id.into()));
            }
        }
    }
    if let Some(node) = resolve_origin(context.scene, context.defs_cache, context.method_id, ptr.into()) {
        context.edges.extend(context.engine.add_site(node, context.method_id, stmt_id.into()));
    }
}

fn process_callback_direct_invoke(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, invoke: &crate::base::ir::InvokeExprData) {
    if invoke.method_sig_id < 0 {
        return;
    }
    let callee = invoke.method_sig_id;
    let callee_has_body = context.scene.get_method(callee as u32).map(|method| method.get_body().is_some()).unwrap_or(false);
    if callee_has_body {
        process_body_callback_invoke(context, invoke, callee);
    } else {
        process_no_body_callback_invoke(context, stmt_id, invoke, callee);
    }
}

fn process_no_body_callback_invoke(context: &mut CallbackScanContext<'_>, stmt_id: StmtId, invoke: &crate::base::ir::InvokeExprData, callee: i32) {
    let class_name = declared_class_name(context.scene, callee).unwrap_or_default();
    let method_name = invoke.method_name.as_deref().unwrap_or_default().to_string();
    if is_container_non_invoking(&class_name, &method_name) {
        return;
    }
    for (arg_index, arg_value) in context.scene.ir_arena.invoke_args_of(invoke).iter().enumerate() {
        let slot_sig = function_slot_sig(context.scene, callee, arg_index);
        let callback_class_slot = parameter_type_id(context.scene, callee, arg_index)
            .map(|type_id| is_callback_class_type(context.scene, type_id))
            .unwrap_or(false);
        let arg_is_function = match context.scene.ir_arena.value(*arg_value) {
            ValueData::Local(local) => {
                function_sig_of_type(context.scene, local.type_id).is_some()
                    || is_callback_class_type(context.scene, local.type_id)
                    || crate::base::ir::local_str(&context.scene.ir_arena.strings, local).starts_with("%AM")
            }
            _ => false,
        };
        if slot_sig.is_none() && !callback_class_slot && !arg_is_function {
            continue;
        }
        if let Some(target) = no_cfg_callback_target(context.scene, context.caller_class_id, (*arg_value).into(), slot_sig) {
            context.edges.push((context.method_id, target, stmt_id.into()));
        }
    }
}

fn process_body_callback_invoke(context: &mut CallbackScanContext<'_>, invoke: &crate::base::ir::InvokeExprData, callee: i32) {
    for (arg_index, arg_value) in context.scene.ir_arena.invoke_args_of(invoke).iter().enumerate() {
        let slot_sig = function_slot_sig(context.scene, callee, arg_index);
        let callback_class_slot = parameter_type_id(context.scene, callee, arg_index)
            .map(|type_id| is_callback_class_type(context.scene, type_id))
            .unwrap_or(false);
        let arg_type_id = value_type_id(context.scene, (*arg_value).into());
        let arg_function_sig = arg_type_id.and_then(|type_id| function_sig_of_type(context.scene, type_id));
        let arg_callback_class = arg_type_id.map(|type_id| is_callback_class_type(context.scene, type_id)).unwrap_or(false);
        if slot_sig.is_none() && !callback_class_slot && arg_function_sig.is_none() && !arg_callback_class {
            continue;
        }
        let slot = BindingNode::Param(callee, arg_index);
        match resolve_origin(context.scene, context.defs_cache, context.method_id, (*arg_value).into()) {
            Some(origin) => context.edges.extend(context.engine.link(origin, slot)),
            None => process_unresolved_callback_target(context, *arg_value, slot, slot_sig, arg_function_sig),
        }
    }
}

fn process_unresolved_callback_target(context: &mut CallbackScanContext<'_>, arg_value: ValueId, slot: BindingNode, slot_sig: Option<i32>, arg_function_sig: Option<i32>) {
    let target = match arg_function_sig {
        Some(sig) if Some(sig) != slot_sig => Some(sig),
        _ => match context.scene.ir_arena.value(arg_value) {
            ValueData::Local(local) => resolve_method_named(context.scene, context.caller_class_id, crate::base::ir::local_str(&context.scene.ir_arena.strings, local)),
            _ => None,
        },
    };
    if let Some(target) = target {
        context.edges.extend(context.engine.add_target(slot, target));
    }
}

pub(in crate::graph) fn invoke_of_stmt(scene: &Scene, stmt: u32) -> Option<(InvokeKind, u32)> {
    let value_id = match scene.ir_arena.stmt(StmtId::from(stmt)).kind {
        StmtKind::Invoke { invoke_expr } => invoke_expr,
        StmtKind::Assign { right, .. } => right,
        _ => return None,
    };
    let kind = match scene.ir_arena.value(value_id) {
        ValueData::StaticInvokeExpr { .. } => InvokeKind::Static,
        ValueData::InstanceInvokeExpr { .. } => InvokeKind::Instance,
        ValueData::PtrInvokeExpr { .. } => InvokeKind::Ptr,
        _ => return None,
    };
    Some((kind, value_id.get()))
}

pub(in crate::graph) fn invoke_data_of(scene: &Scene, value_id: u32) -> Option<&crate::base::ir::InvokeExprData> {
    match scene.ir_arena.value(ValueId::from(value_id)) {
        ValueData::StaticInvokeExpr { invoke } | ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::PtrInvokeExpr { invoke, .. } => Some(invoke),
        _ => None,
    }
}

pub(in crate::graph) fn value_type_id(scene: &Scene, value_id: u32) -> Option<u32> {
    match scene.ir_arena.value(ValueId::from(value_id)) {
        ValueData::Local(local) => Some(local.type_id),
        ValueData::ParameterRef { param_type_id, .. } => Some(*param_type_id),
        ValueData::ThisRef { type_id } | ValueData::ClosureFieldRef { type_id, .. } => Some(*type_id),
        ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => {
            if let Some(type_id) = field.instantiated_type_id {
                return Some(type_id.into());
            }
            usize::try_from(field.get_field_sig_id())
                .ok()
                .and_then(|id| scene.registry.field_sig_canonicalizer.get(id))
                .map(|signature| signature.type_id)
        }
        _ => None,
    }
}

fn signature_text(scene: &Scene, sig_id: i32) -> String {
    scene
        .registry
        .method_sig_canonicalizer
        .get(sig_id as usize)
        .map(|signature| signature.to_string_repr(&scene.registry))
        .unwrap_or_default()
}

pub(in crate::graph) fn ensure_graph_node(scene: &Scene, graph: &mut CallGraph, sig_id: i32) {
    if sig_id < 0 || graph.get_node(sig_id).is_some() {
        return;
    }
    graph.add_node_with(sig_id, &signature_text(scene, sig_id), CallGraphNodeKind::Real, is_sdk_method(scene, sig_id));
}

pub(in crate::graph) fn class_of_key(scene: &Scene, info: &ClassInfo, key: ClassKey) -> Option<ArkClass> {
    match normalize_key(info, key) {
        ClassKey::Real(id) => scene.get_class(id),
        ClassKey::Temp(_) => None,
    }
}

fn is_container_non_invoking_name(method_name: &str) -> bool {
    matches!(
        method_name,
        "push" | "unshift" | "splice" | "indexOf" | "lastIndexOf" | "includes" | "set" | "get" | "has" | "delete" | "add"
    )
}

pub(super) fn should_synthesize_virtual_callback(scene: &Scene, sig_id: i32) -> bool {
    let Some(method) = scene.get_method(sig_id as u32) else {
        return false;
    };
    let Some(class) = scene.get_class(method.declaring_class_id) else {
        return false;
    };
    let Some(file) = scene.registry.file_sig_canonicalizer.get(class.declaring_file_id as usize) else {
        return false;
    };
    let project_name = file.project_name.as_str();
    let sdk = class.declaring_file_id < scene.registry.first_project_file_sig_id();
    let method_name = method.get_name(&scene.registry);
    if sdk && project_name != crate::sdk::BUILT_IN_NAME {
        return true;
    }
    if project_name == crate::base::names::synthetic::UNKNOWN_PROJECT_NAME {
        return !is_container_non_invoking_name(&method_name);
    }
    if sdk && project_name == crate::sdk::BUILT_IN_NAME {
        return !is_container_non_invoking(&class.get_name(&scene.registry), &method_name);
    }
    false
}

pub(super) fn constructor_from_new(scene: &Scene, info: &ClassInfo, stmt: u32) -> Option<i32> {
    let statement = scene.ir_arena.stmt(StmtId::from(stmt));
    let StmtKind::Assign { left, .. } = statement.kind else {
        return None;
    };
    let ValueData::Local(local) = scene.ir_arena.value(left) else {
        return None;
    };
    let declaring = local.get_declaring_stmt()?;
    let StmtKind::Assign { right, .. } = scene.ir_arena.stmt(declaring).kind else {
        return None;
    };
    let ValueData::NewExpr { class_type_id } = scene.ir_arena.value(right) else {
        return None;
    };
    let key = normalize_key(info, class_key_of_type(scene, *class_type_id)?);
    let class = class_of_key(scene, info, key)?;
    let constructor = class.get_method_with_name(&scene.registry, CONSTRUCTOR_NAME)?;
    constructor.get_method_sig_id().map(|id| id as i32)
}

pub(in crate::graph) fn base_is_this(scene: &Scene, value_id: u32) -> bool {
    match scene.ir_arena.value(ValueId::from(value_id)) {
        ValueData::Local(local) => crate::base::ir::local_str(&scene.ir_arena.strings, local) == "this",
        ValueData::ThisRef { .. } => true,
        _ => false,
    }
}
