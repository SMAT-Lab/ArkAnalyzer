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

use super::super::detail_timer;
use super::super::passes::declarations::infer_method_parameters;
use super::super::timer;
use super::super::types::resolve::resolve_unclear_type;
use super::super::types::resolve::resolve_unclear_type_in_file;
use super::infer_stmt;
use super::infer_value;
use crate::base::ir::StmtKind;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::inference::scratch::ASSIGN_NANOS;
use crate::inference::scratch::IBRANCH_NANOS;
use crate::inference::scratch::INVOKE_NANOS;
use crate::inference::scratch::STMT_NANOS;
use crate::inference::scratch::VALUE_CLONE_NANOS;
use crate::inference::scratch::VALUE_KIND_NANOS;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;
use crate::scene::Scene;
use std::collections::HashSet;

pub(in crate::inference) fn collect_class_ids(file: &ArkFile, reg: &Registry, ids: &mut Vec<i32>) {
    ids.extend(file.get_top_class_sig_ids().iter().map(|&id| id as i32));
    for &namespace_id in file.get_top_namespace_sig_ids() {
        collect_namespace_class_ids(reg, namespace_id, ids);
    }
}

fn collect_namespace_class_ids(reg: &Registry, namespace_id: u32, ids: &mut Vec<i32>) {
    let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(namespace_id as usize) else {
        return;
    };
    ids.extend(namespace.get_top_class_sig_ids().iter().map(|&id| id as i32));
    for &child_id in namespace.get_top_namespace_sig_ids() {
        collect_namespace_class_ids(reg, child_id, ids);
    }
}

pub(in crate::inference) fn infer_class(scene: &mut Scene, fields: &[InferField], methods: &[InferMethod]) {
    let fields_started = detail_timer(scene);
    for field in fields {
        infer_field(scene, field);
    }
    if let Some(fields_started) = fields_started {
        scene.statistics.count("infer.field_ms", fields_started.elapsed().as_millis() as u64);
    }
    let methods_started = detail_timer(scene);
    for method in methods {
        infer_method(scene, method);
    }
    if let Some(methods_started) = methods_started {
        scene.statistics.count("infer.class_methods_ms", methods_started.elapsed().as_millis() as u64);
    }
}

pub(in crate::inference) fn is_unknown_type(scene: &Scene, type_id: u32) -> bool {
    type_id == 0 || matches!(scene.registry.type_canonicalizer.get_ref(type_id), Some(TypeData::Unknown) | None)
}

fn infer_field(scene: &mut Scene, field: &InferField) {
    if is_unclear(field.get_type_id(&scene.registry)) {
        let scope_file = scene
            .registry
            .class_sig_canonicalizer
            .get_model(field.declaring_class_id.max(0) as usize)
            .map(|class| class.declaring_file_id);
        let resolved = match scope_file {
            Some(file_id) => resolve_unclear_type_in_file(scene, field.get_type_id(&scene.registry), file_id),
            None => resolve_unclear_type(scene, field.get_type_id(&scene.registry)),
        };
        if let Some(type_id) = resolved {
            if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field.field_sig_id as usize) {
                signature.type_id = type_id;
            }
        }
    }
    let mut visited = HashSet::new();
    for &stmt in &field.initializer {
        visited.clear();
        infer_stmt(scene, None, stmt, &mut visited);
    }
    // A field declared as `UnknownElement[] = []` whose element name never resolves takes the
    // empty-array initializer's any[] (TS field inference), while a resolvable element (resolved
    // above) keeps its proper array type.
    let field_type_now = field.get_type_id(&scene.registry);
    let unresolved_array = match scene.registry.type_canonicalizer.get_ref(field_type_now) {
        Some(TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        }) => {
            if matches!(scene.registry.type_canonicalizer.get_ref(*base_type_id), Some(TypeData::UnclearReference { .. })) {
                Some((*dimension, *readonly_flag))
            } else {
                None
            }
        }
        _ => None,
    };
    if let Some((dimension, readonly_flag)) = unresolved_array {
        if apply_unresolved_array_type(scene, field.field_sig_id, &field.initializer, dimension, readonly_flag) {
            return;
        }
    }
    if !is_unknown_type(scene, field.get_type_id(&scene.registry)) {
        return;
    }
    let Some(last) = field.initializer.last().copied() else {
        return;
    };
    let initializer_value = match scene.ir_arena.stmt(last.into()).kind.clone() {
        StmtKind::Assign { right, .. } => right,
        StmtKind::Invoke { invoke_expr } => invoke_expr,
        _ => return,
    };
    let type_id = infer_value(scene, initializer_value.into(), &mut HashSet::new());
    if is_unclear(type_id) {
        return;
    }
    if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field.field_sig_id as usize) {
        signature.type_id = type_id;
    }
}

fn apply_unresolved_array_type(scene: &mut Scene, field_sig_id: i32, initializer: &[u32], dimension: u32, readonly_flag: Option<bool>) -> bool {
    let Some(&last) = initializer.last() else {
        return false;
    };
    let StmtKind::Assign { right, .. } = scene.ir_arena.stmt(last.into()).kind else {
        return false;
    };
    let init_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
    let init_is_any_array = matches!(
        scene.registry.type_canonicalizer.get_ref(init_type),
        Some(TypeData::Array { base_type_id, .. }) if matches!(scene.registry.type_canonicalizer.get_ref(*base_type_id), Some(TypeData::Any))
    );
    if !init_is_any_array {
        return false;
    }
    let any = scene.registry.any_type_id();
    let new_type = scene.registry.array_type_id(any, dimension, readonly_flag);
    if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
        signature.type_id = new_type;
    }
    true
}

/// The fields of a class that inference needs, copied without cloning the field models.
pub(in crate::inference) struct InferField {
    field_sig_id: i32,
    declaring_class_id: i32,
    initializer: Vec<u32>,
}

impl InferField {
    fn from_model(field: &ArkField) -> Self {
        Self {
            field_sig_id: field.get_field_sig_id(),
            declaring_class_id: field.get_declaring_class_id(),
            initializer: field.get_initializer().to_vec(),
        }
    }

    fn get_type_id(&self, reg: &Registry) -> u32 {
        if self.field_sig_id >= 0 {
            if let Some(signature) = reg.field_sig_canonicalizer.get_ref(self.field_sig_id as usize) {
                return signature.type_id;
            }
        }
        reg.field_sig_canonicalizer.get_ref(0).unwrap().type_id
    }
}

pub(in crate::inference) fn collect_class_fields(scene: &Scene, class: &ArkClass) -> Vec<InferField> {
    let mut fields = Vec::with_capacity(class.top_static_field_sig_ids.len() + class.top_field_sig_ids.len());
    for &id in class.top_static_field_sig_ids.iter().chain(class.top_field_sig_ids.iter()) {
        if let Some(field) = scene.registry.field_sig_canonicalizer.get_model(id as usize) {
            fields.push(InferField::from_model(field));
        }
    }
    fields
}

/// The fields of a method that inference needs, copied without cloning the method model.
pub(in crate::inference) struct InferMethod {
    pub(in crate::inference) signature_id: Option<u32>,
    pub(in crate::inference) body: Option<std::sync::Arc<crate::model::ark_body::ArkBody>>,
    pub(in crate::inference) generic_type_ids: Option<Vec<u32>>,
    pub(in crate::inference) stmt_ids: Option<Vec<u32>>,
}

impl InferMethod {
    fn from_model(method: &ArkMethod) -> Self {
        Self {
            signature_id: method.get_method_sig_id(),
            body: method.body.clone(),
            generic_type_ids: method.get_generic_type_ids().map(|ids| ids.to_vec()),
            stmt_ids: None,
        }
    }
}

pub(in crate::inference) struct PreparedClass {
    pub(in crate::inference) fields: Vec<InferField>,
    pub(in crate::inference) methods: Vec<InferMethod>,
}

pub(in crate::inference) fn prepare_class(scene: &Scene, class_id: i32) -> Option<PreparedClass> {
    let class = scene.registry.class_sig_canonicalizer.get_model(class_id as usize)?;
    let fields = collect_class_fields(scene, class);
    let mut methods = Vec::new();
    for method_id in class.get_method_ids(&scene.registry, true) {
        let Some(model) = scene.registry.method_sig_canonicalizer.get_model(method_id.get() as usize) else {
            continue;
        };
        let mut method = InferMethod::from_model(model);
        method.stmt_ids = method
            .body
            .as_deref()
            .and_then(|body| body.get_cfg())
            .and_then(|cfg_id| scene.cfgs.get(cfg_id as usize))
            .map(|cfg| cfg.iter_stmts().map(|stmt| stmt.get()).collect());
        methods.push(method);
    }
    Some(PreparedClass { fields, methods })
}

fn infer_method(scene: &mut Scene, method: &InferMethod) {
    let started = timer(scene);
    let params_started = detail_timer(scene);
    infer_method_parameters(scene, method.signature_id);
    if let Some(params_started) = params_started {
        scene.statistics.count("infer.param_ns", params_started.elapsed().as_nanos() as u64);
    }
    let Some(body) = method.body.as_deref() else {
        record_method_time(scene, started);
        return;
    };
    let Some(cfg_id) = body.get_cfg() else {
        record_method_time(scene, started);
        return;
    };
    let computed_stmt_ids;
    let stmt_ids: &[u32] = match &method.stmt_ids {
        Some(ids) => ids.as_slice(),
        None => {
            computed_stmt_ids = scene.cfgs[cfg_id as usize].iter_stmts().map(|stmt| stmt.get()).collect::<Vec<u32>>();
            &computed_stmt_ids
        }
    };
    let stmt_started = timer(scene);
    let previous_class = scene.current_inference_class;
    scene.current_inference_class = method
        .signature_id
        .and_then(|signature_id| scene.registry.method_sig_canonicalizer.get_ref(signature_id as usize))
        .map(|signature| signature.declaring_class_sig_id)
        .unwrap_or(-1);
    let mut visited = HashSet::new();
    for &stmt_id in stmt_ids {
        visited.clear();
        infer_stmt(scene, Some(method), stmt_id, &mut visited);
    }
    scene.current_inference_class = previous_class;
    record_method_timing_details(scene, stmt_started);
    record_method_time(scene, started);
}

fn record_method_time(scene: &mut Scene, started: Option<std::time::Instant>) {
    if let Some(started) = started {
        scene.statistics.count("infer.method_ms", started.elapsed().as_millis() as u64);
    }
}

fn record_method_timing_details(scene: &mut Scene, stmt_started: Option<std::time::Instant>) {
    let Some(stmt_started) = stmt_started else {
        return;
    };
    scene.statistics.count("infer.stmt_ms", stmt_started.elapsed().as_millis() as u64);
    if !crate::dfx::statistics::StageStatistics::detailed_timing_enabled() {
        return;
    }
    let clone_nanos = VALUE_CLONE_NANOS.with(|nanos| nanos.replace(0));
    if clone_nanos > 0 {
        scene.statistics.count("infer.value_clone_ns", clone_nanos);
    }
    flush_stmt_timings(scene);
    flush_assign_timings(scene);
    flush_value_timings(scene);
    flush_invoke_timings(scene);
    flush_ibranch_timings(scene);
}

fn record_timing_group<const N: usize>(scene: &mut Scene, names: &[&str], cells: &[std::cell::Cell<u64>; N]) {
    let mut nanos = [0u64; N];
    for (index, cell) in cells.iter().enumerate() {
        nanos[index] = cell.replace(0);
    }
    for (name, nanos) in names.iter().zip(nanos) {
        if nanos > 0 {
            scene.statistics.count(name, nanos);
        }
    }
}

fn flush_stmt_timings(scene: &mut Scene) {
    let names = [
        "infer.stmt_ns",
        "infer.stmt_assign_ns",
        "infer.stmt_invoke_ns",
        "infer.stmt_cond_ns",
        "infer.stmt_return_ns",
        "infer.stmt_throw_ns",
    ];
    STMT_NANOS.with(|cells| record_timing_group(scene, &names, cells));
}

fn flush_assign_timings(scene: &mut Scene) {
    let names = ["infer.assign_right_ns", "infer.assign_assign_type_ns", "infer.assign_left_ns", "infer.assign_field_ns"];
    ASSIGN_NANOS.with(|cells| record_timing_group(scene, &names, cells));
}

fn flush_value_timings(scene: &mut Scene) {
    let names = [
        "infer.value_local_ns",
        "infer.value_constant_ns",
        "infer.value_refs_ns",
        "infer.value_arrayref_ns",
        "infer.value_instancefield_ns",
        "infer.value_staticfield_ns",
        "infer.value_globalref_ns",
        "infer.value_instanceinvoke_ns",
        "infer.value_staticinvoke_ns",
        "infer.value_ptrinvoke_ns",
        "infer.value_new_ns",
        "infer.value_binop_ns",
        "infer.value_phi_ns",
        "infer.value_unop_ns",
        "infer.value_expr_ns",
        "infer.value_other_ns",
    ];
    VALUE_KIND_NANOS.with(|cells| record_timing_group(scene, &names, cells));
}

fn flush_invoke_timings(scene: &mut Scene) {
    let names = [
        "infer.invoke_raw_ns",
        "infer.invoke_header_ns",
        "infer.invoke_class_ns",
        "infer.invoke_direct_ns",
        "infer.invoke_super_ns",
        "infer.invoke_find_sig_ns",
        "infer.invoke_function_ns",
        "infer.invoke_tail_ns",
        "infer.invoke_spec_ns",
    ];
    INVOKE_NANOS.with(|cells| record_timing_group(scene, &names, cells));
}

fn flush_ibranch_timings(scene: &mut Scene) {
    let names = [
        "infer.ibranch_ctor_ns",
        "infer.ibranch_resolve_ns",
        "infer.ibranch_name_ns",
        "infer.ibranch_class_ns",
        "infer.ibranch_tail_ns",
        "infer.ibranch_class_resolve_ns",
        "infer.ibranch_class_name_ns",
        "infer.ibranch_class_field_ns",
        "infer.ibranch_cls_type_fetch_ns",
        "infer.ibranch_cls_union_ns",
        "infer.ibranch_cls_unused_ns",
        "infer.ibranch_cls_builtin_ns",
        "infer.ibranch_cls_canonical_ns",
        "infer.ibranch_cls_temp_ns",
        "infer.ibranch_cls_unused2_ns",
        "infer.ibranch_cls_unused3_ns",
    ];
    IBRANCH_NANOS.with(|cells| record_timing_group(scene, &names, cells));
}
