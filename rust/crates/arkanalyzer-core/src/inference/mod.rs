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

use crate::inference::scratch::IBRANCH_NANOS;
use crate::inference::scratch::INFER_SCRATCH;
use crate::inference::scratch::INFERRED_PARAM_SIGS;
use crate::inference::scratch::INVOKE_NANOS;
use crate::inference::scratch::RESOLVED_NEWARRAY_BASES;
mod calls;
mod closures;
mod imports;
mod lookup;
mod members;
mod passes;
mod scratch;
pub mod sdk;
mod types;
mod values;

use crate::base::ir::ValueData;
use crate::scene::Scene;
use calls::overload::resolve_function_reference_locals;
use calls::resolve_instance_invokes;
use closures::resolve_bound_function_locals;
use closures::resolve_captured_function_pointer_calls;
use closures::resolve_closure_field_types;
use closures::resolve_closure_invoke_args;
use closures::resolve_ptr_invokes;
use imports::resolve_default_import_instances;
use imports::resolve_dynamic_import_members;
use imports::resolve_namespace_class_constructors;
use imports::resolve_namespace_import_invokes;
use imports::resolve_namespace_var_accesses;
use members::resolve_accessor_refs;
use members::resolve_instance_field_refs;
use passes::calls::resolve_array_callback_parameters;
use passes::calls::resolve_callback_parameters;
use passes::calls::resolve_function_field_invokes;
use passes::calls::resolve_invoke_argument_types;
use passes::calls::resolve_unclear_invoke_return_types;
use passes::calls::sync_invoke_signature_returns;
pub(crate) use passes::calls::{hydrate_invoke_signatures, hydrate_invoke_signatures_streaming};
use passes::declarations::finalize_struct_constructor_params;
use passes::declarations::finalize_void_returns;
use passes::declarations::resolve_enum_member_field_types;
use passes::declarations::resolve_enum_member_locals;
use passes::declarations::sync_signature_parameter_locals;
pub(crate) use passes::declarations::{resolve_alias_new_exprs, resolve_alias_new_exprs_streaming, resolve_unclear_constructors, resolve_unclear_constructors_streaming};
use passes::generics::resolve_class_generic_locals;
use passes::generics::resolve_generic_constraints;
use passes::modules::resolve_local_export_types;
pub(crate) use passes::modules::{expand_export_all, resolve_export_aliases};
use passes::static_invokes::resolve_new_exprs;
use passes::static_invokes::resolve_static_invokes;
use passes::values::propagate_local_types;
use passes::values::resolve_accessor_assignments;
use passes::values::resolve_array_refs;
use passes::values::resolve_unclear_locals;
use passes::values::restore_anonymous_init_this_types;
use passes::values::sync_keyof_parameter_values;
use passes::values::sync_parameter_refs;
use passes::values::sync_super_locals;
use passes::values::sync_this_locals;
pub(crate) use passes::values::sync_unknown_field_locals;
use passes::values::sync_unknown_invoke_locals;
use types::alias::resolve_alias_type_defines;
use types::alias::resolve_type_aliases;
use values::method::collect_class_ids;
use values::method::infer_class;
use values::method::prepare_class;
use values::propagate::infer_async_return_promises;
use values::propagate::propagate_anonymous_assignment_types;
use values::propagate::propagate_assigned_source_types;
use values::propagate::propagate_assigned_types;
use values::propagate::resolve_binop_types;
use values::propagate::resolve_cast_exprs;
use values::propagate::resolve_condition_exprs;
use values::propagate::resolve_field_assignment_types;
use values::propagate::resolve_for_of_cast_types;
use values::propagate::resolve_invoke_assign_locals;
use values::propagate::resolve_return_types_from_locals;

fn rewrite_value(scene: &mut Scene, index: usize, value: ValueData) {
    crate::base::ir::operands::rewrite_value_operands(&mut scene.ir_arena, index, value);
}

#[doc(alias = "inferTypes")]
pub fn infer_types(scene: &mut Scene, times: u32) {
    infer_types_prepare(scene);
    infer_types_initial(scene, times);
    scene.retire_released_temp_signatures();
    crate::dfx::statistics::release_free_memory();
    infer_types_middle(scene);
    scene.retire_released_temp_signatures();
    crate::dfx::statistics::release_free_memory();
    infer_types_converge(scene);
    scene.retire_released_temp_signatures();
    crate::dfx::statistics::release_free_memory();
    infer_types_finalize(scene);
}

fn infer_types_prepare(scene: &mut Scene) {
    // One default-class method map per inference. Later static passes reuse it.
    // The scratch slot would clear it on drop, so this map is taken and put back by hand.
    INFER_SCRATCH.with(|slot| slot.borrow_mut().static_combined.clear());
    INFERRED_PARAM_SIGS.with(|set| set.borrow_mut().clear());
    RESOLVED_NEWARRAY_BASES.with(|set| set.borrow_mut().clear());
    // TS expands `export *` lazily while inference resolves imported names (mainline
    // source dumps without inferTypes still carry the temporary `%*n` export entry). Do the
    // expansion at inference time so a build-only scene keeps the temporary `export *` entry
    // while an inferred scene has the expanded exports.
    expand_export_all(scene);
    // Constructor invokes whose class name was only reachable through an expanded
    // `export *` could not be resolved in the build-time post pass; retry after expansion.
    resolve_unclear_constructors(scene);
    // TS's TypeInference.getEnumValueType upgrades every referenced enum member field to
    // EnumValueType. Do it up front so both the field signature and its references agree.
    resolve_enum_member_field_types(scene);
    // Bare enum-member identifiers inside the enum's own initializer (`Read = 1 << 1`,
    // `METHOD_DONE = BUILD_INIT | CLASS_DONE`) are created as Unknown locals at build time;
    // TS resolves the local to the enum member's EnumValueType.
    resolve_enum_member_locals(scene);
}

fn infer_timed(scene: &mut Scene, name: &str, pass: impl FnOnce(&mut Scene)) {
    scene.statistics.start_stage(name);
    pass(scene);
    scene.statistics.end_stage();
}

fn infer_classes(scene: &mut Scene) {
    let class_ids: Vec<i32> = {
        let mut ids = Vec::new();
        for file in scene.project_file_refs() {
            collect_class_ids(file, &scene.registry, &mut ids);
        }
        ids
    };
    let model_started = detail_timer(scene);
    let threads = scene.options.resolved_parse_threads();
    let prepared = if threads <= 1 || class_ids.len() < 2 {
        class_ids.iter().map(|&class_id| prepare_class(scene, class_id)).collect::<Vec<_>>()
    } else {
        let scene: &Scene = scene;
        let chunk_size = class_ids.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let handles: Vec<_> = class_ids
                .chunks(chunk_size)
                .map(|chunk| scope.spawn(move || chunk.iter().map(|&class_id| prepare_class(scene, class_id)).collect::<Vec<_>>()))
                .collect();
            handles.into_iter().flat_map(|handle| handle.join().expect("class prepare worker panicked")).collect()
        })
    };
    if let Some(started) = model_started {
        scene.statistics.count("infer.class_model_ns", started.elapsed().as_nanos() as u64);
    }
    for class in prepared.into_iter().flatten() {
        infer_class(scene, &class.fields, &class.methods);
    }
}

fn infer_types_initial(scene: &mut Scene, times: u32) {
    scene.rebuild_class_name_index();
    scene.rebuild_method_name_index();
    scene.rebuild_type_alias_index();
    scene.rebuild_local_name_index();
    infer_timed(scene, "infer:hydrate", hydrate_invoke_signatures);
    let rounds = times.clamp(1, 5);
    for _ in 0..rounds {
        infer_timed(scene, "infer:round", |scene| {
            infer_timed(scene, "infer:class", infer_classes);
            infer_timed(scene, "infer:new-expr", resolve_new_exprs);
        });
    }
    infer_timed(scene, "infer:new-expr", resolve_new_exprs);
    infer_timed(scene, "infer:class", infer_classes);
}

fn infer_types_middle(scene: &mut Scene) {
    infer_timed(scene, "infer:callback", resolve_callback_parameters);
    infer_timed(scene, "infer:array-callback", resolve_array_callback_parameters);
    infer_timed(scene, "infer:param-sync", sync_parameter_refs);
    infer_timed(scene, "infer:import-instances", resolve_default_import_instances);
    infer_timed(scene, "infer:propagate-locals", propagate_local_types);
    infer_timed(scene, "infer:this-sync", sync_this_locals);
    infer_timed(scene, "infer:super-sync", sync_super_locals);
    infer_timed(scene, "infer:array-refs", resolve_array_refs);
    infer_timed(scene, "infer:function-field-invokes", resolve_function_field_invokes);
    infer_timed(scene, "infer:callback", resolve_callback_parameters);
    infer_timed(scene, "infer:array-callback", resolve_array_callback_parameters);
    infer_timed(scene, "infer:param-sync", sync_parameter_refs);
    infer_timed(scene, "infer:class", infer_classes);
    infer_timed(scene, "infer:cast-expr", resolve_cast_exprs);
    infer_timed(scene, "infer:import-instances", resolve_default_import_instances);
    infer_timed(scene, "infer:propagate", propagate_assigned_types);
    infer_timed(scene, "infer:unclear-locals", resolve_unclear_locals);
    infer_timed(scene, "infer:generic-constraints", resolve_generic_constraints);
    infer_timed(scene, "infer:signature-locals", sync_signature_parameter_locals);
    infer_timed(scene, "infer:namespace-var-accesses", resolve_namespace_var_accesses);
    infer_timed(scene, "infer:field-assignment-types", resolve_field_assignment_types);
    infer_timed(scene, "infer:namespace-import-invokes", resolve_namespace_import_invokes);
    infer_timed(scene, "infer:namespace-class-constructors", resolve_namespace_class_constructors);
    infer_timed(scene, "infer:async-return-promises", infer_async_return_promises);
    infer_timed(scene, "infer:function-reference-locals", resolve_function_reference_locals);
    infer_timed(scene, "infer:bound-function-locals", resolve_bound_function_locals);
    infer_timed(scene, "infer:closure-invoke-args", resolve_closure_invoke_args);
    infer_timed(scene, "infer:closure-field-types", resolve_closure_field_types);
    infer_timed(scene, "infer:instance-invokes", resolve_instance_invokes);
    infer_timed(scene, "infer:instance-field-refs", resolve_instance_field_refs);
    infer_timed(scene, "infer:accessor-refs", resolve_accessor_refs);
    infer_timed(scene, "infer:accessor-assignments", resolve_accessor_assignments);
    infer_timed(scene, "infer:dynamic-import-members", resolve_dynamic_import_members);
    infer_timed(scene, "infer:static-invokes", resolve_static_invokes);
    infer_timed(scene, "infer:cast-expr", resolve_cast_exprs);
    infer_timed(scene, "infer:instance-field-refs", resolve_instance_field_refs);
    infer_timed(scene, "infer:propagate", propagate_assigned_types);
    infer_timed(scene, "infer:instance-field-refs", resolve_instance_field_refs);
    infer_timed(scene, "infer:cast-expr", resolve_cast_exprs);
}

fn infer_types_converge(scene: &mut Scene) {
    let mut converged = inference_fingerprint(scene);
    for _ in 0..3 {
        infer_timed(scene, "infer:converge:source", propagate_assigned_source_types);
        infer_timed(scene, "infer:converge:bound", resolve_bound_function_locals);
        infer_timed(scene, "infer:converge:ptr", resolve_ptr_invokes);
        infer_timed(scene, "infer:converge:closure", resolve_closure_invoke_args);
        infer_timed(scene, "infer:converge:closure-fields", resolve_closure_field_types);
        infer_timed(scene, "infer:converge:captured-fn-calls", resolve_captured_function_pointer_calls);
        infer_timed(scene, "infer:converge:binop-types", resolve_binop_types);
        infer_timed(scene, "infer:converge:invokes", resolve_instance_invokes);
        infer_timed(scene, "infer:converge:invoke-assign-locals", resolve_invoke_assign_locals);
        infer_timed(scene, "infer:converge:arg-types", resolve_invoke_argument_types);
        infer_timed(scene, "infer:converge:fields", resolve_instance_field_refs);
        infer_timed(scene, "infer:converge:field-assignments", resolve_field_assignment_types);
        infer_timed(scene, "infer:converge:static", resolve_static_invokes);
        infer_timed(scene, "infer:converge:propagate", propagate_assigned_types);
        infer_timed(scene, "infer:converge:callback", resolve_callback_parameters);
        infer_timed(scene, "infer:converge:fields-after-callback", resolve_instance_field_refs);
        infer_timed(scene, "infer:converge:for-of-cast", resolve_for_of_cast_types);
        infer_timed(scene, "infer:converge:cast", resolve_cast_exprs);
        infer_timed(scene, "infer:converge:condition", resolve_condition_exprs);
        infer_timed(scene, "infer:converge:unclear", resolve_unclear_locals);
        infer_timed(scene, "infer:converge:fields-after-unclear", resolve_instance_field_refs);
        let next = inference_fingerprint(scene);
        if next == converged {
            break;
        }
        converged = next;
    }
    // The convergence fingerprint does not hash canonical field-signature types, so a
    // function-typed field first resolved inside the last round (`this.superAdd`) would
    // otherwise never reach `resolve_ptr_invokes`.
}

fn infer_types_finalize(scene: &mut Scene) {
    infer_timed(scene, "infer:ptr-invokes", resolve_ptr_invokes);
    infer_timed(scene, "infer:anon-assign-types", propagate_anonymous_assignment_types);
    infer_timed(scene, "infer:signature-locals", sync_signature_parameter_locals);
    infer_timed(scene, "infer:return-types", resolve_return_types_from_locals);
    infer_timed(scene, "infer:unclear-locals", resolve_unclear_locals);
    infer_timed(scene, "infer:generic-named-locals", resolve_class_generic_locals);
    infer_timed(scene, "infer:type-aliases", resolve_type_aliases);
    infer_timed(scene, "infer:alias-type-defines", resolve_alias_type_defines);
    infer_timed(scene, "infer:struct-ctor-params", finalize_struct_constructor_params);
    infer_timed(scene, "infer:void-returns", finalize_void_returns);
    infer_timed(scene, "infer:keyof-param-sync", sync_keyof_parameter_values);
    infer_timed(scene, "infer:unknown-invoke-locals", sync_unknown_invoke_locals);
    infer_timed(scene, "infer:unknown-field-locals", sync_unknown_field_locals);
    infer_timed(scene, "infer:invoke-return-types", resolve_unclear_invoke_return_types);
    infer_timed(scene, "infer:export-infos", resolve_local_export_types);
    infer_timed(scene, "infer:anon-init-this", restore_anonymous_init_this_types);
    infer_timed(scene, "infer:sync-invoke-returns", sync_invoke_signature_returns);
    infer_timed(scene, "infer:hydrate", hydrate_invoke_signatures);
    crate::base::ir::operands::reconcile_operand_positions(&mut scene.ir_arena);
    scene.ir_arena.finalize_operand_positions();
    // The post-build reserve on ir.values is for adds during this function.
    // Nothing in the scene pipeline pushes values after inference returns.
    scene.ir_arena.values.shrink_to_fit();
    let r = &mut scene.registry;
    r.file_sig_canonicalizer.shrink_to_fit();
    r.class_sig_canonicalizer.shrink_to_fit();
    r.namespace_sig_canonicalizer.shrink_to_fit();
    r.field_sig_canonicalizer.shrink_to_fit();
    r.method_sig_canonicalizer.shrink_to_fit();
    r.temp_class_sig_canonicalizer.shrink_to_fit();
    r.temp_field_sig_canonicalizer.shrink_to_fit();
    r.type_canonicalizer.shrink_to_fit();
    crate::base::ir::SharedMethodSignature::clear_interner();
}

fn mix_fingerprint(hash: u64, value: u64) -> u64 {
    hash.wrapping_mul(0x1000_0000_01b3).wrapping_add(value)
}

/// Observable inference state. A converge round that leaves this unchanged cannot
/// feed a later round, so the fixed three-round loop stops.
fn inference_fingerprint(scene: &Scene) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    hash = mix_fingerprint(hash, scene.ir_arena.values.len() as u64);
    let arena = &scene.ir_arena;
    let threads = scene.options.resolved_parse_threads();
    if threads <= 1 || arena.values.len() < 131_072 {
        for value in &arena.values {
            hash = fingerprint_value(hash, value, arena);
        }
    } else {
        const CHUNK: usize = 65_536;
        let chunks: Vec<&[ValueData]> = arena.values.chunks(CHUNK).collect();
        let per_thread = chunks.len().div_ceil(threads);
        let partials: Vec<Vec<u64>> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunks
                .chunks(per_thread)
                .enumerate()
                .map(|(group_index, group)| scope.spawn(move || fingerprint_group(arena, group, group_index)))
                .collect();
            handles.into_iter().map(|handle| handle.join().expect("fingerprint worker panicked")).collect()
        });
        for partial in partials.into_iter().flatten() {
            hash = mix_fingerprint(hash, partial);
        }
    }
    hash = mix_fingerprint(hash, scene.registry.method_sig_canonicalizer.size() as u64);
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(id) else {
            continue;
        };
        hash = mix_fingerprint(hash, u64::from(signature.method_sub_signature.return_type_id));
        for parameter in &signature.method_sub_signature.parameters {
            hash = mix_fingerprint(hash, u64::from(parameter.type_id));
        }
    }
    hash = mix_fingerprint(hash, scene.registry.temp_field_sig_canonicalizer.total_registered() as u64);
    hash = mix_fingerprint(hash, scene.registry.temp_method_sig_canonicalizer.total_registered() as u64);
    hash = mix_fingerprint(hash, scene.registry.type_canonicalizer.size() as u64);
    hash
}

fn fingerprint_group(arena: &crate::base::ir::IrArena, group: &[&[ValueData]], base_index: usize) -> Vec<u64> {
    group
        .iter()
        .enumerate()
        .map(|(offset, chunk)| {
            let mut partial = 0x9e37_79b9_7f4a_7c15u64 ^ (base_index + offset) as u64;
            for value in *chunk {
                partial = fingerprint_value(partial, value, arena);
            }
            partial
        })
        .collect()
}

fn fingerprint_value(hash: u64, value: &ValueData, arena: &crate::base::ir::IrArena) -> u64 {
    match value {
        ValueData::Local(local) => mix_fingerprint(hash, u64::from(local.type_id)),
        ValueData::InstanceFieldRef { field, .. } => {
            let mut hash = mix_fingerprint(hash, field.get_field_sig_id() as u64);
            hash = mix_fingerprint(hash, u64::from(field.temp_sig().map_or(u32::MAX, |id| id.get())));
            hash = mix_fingerprint(hash, u64::from(field.instantiated_type_id.map_or(u32::MAX, |id| id.get())));
            if field.is_dynamic() {
                hash = mix_fingerprint(hash, 1);
            }
            hash
        }
        ValueData::StaticFieldRef { field } => {
            let mut hash = mix_fingerprint(hash, field.get_field_sig_id() as u64);
            hash = mix_fingerprint(hash, u64::from(field.temp_sig().map_or(u32::MAX, |id| id.get())));
            mix_fingerprint(hash, u64::from(field.instantiated_type_id.map_or(u32::MAX, |id| id.get())))
        }
        ValueData::ParameterRef { param_type_id, .. } | ValueData::ThisRef { type_id: param_type_id } | ValueData::CaughtExceptionRef { type_id: param_type_id } => {
            mix_fingerprint(hash, u64::from(*param_type_id))
        }
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => {
            let mut hash = mix_fingerprint(hash, invoke.method_sig_id as u64);
            hash = mix_fingerprint(hash, u64::from(invoke.temp_method_sig_id.unwrap_or(u32::MAX)));
            hash = mix_fingerprint(hash, u64::from(invoke.instantiated_type_id.map_or(u32::MAX, |id| id.get())));
            let args = arena.invoke_args_of(invoke);
            hash = mix_fingerprint(hash, args.len() as u64);
            for arg in args {
                hash = mix_fingerprint(hash, u64::from(arg.get()));
            }
            hash
        }
        ValueData::NewExpr { class_type_id }
        | ValueData::CastExpr { type_id: class_type_id, .. }
        | ValueData::UnopExpr { type_id: class_type_id, .. }
        | ValueData::InstanceOfExpr { check_type_id: class_type_id, .. } => mix_fingerprint(hash, u64::from(*class_type_id)),
        ValueData::NewArrayExpr { base_type_id, size, .. } => mix_fingerprint(mix_fingerprint(hash, u64::from(*base_type_id)), u64::from(size.get())),
        ValueData::NormalBinopExpr { binop } | ValueData::ConditionExpr { binop } => mix_fingerprint(hash, u64::from(binop.type_id)),
        ValueData::ClosureFieldRef { type_id, .. } => mix_fingerprint(hash, u64::from(*type_id)),
        ValueData::ArrayRef { base, index } => mix_fingerprint(mix_fingerprint(hash, u64::from(base.get())), u64::from(index.get())),
        _ => mix_fingerprint(hash, 0),
    }
}

fn timer(scene: &Scene) -> Option<std::time::Instant> {
    scene.statistics.is_enabled().then(std::time::Instant::now)
}

/// Fine-grained counters are opt-in: they run per value/statement and cost ~10% of the whole inference.
fn detail_timer(scene: &Scene) -> Option<std::time::Instant> {
    (scene.statistics.is_enabled() && crate::dfx::statistics::StageStatistics::detailed_timing_enabled()).then(std::time::Instant::now)
}

fn add_invoke_nanos(index: usize, started: Option<std::time::Instant>) {
    if let Some(started) = started {
        let nanos = started.elapsed().as_nanos() as u64;
        INVOKE_NANOS.with(|cells| cells[index].set(cells[index].get() + nanos));
    }
}

fn add_ibranch_nanos(index: usize, started: Option<std::time::Instant>) {
    if let Some(started) = started {
        let nanos = started.elapsed().as_nanos() as u64;
        IBRANCH_NANOS.with(|cells| cells[index].set(cells[index].get() + nanos));
    }
}

fn value_kind_index(value: &ValueData) -> usize {
    match value {
        ValueData::Local(_) => 0,
        ValueData::Constant(_) => 1,
        ValueData::ThisRef { .. } | ValueData::ParameterRef { .. } | ValueData::CaughtExceptionRef { .. } | ValueData::ClosureFieldRef { .. } => 2,
        ValueData::ArrayRef { .. } => 3,
        ValueData::InstanceFieldRef { .. } => 4,
        ValueData::StaticFieldRef { .. } => 5,
        ValueData::GlobalRef { .. } => 6,
        ValueData::InstanceInvokeExpr { .. } => 7,
        ValueData::StaticInvokeExpr { .. } => 8,
        ValueData::PtrInvokeExpr { .. } => 9,
        ValueData::NewExpr { .. } | ValueData::NewArrayExpr { .. } => 10,
        ValueData::ConditionExpr { .. } | ValueData::NormalBinopExpr { .. } => 11,
        ValueData::PhiExpr(_) => 12,
        ValueData::UnopExpr { .. } => 13,
        ValueData::CastExpr { .. } | ValueData::InstanceOfExpr { .. } | ValueData::TypeOfExpr { .. } | ValueData::AwaitExpr { .. } | ValueData::YieldExpr { .. } | ValueData::DeleteExpr { .. } => 14,
    }
}

fn add_nanos(cells: &[std::cell::Cell<u64>], index: usize, started: Option<std::time::Instant>) {
    if let Some(started) = started {
        cells[index].set(cells[index].get() + started.elapsed().as_nanos() as u64);
    }
}
