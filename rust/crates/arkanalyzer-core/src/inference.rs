use std::collections::HashSet;

use crate::base::ir::{FieldRefData, InvokeExprData, StmtKind, ValueData, ValueId};
use crate::base::r#type::TypeData;
use crate::common::registry::Registry;
use crate::common::registry::SdkGlobal;
use crate::common::value_transformer::value_type_id_with_reg;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::MethodSignature;
use crate::scene::Scene;
use crate::utils::type_utils::is_unclear;

pub fn infer_types(scene: &mut Scene, times: u32) {
    fn timed(scene: &mut Scene, name: &str, pass: impl FnOnce(&mut Scene)) {
        scene.statistics.start_stage(name);
        pass(scene);
        scene.statistics.end_stage();
    }

    fn infer_classes(scene: &mut Scene) {
        let files: Vec<ArkFile> = scene.get_files();
        for file in files {
            for class in collect_classes(&file, &scene.registry) {
                infer_class(scene, &class);
            }
        }
    }

    scene.rebuild_class_name_index();
    scene.rebuild_method_name_index();
    scene.rebuild_type_alias_index();
    timed(scene, "infer:hydrate", hydrate_invoke_signatures);
    let rounds = times.clamp(1, 5);
    for _ in 0..rounds {
        timed(scene, "infer:round", |scene| {
            timed(scene, "infer:class", infer_classes);
            timed(scene, "infer:new-expr", resolve_new_exprs);
        });
    }
    timed(scene, "infer:new-expr", resolve_new_exprs);
    timed(scene, "infer:class", infer_classes);
    timed(scene, "infer:callback", resolve_callback_parameters);
    timed(scene, "infer:array-callback", resolve_array_callback_parameters);
    timed(scene, "infer:param-sync", sync_parameter_refs);
    timed(scene, "infer:import-instances", resolve_default_import_instances);
    timed(scene, "infer:propagate-locals", propagate_local_types);
    timed(scene, "infer:this-sync", sync_this_locals);
    timed(scene, "infer:array-refs", resolve_array_refs);
    timed(scene, "infer:function-field-invokes", resolve_function_field_invokes);
    timed(scene, "infer:callback", resolve_callback_parameters);
    timed(scene, "infer:array-callback", resolve_array_callback_parameters);
    timed(scene, "infer:param-sync", sync_parameter_refs);
    timed(scene, "infer:class", infer_classes);
    timed(scene, "infer:cast-expr", resolve_cast_exprs);
    timed(scene, "infer:import-instances", resolve_default_import_instances);
    timed(scene, "infer:propagate", propagate_assigned_types);
    timed(scene, "infer:unclear-locals", resolve_unclear_locals);
    timed(scene, "infer:generic-constraints", resolve_generic_constraints);
    timed(scene, "infer:signature-locals", sync_signature_parameter_locals);
    timed(scene, "infer:namespace-var-accesses", resolve_namespace_var_accesses);
    timed(scene, "infer:field-assignment-types", resolve_field_assignment_types);
    timed(scene, "infer:namespace-import-invokes", resolve_namespace_import_invokes);
    timed(scene, "infer:namespace-class-constructors", resolve_namespace_class_constructors);
    timed(scene, "infer:async-return-promises", infer_async_return_promises);
    timed(scene, "infer:function-reference-locals", resolve_function_reference_locals);
    timed(scene, "infer:instance-invokes", resolve_instance_invokes);
    timed(scene, "infer:instance-field-refs", resolve_instance_field_refs);
    timed(scene, "infer:accessor-refs", resolve_accessor_refs);
    timed(scene, "infer:dynamic-import-members", resolve_dynamic_import_members);
    timed(scene, "infer:static-invokes", resolve_static_invokes);
    timed(scene, "infer:cast-expr", resolve_cast_exprs);
    timed(scene, "infer:instance-field-refs", resolve_instance_field_refs);
    timed(scene, "infer:propagate", propagate_assigned_types);
    timed(scene, "infer:instance-field-refs", resolve_instance_field_refs);
    timed(scene, "infer:cast-expr", resolve_cast_exprs);
    timed(scene, "infer:condition-expr", resolve_condition_exprs);
    for _ in 0..3 {
        timed(scene, "infer:converge:source", propagate_assigned_source_types);
        timed(scene, "infer:converge:invokes", resolve_instance_invokes);
        timed(scene, "infer:converge:fields", resolve_instance_field_refs);
        timed(scene, "infer:converge:static", resolve_static_invokes);
        timed(scene, "infer:converge:callback", resolve_callback_parameters);
        timed(scene, "infer:converge:fields-after-callback", resolve_instance_field_refs);
        timed(scene, "infer:converge:cast", resolve_cast_exprs);
        timed(scene, "infer:converge:condition", resolve_condition_exprs);
        timed(scene, "infer:converge:unclear", resolve_unclear_locals);
        timed(scene, "infer:converge:fields-after-unclear", resolve_instance_field_refs);
    }
    timed(scene, "infer:unclear-locals", resolve_unclear_locals);
    timed(scene, "infer:type-aliases", resolve_type_aliases);
    timed(scene, "infer:alias-type-defines", resolve_alias_type_defines);
    timed(scene, "infer:struct-ctor-params", finalize_struct_constructor_params);
    timed(scene, "infer:void-returns", finalize_void_returns);
    timed(scene, "infer:unknown-invoke-locals", sync_unknown_invoke_locals);
    timed(scene, "infer:unknown-field-locals", sync_unknown_field_locals);
    timed(scene, "infer:hydrate", hydrate_invoke_signatures);
}

pub(crate) fn sync_unknown_field_locals(scene: &mut Scene) {
    let mut candidates = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            if let (ValueData::Local(local), ValueData::InstanceFieldRef { base, field, .. }) = (scene.ir_arena.value(*left), scene.ir_arena.value(*right)) {
                if local.type_id == 0 {
                    continue;
                }
                let base_type = match scene.ir_arena.value(*base) {
                    ValueData::Local(base) => base.type_id,
                    _ => continue,
                };
                candidates.push((*left, base_type, field_name_for_ref(scene, field)));
            }
        }
    }
    let mut updates = Vec::new();
    for (left, base_type, field_name) in candidates {
        let Some((class, _)) = resolve_class(scene, base_type) else {
            continue;
        };
        if class.get_field_with_name(&mut scene.registry, &field_name).is_none() {
            updates.push(left);
        }
    }
    for left in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
            local.type_id = 0;
        }
    }
}
fn sync_unknown_invoke_locals(scene: &mut Scene) {
    let mut updates = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            if let ValueData::Local(local) = scene.ir_arena.value(*left) {
                if local.type_id == 0 {
                    continue;
                }
                let invoke = match scene.ir_arena.value(*right) {
                    ValueData::StaticInvokeExpr { invoke } => Some(invoke),
                    _ => None,
                };
                let Some(invoke) = invoke else {
                    continue;
                };
                let name = invoke.method_name.clone();
                if name.as_deref() == Some("create") {
                    updates.push(*left);
                }
            }
        }
    }
    for left in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
            local.type_id = 0;
        }
    }
}

pub(crate) fn resolve_alias_new_exprs(scene: &mut Scene) {
    let mut aliases: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for file in scene.get_files() {
        for info in file.export_infos.values() {
            if let Some(origin) = info.get_name_before_as() {
                if origin != info.get_export_clause_name() && origin != crate::common::ts_const::DEFAULT {
                    aliases.insert(info.get_export_clause_name().to_string(), origin.to_string());
                }
            }
        }
    }
    if aliases.is_empty() {
        return;
    }
    let mut targets: Vec<(usize, u32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::NewExpr { class_type_id } = value else {
            continue;
        };
        let name = match scene.registry.type_canonicalizer.get(*class_type_id) {
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
                let signature = if class_sig_id > 0 {
                    scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)
                } else {
                    temp_sig_id.and_then(|id| scene.registry.temp_class_sig_canonicalizer.get(id as usize))
                };
                signature.map(|signature| signature.class_name.clone())
            }
            _ => None,
        };
        let Some(name) = name else {
            continue;
        };
        let Some(origin) = aliases.get(&name) else {
            continue;
        };
        let Some(class) = find_class_by_name(scene, origin).or_else(|| find_class_by_name(scene, &name)) else {
            continue;
        };
        let Some(class_sig) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) else {
            continue;
        };
        let type_id = scene.registry.class_type_id(&class_sig, None);
        targets.push((index, type_id));
    }
    for (index, type_id) in targets {
        if let ValueData::NewExpr { class_type_id } = &mut scene.ir_arena.values[index] {
            *class_type_id = type_id;
        }
    }
}

pub(crate) fn resolve_unclear_constructors(scene: &mut Scene) {
    let mut candidates: Vec<(usize, String)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        if let ValueData::InstanceInvokeExpr { invoke, .. } = value {
            let signature = match invoke.signature.clone() {
                Some(signature) => signature,
                None => {
                    let id = invoke.method_sig_id.max(0) as usize;
                    let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
                        continue;
                    };
                    signature
                }
            };
            if signature.method_sub_signature.method_name != "constructor" {
                continue;
            }
            let unclear = match scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id.max(0) as usize) {
                Some(class) => class.declaring_file_sig_id <= 0,
                None => true,
            };
            if !unclear {
                continue;
            }
            let name = signature
                .declaring_class_temp_sig_id
                .and_then(|temp| scene.registry.temp_class_sig_canonicalizer.get(temp as usize))
                .map(|class| class.class_name.clone())
                .or_else(|| {
                    scene
                        .registry
                        .class_sig_canonicalizer
                        .get(signature.declaring_class_sig_id.max(0) as usize)
                        .map(|class| class.class_name.clone())
                })
                .unwrap_or_default();
            if name.is_empty() || name.starts_with(crate::common::consts::ANONYMOUS_CLASS_PREFIX) {
                continue;
            }
            candidates.push((index, name));
        }
    }
    let mut alias_targets: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for file in scene.get_files() {
        for info in file.export_infos.values() {
            if let Some(origin) = info.get_name_before_as() {
                if origin != info.get_export_clause_name() {
                    alias_targets.insert(info.get_export_clause_name().to_string(), origin.to_string());
                }
            }
        }
    }
    for (index, name) in candidates {
        let resolved_name = if find_class_by_name(scene, &name).is_some() {
            name.clone()
        } else {
            alias_targets.get(&name).cloned().unwrap_or(name.clone())
        };
        let Some(class) = find_class_by_name(scene, &resolved_name) else {
            continue;
        };
        let Some(class_sig) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) else {
            continue;
        };
        let Some(method) = class.get_method_with_name(&scene.registry, "constructor") else {
            continue;
        };
        let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
            continue;
        };
        let _ = class_sig;
        signature.declaring_class_sig_id = class.get_class_sig_id();
        signature.declaring_class_temp_sig_id = None;
        let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
            invoke.method_sig_id = sig_id;
            invoke.temp_method_sig_id = temp_id;
            invoke.signature = Some(signature);
        }
    }
}

pub(crate) fn expand_export_all(scene: &mut Scene) {
    let files: Vec<crate::model::ark_file::ArkFile> = scene.get_files();
    for file in files {
        let mut additions: Vec<crate::model::ark_export::ExportInfo> = Vec::new();
        for info in file.export_infos.values() {
            if !info.get_export_clause_name().starts_with(crate::common::ts_const::TEMP_EXPORT_ALL_PREFIX) {
                continue;
            }
            let Some(from) = info.get_from().map(|value| value.to_string()) else {
                continue;
            };
            let Some(target) = crate::model::builder::ark_method_builder::resolve_import_file(&scene.registry, &file, &from) else {
                continue;
            };
            for nested in target.export_infos.values() {
                let name = nested.get_export_clause_name();
                if name == crate::common::ts_const::DEFAULT || name.starts_with(crate::common::ts_const::TEMP_EXPORT_ALL_PREFIX) {
                    continue;
                }
                if nested.get_export_clause_type() != crate::model::ark_export::export_type::CLASS {
                    continue;
                }
                let mut copy = nested.clone();
                copy.base.remove_modifier(crate::model::ark_base_model::modifier_type::EXPORT);
                copy.export_from = None;
                copy.declaring_file_id = file.get_file_sig_id();
                additions.push(copy);
            }
        }
        if additions.is_empty() {
            continue;
        }
        if let Some(mut model) = scene.registry.file_sig_canonicalizer.get_model(file.get_file_sig_id().max(0) as usize).cloned() {
            for addition in additions {
                model.add_export_info(addition);
            }
            scene.registry.register_file(file.get_file_sig_id(), model);
        }
    }
}

pub(crate) fn resolve_export_aliases(scene: &mut Scene) {
    let mut aliases = std::collections::HashMap::new();
    for file in scene.get_files() {
        for info in file.export_infos.values() {
            if let Some(crate::model::ark_export::ExportRef::Class(class_id)) = info.ark_export {
                if info.export_clause_name != info.get_origin_name() {
                    if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_id as usize) {
                        aliases.insert(info.export_clause_name.clone(), signature);
                    } else if let Some(class) = find_class_by_name(scene, &info.get_origin_name()) {
                        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
                            aliases.insert(info.export_clause_name.clone(), signature);
                        }
                    }
                }
            }
        }
    }
    if aliases.is_empty() {
        return;
    }
    for id in 0..scene.registry.temp_class_sig_canonicalizer.len() {
        let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(id) else {
            continue;
        };
        if let Some(target) = aliases.get(&signature.class_name) {
            if let Some(slot) = scene.registry.temp_class_sig_canonicalizer.get_mut(id) {
                *slot = target.clone();
            }
        }
    }
}

pub(crate) fn hydrate_invoke_signatures(scene: &mut Scene) {
    for value in &mut scene.ir_arena.values {
        let invoke = match value {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke,
            _ => continue,
        };
        if invoke.signature.is_some() {
            continue;
        }
        if invoke.method_sig_id >= 0 {
            if let Some(signature) = scene.registry.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
                invoke.signature = Some(signature);
            }
        } else if let Some(temp_id) = invoke.temp_method_sig_id {
            invoke.signature = scene.registry.temp_method_sig_canonicalizer.get(temp_id as usize);
        }
    }
}

fn resolve_array_callback_parameters(scene: &mut Scene) {
    let unknown_type = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, Vec<u32>)> = Vec::new();
    let mut invokes = Vec::new();
    for value in &scene.ir_arena.values {
        if let ValueData::InstanceInvokeExpr { base, invoke } = value {
            invokes.push((*base, invoke.clone()));
        }
    }
    for (base, invoke) in invokes {
        let name = invoke_name(scene, &invoke);
        if !matches!(name.as_str(), "map" | "forEach" | "filter" | "find" | "some" | "every") {
            continue;
        }
        let base_type = match scene.ir_arena.value(base) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        let Some(TypeData::Array { base_type_id, dimension, .. }) = scene.registry.type_canonicalizer.get(base_type) else {
            continue;
        };
        if dimension == 0 {
            continue;
        }
        let Some(arg) = invoke.args.first().copied() else {
            continue;
        };
        let arg_type = crate::common::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
        let Some(callback_id) = function_method_sig_id(scene, arg_type) else {
            continue;
        };
        let number_type_id = scene.registry.number_type_id();
        let element_type = if matches!(scene.registry.type_canonicalizer.get(base_type_id), Some(TypeData::Generic { .. })) {
            0
        } else {
            base_type_id
        };
        updates.push((callback_id as u32, vec![element_type, number_type_id, base_type]));
    }
    for (callback_id, types) in updates {
        let types_for_locals = types.clone();
        if let Some(callback) = scene.registry.method_sig_canonicalizer.get_mut(callback_id as usize) {
            for (index, type_id) in types.into_iter().enumerate() {
                if let Some(parameter) = callback.method_sub_signature.parameters.get_mut(index) {
                    if is_unclear(parameter.type_id) || parameter.type_id == unknown_type {
                        parameter.type_id = type_id;
                    }
                }
            }
        }
        sync_callback_parameter_locals(scene, callback_id as usize, &types_for_locals);
    }
}

fn sync_callback_parameter_locals(scene: &mut Scene, callback_id: usize, types: &[u32]) {
    let Some(method) = scene.registry.method_sig_canonicalizer.get_model(callback_id).cloned() else {
        return;
    };
    let Some(body) = method.get_body() else {
        return;
    };
    let Some(signature) = method.get_signature(&scene.registry) else {
        return;
    };
    let parameter_types: Vec<(String, u32)> = signature
        .method_sub_signature
        .parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| (parameter.name.clone(), types.get(index).copied().unwrap_or(parameter.type_id)))
        .collect();
    let locals = body.get_locals().clone();
    let mut updates = Vec::new();
    for (name, value_id) in locals {
        if let Some((_, type_id)) = parameter_types.iter().find(|(parameter_name, _)| parameter_name == &name) {
            updates.push((value_id, *type_id));
        }
    }
    for (value_id, type_id) in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(value_id) {
            local.type_id = type_id;
        }
    }
}

fn sync_parameter_refs(scene: &mut Scene) {
    let methods: Vec<ArkMethod> = scene
        .get_files()
        .into_iter()
        .flat_map(|file| collect_classes(&file, &scene.registry))
        .flat_map(|class| class.get_methods(&scene.registry, false))
        .collect();
    for method in methods {
        let Some(signature_id) = method.get_method_sig_id() else {
            continue;
        };
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(signature_id as usize) else {
            continue;
        };
        let is_anonymous = method.get_name(&scene.registry).starts_with("%AM");
        let types: Vec<u32> = signature
            .method_sub_signature
            .parameters
            .iter()
            .map(|parameter| {
                if is_anonymous && matches!(scene.registry.type_canonicalizer.get(parameter.type_id), Some(TypeData::Generic { .. })) {
                    0
                } else {
                    parameter.type_id
                }
            })
            .collect();
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let stmt_ids = scene.cfgs[cfg_id as usize].get_stmts();
        let mut value_ids = Vec::new();
        for stmt_id in stmt_ids {
            let stmt = scene.ir_arena.stmt(stmt_id).kind.clone();
            match stmt {
                StmtKind::Assign { left, right } => {
                    value_ids.push(left);
                    value_ids.push(right);
                }
                StmtKind::Invoke { invoke_expr } | StmtKind::If { condition_expr: invoke_expr } | StmtKind::Return { op: invoke_expr } | StmtKind::Throw { op: invoke_expr } => {
                    value_ids.push(invoke_expr)
                }
                _ => {}
            }
        }
        for value_id in value_ids {
            if let ValueData::ParameterRef { index, param_type_id } = &mut scene.ir_arena.values[value_id as usize] {
                if let Some(type_id) = types.get(*index as usize) {
                    *param_type_id = *type_id;
                }
            }
        }
    }
}

fn resolve_callback_parameters(scene: &mut Scene) {
    let mut updates: Vec<(u32, Vec<u32>, Option<Vec<u32>>)> = Vec::new();
    let mut invokes = Vec::new();
    for value in &scene.ir_arena.values {
        match value {
            ValueData::InstanceInvokeExpr { base, invoke } => {
                let base_type_id = crate::common::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, *base);
                let real_generics = match scene.registry.type_canonicalizer.get(base_type_id) {
                    Some(TypeData::Class {
                        real_generic_type_ids: Some(reals), ..
                    }) => Some(reals.clone()),
                    Some(TypeData::Array { base_type_id: element_type_id, .. }) => Some(vec![element_type_id]),
                    _ => None,
                };
                invokes.push((invoke.clone(), real_generics));
            }
            ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invokes.push((invoke.clone(), None)),
            _ => {}
        }
    }
    for (invoke, real_generics) in invokes {
        let signature = if invoke.method_sig_id >= 0 {
            scene.registry.method_sig_canonicalizer.get(invoke.method_sig_id as usize)
        } else {
            invoke.temp_method_sig_id.and_then(|id| scene.registry.temp_method_sig_canonicalizer.get(id as usize))
        };
        let Some(signature) = signature else {
            continue;
        };
        for (index, &arg) in invoke.args.iter().enumerate() {
            let Some(parameter) = signature.method_sub_signature.parameters.get(index) else {
                break;
            };
            let Some(target_id) = function_method_sig_id(scene, parameter.type_id) else {
                continue;
            };
            let arg_type = crate::common::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
            let callback_id = function_method_sig_id(scene, arg_type).or_else(|| value_method_sig_id(scene, arg));
            let Some(callback_id) = callback_id else {
                continue;
            };
            let Some(target) = scene.registry.method_sig_canonicalizer.get(target_id.max(0) as usize) else {
                continue;
            };
            let types: Vec<u32> = target.method_sub_signature.parameters.iter().map(|parameter| parameter.type_id).collect();
            updates.push((callback_id as u32, types, real_generics.clone()));
        }
    }
    for (callback_id, types, real_generics) in updates {
        let resolved: Vec<u32> = types
            .into_iter()
            .map(|type_id| {
                let replaced = match real_generics.as_deref() {
                    Some(reals) => crate::base::r#type::replace_type_with_real(&mut scene.registry, type_id, Some(reals), &mut Vec::new()),
                    None => type_id,
                };
                if is_unclear(replaced) {
                    resolve_unclear_type_at(scene, replaced, 0, None).unwrap_or(replaced)
                } else {
                    replaced
                }
            })
            .collect();
        if let Some(callback) = scene.registry.method_sig_canonicalizer.get_mut(callback_id as usize) {
            let offset = callback.method_sub_signature.parameters.len().saturating_sub(resolved.len());
            for (index, type_id) in resolved.iter().copied().enumerate() {
                if let Some(parameter) = callback.method_sub_signature.parameters.get_mut(index + offset) {
                    if is_unclear(parameter.type_id) {
                        parameter.type_id = type_id;
                    }
                }
            }
        }
        sync_callback_parameter_locals(scene, callback_id as usize, &resolved);
    }
}

fn value_method_sig_id(scene: &Scene, value: ValueId) -> Option<i32> {
    let name = match scene.ir_arena.value(value) {
        ValueData::Local(local) => local.name.clone(),
        ValueData::GlobalRef { name, .. } => name.clone(),
        _ => return None,
    };
    if name.is_empty() {
        return None;
    }
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.method_sub_signature.method_name == name {
            return Some(id as i32);
        }
    }
    None
}

fn function_method_sig_id(scene: &Scene, type_id: u32) -> Option<i32> {
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } if method_sig_id >= 0 => Some(method_sig_id),
        _ => None,
    }
}

fn resolve_function_field_invokes(scene: &mut Scene) {
    let candidates: Vec<(usize, ValueId, String, u32)> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::InstanceInvokeExpr { base, invoke } => {
                let base_type = match scene.ir_arena.value(*base) {
                    ValueData::Local(local) => local.type_id,
                    _ => return None,
                };
                let name = invoke.method_name.clone().or_else(|| {
                    scene
                        .registry
                        .method_sig_canonicalizer
                        .get(invoke.method_sig_id.max(0) as usize)
                        .map(|signature| signature.method_sub_signature.method_name.clone())
                })?;
                if name.is_empty() {
                    return None;
                }
                Some((index, *base, name, base_type))
            }
            _ => None,
        })
        .collect();
    for (index, base, name, base_type) in candidates {
        let Some((class, _)) = resolve_class(scene, base_type) else {
            continue;
        };
        if class.get_method_with_name(&scene.registry, &name).is_some() {
            continue;
        }
        let field = class
            .get_field_with_name(&mut scene.registry, &name)
            .or_else(|| class.get_static_field_with_name(&mut scene.registry, &name));
        let Some(field) = field else {
            continue;
        };
        let field_type = field.get_type_id(&scene.registry);
        let Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) = scene.registry.type_canonicalizer.get(field_type) else {
            continue;
        };
        let field_ref = scene.ir_arena.add_value(ValueData::InstanceFieldRef {
            base,
            field: FieldRefData {
                field_sig_id: field.get_field_sig_id(),
                temp_field_sig_id: None,
                real_generic_type_ids: None,
                instantiated_type_id: Some(field_type),
            },
            dynamic: false,
        });
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
            invoke.method_sig_id = method_sig_id;
            invoke.temp_method_sig_id = temp_sig_id;
            scene.ir_arena.values[index] = ValueData::PtrInvokeExpr {
                ptr: field_ref,
                invoke: invoke.clone(),
            };
        }
    }
}

fn sync_this_locals(scene: &mut Scene) {
    let mut updates = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            if let (ValueData::Local(local), ValueData::ThisRef { type_id }) = (scene.ir_arena.value(*left), scene.ir_arena.value(*right)) {
                if local.name == "this" {
                    updates.push((*left, *type_id));
                }
            }
        }
    }
    for (left, type_id) in updates {
        if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
            local.type_id = type_id;
        }
    }
}

fn resolve_array_refs(scene: &mut Scene) {
    let local_by_name: std::collections::HashMap<String, ValueId> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::Local(local) => Some((local.name.clone(), index as ValueId)),
            _ => None,
        })
        .collect();
    let candidates: Vec<(usize, ValueId, u32, String)> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::InstanceFieldRef { base, field, dynamic: true } => {
                let base_type = match scene.ir_arena.value(*base) {
                    ValueData::Local(local) => local.type_id,
                    _ => return None,
                };
                if !matches!(scene.registry.type_canonicalizer.get(base_type), Some(TypeData::Array { .. })) {
                    return None;
                }
                Some((index, *base, base_type, field_name_for_ref(scene, field)))
            }
            _ => None,
        })
        .collect();
    for (index, base, _base_type, name) in candidates {
        let index_value = if let Some(value) = local_by_name.get(&name).copied() {
            value
        } else if name.parse::<f64>().is_ok() {
            let type_id = scene.registry.number_type_id();
            scene.ir_arena.add_value(ValueData::Constant(crate::base::constant::Constant::number(&name, type_id)))
        } else {
            continue;
        };
        scene.ir_arena.values[index] = ValueData::ArrayRef { base, index: index_value };
    }
}

fn propagate_local_types(scene: &mut Scene) {
    for _ in 0..3 {
        let mut changed = false;
        let mut updates = Vec::new();
        for stmt in &scene.ir_arena.stmts {
            if let StmtKind::Assign { left, right } = &stmt.kind {
                let right_type = match scene.ir_arena.value(*right) {
                    ValueData::Local(local) => local.type_id,
                    _ => continue,
                };
                if is_unclear(right_type) {
                    continue;
                }
                if let ValueData::Local(local) = scene.ir_arena.value(*left) {
                    if is_unclear(local.type_id) {
                        updates.push((*left, right_type));
                    }
                }
            }
        }
        for (left, type_id) in updates {
            if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
                local.type_id = type_id;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let known: std::collections::HashMap<String, u32> = scene
        .ir_arena
        .values
        .iter()
        .filter_map(|value| match value {
            ValueData::Local(local) if !is_unclear(local.type_id) && !local.name.starts_with(crate::common::consts::TEMP_LOCAL_PREFIX) => Some((local.name.clone(), local.type_id)),
            _ => None,
        })
        .collect();
    for value in &mut scene.ir_arena.values {
        if let ValueData::Local(local) = value {
            if is_unclear(local.type_id) && !local.name.starts_with(crate::common::consts::TEMP_LOCAL_PREFIX) {
                if let Some(type_id) = known.get(&local.name) {
                    local.type_id = *type_id;
                }
            }
        }
    }
}

fn sdk_global_function(scene: &Scene, name: &str) -> Option<(i32, u32)> {
    let ids = scene.method_ids_by_name(name)?;
    for id in ids {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(id.get() as usize) else {
            continue;
        };
        let class_sig_id = signature.declaring_class_sig_id;
        if class_sig_id < 0 {
            continue;
        }
        let Some(class) = scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize) else {
            continue;
        };
        if class.class_name != crate::common::consts::DEFAULT_ARK_CLASS_NAME {
            continue;
        }
        let Some(file) = scene.registry.file_sig_canonicalizer.get_model(class.declaring_file_sig_id.max(0) as usize) else {
            continue;
        };
        if file.project_file || file.get_project_name(&scene.registry) != crate::sdk::BUILT_IN_NAME {
            continue;
        }
        return Some((class_sig_id, id.get()));
    }
    None
}

fn resolve_static_invokes(scene: &mut Scene) {
    let mut candidates: Vec<(usize, String)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::StaticInvokeExpr { invoke } = value else {
            continue;
        };
        let name = invoke
            .method_name
            .clone()
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()))
            .or_else(|| {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get_ref(invoke.method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.method_name.clone())
            });
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            candidates.push((index, name));
        }
    }
    if candidates.is_empty() {
        return;
    }

    let mut combined: std::collections::HashMap<String, (i32, u32)> = std::collections::HashMap::new();
    let default_classes: Vec<ArkClass> = scene.get_classes().into_iter().filter(|class| class.is_default_ark_class(&scene.registry)).collect();
    for class in default_classes {
        let class_id = class.get_class_sig_id();
        let mut direct: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        let mut nested: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        for (name, ids) in class.method_name_index.iter().chain(class.static_method_name_index.iter()) {
            let Some(&first) = ids.first() else {
                continue;
            };
            direct.entry(name.clone()).or_insert(first.get());
            if let Some(rest) = name.strip_prefix('%').and_then(|value| value.split_once('$')).map(|(_, rest)| rest) {
                if rest.is_empty() {
                    continue;
                }
                let target_name = &name[1..name.len() - rest.len() - 1];
                let target_exists = class.method_name_index.contains_key(rest) || class.static_method_name_index.contains_key(rest);
                if target_exists {
                    nested.entry(target_name.to_string()).or_insert(first.get());
                }
            }
        }
        let mut class_map: std::collections::HashMap<String, u32> = nested;
        for (name, method_id) in direct {
            class_map.insert(name, method_id);
        }
        for (name, method_id) in class_map {
            combined.entry(name).or_insert((class_id, method_id));
        }
    }

    for (index, name) in candidates {
        let resolved = match combined.get(&name).copied() {
            Some(found) => Some(found),
            None => sdk_global_function(scene, &name),
        };
        let Some((class_id, method_id)) = resolved else {
            continue;
        };
        let direct_signature = scene
            .registry
            .method_sig_canonicalizer
            .get(method_id as usize)
            .filter(|signature| signature.declaring_class_sig_id == class_id && signature.declaring_class_temp_sig_id.is_none());
        let (sig_id, temp_id, signature) = match direct_signature {
            Some(signature) => (method_id as i32, None, signature),
            None => {
                let Some(method) = scene.registry.method_sig_canonicalizer.get_model(method_id as usize) else {
                    continue;
                };
                let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
                    continue;
                };
                signature.declaring_class_sig_id = class_id;
                signature.declaring_class_temp_sig_id = None;
                let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
                (sig_id, temp_id, signature)
            }
        };
        if let ValueData::StaticInvokeExpr { invoke } = &mut scene.ir_arena.values[index] {
            let keep_existing = invoke
                .signature
                .as_ref()
                .map(|existing| {
                    existing.method_sub_signature.method_name.contains('$')
                        && scene
                            .registry
                            .class_sig_canonicalizer
                            .get(existing.declaring_class_sig_id.max(0) as usize)
                            .map(|class| class.class_name != crate::common::consts::DEFAULT_ARK_CLASS_NAME)
                            .unwrap_or(false)
                })
                .unwrap_or(false)
                && scene
                    .registry
                    .class_sig_canonicalizer
                    .get(class_id.max(0) as usize)
                    .map(|class| class.class_name == crate::common::consts::DEFAULT_ARK_CLASS_NAME)
                    .unwrap_or(false);
            if keep_existing {
                continue;
            }
            invoke.method_sig_id = sig_id;
            invoke.temp_method_sig_id = temp_id;
            invoke.signature = Some(signature);
        }
    }
}

fn resolve_instance_field_refs(scene: &mut Scene) {
    let mut candidates: Vec<(usize, u32, FieldRefData, bool)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, field, dynamic } = value else {
            continue;
        };
        let base_type = match scene.ir_arena.value(*base) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if is_unclear(base_type) {
            continue;
        }
        candidates.push((index, base_type, field.clone(), *dynamic));
    }
    for (index, base_type, field, dynamic) in candidates {
        let mut resolved: Option<(i32, u32, Option<u32>)> = resolve_instance_field(scene, base_type, &field, dynamic).map(|(field_sig_id, type_id)| (field_sig_id, type_id, None));
        if resolved.is_none() {
            let field_name = field_name_for_ref(scene, &field);
            if !field_name.is_empty() {
                if let Some((class, _)) = resolve_class(scene, base_type) {
                    let is_library = scene
                        .registry
                        .file_sig_canonicalizer
                        .get_model(class.get_declaring_file_id().max(0) as usize)
                        .map(|file| !file.is_project_file())
                        .unwrap_or(false);
                    let is_enum = class.get_category() == crate::model::ark_class::class_category::ENUM;
                    let capitalized = {
                        let mut chars = field_name.chars();
                        match chars.next() {
                            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                            None => String::new(),
                        }
                    };
                    let has_member = is_enum && !is_library && class.get_static_field_with_name(&mut scene.registry, &capitalized).is_some();
                    if (is_library && class.get_name(&scene.registry).contains("Array")) || has_member {
                        let unknown = scene.registry.unknown_type_id();
                        let signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, class.get_class_sig_id(), unknown, false, None);
                        let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
                        resolved = Some((field_sig_id, unknown, temp_field_sig_id));
                    }
                }
            }
        }
        let Some((field_sig_id, type_id, temp_field_sig_id)) = resolved else {
            continue;
        };
        if let ValueData::InstanceFieldRef { field: value_field, .. } = &mut scene.ir_arena.values[index] {
            if value_field.field_sig_id == field_sig_id && value_field.temp_field_sig_id.is_none() {
                continue;
            }
            value_field.field_sig_id = field_sig_id;
            value_field.temp_field_sig_id = temp_field_sig_id;
            value_field.instantiated_type_id = Some(type_id);
        }
    }
}

fn resolve_accessor_refs(scene: &mut Scene) {
    let mut candidates: Vec<(usize, u32, String)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, field, .. } = value else {
            continue;
        };
        let base_type = match scene.ir_arena.value(*base) {
            ValueData::Local(local) => local.type_id,
            _ => continue,
        };
        if is_unclear(base_type) {
            continue;
        }
        let name = field_name_for_ref(scene, field);
        candidates.push((index, base_type, name));
    }
    for (index, base_type, name) in candidates {
        let Some((class, _)) = resolve_class(scene, base_type) else {
            continue;
        };
        if class.get_field_with_name(&mut scene.registry, &name).is_some() {
            continue;
        }
        let accessor_name = format!("{}{}", crate::common::consts::GETTER_PREFIX, name);
        let Some(method) = class.get_method_with_name(&scene.registry, &accessor_name) else {
            continue;
        };
        let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
            continue;
        };
        let return_type = signature.method_sub_signature.return_type_id;
        signature.declaring_class_sig_id = class.get_class_sig_id();
        signature.declaring_class_temp_sig_id = None;
        let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
        let base = match scene.ir_arena.value(index as u32) {
            ValueData::InstanceFieldRef { base, .. } => *base,
            _ => continue,
        };
        let invoke = InvokeExprData {
            signature: Some(signature),
            method_name: Some(accessor_name),
            method_sig_id,
            temp_method_sig_id,
            args: Vec::new(),
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        *scene.ir_arena.value_mut(index as u32) = ValueData::InstanceInvokeExpr { base, invoke };
        let _ = return_type;
    }
}

fn union_is_class_null_undefined(reg: &Registry, type_id: u32) -> bool {
    let Some(TypeData::Union { type_ids, .. }) = reg.type_canonicalizer.get(type_id) else {
        return false;
    };
    let mut classes = 0;
    for member in type_ids {
        match reg.type_canonicalizer.get(member) {
            Some(TypeData::Null) | Some(TypeData::Undefined) => continue,
            Some(TypeData::Class { .. }) => {
                classes += 1;
                if classes > 1 {
                    return false;
                }
            }
            _ => return false,
        }
    }
    classes == 1
}

fn propagate_assigned_types(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(left) else {
            continue;
        };
        if !is_unclear(local.type_id) && local.type_id != unknown {
            continue;
        }
        let source_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
        if !is_unclear(source_type) && source_type != 0 && source_type != unknown {
            updates.push((left, source_type));
        }
    }
    for (left, source_type) in updates {
        if let ValueData::Local(local) = &mut scene.ir_arena.values[left as usize] {
            if is_unclear(local.type_id) || local.type_id == unknown {
                local.type_id = source_type;
            }
        }
    }
}

fn resolve_cast_exprs(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::CastExpr { op, type_id } = value else {
            continue;
        };
        if !is_unclear(*type_id) && *type_id != unknown {
            continue;
        }
        let op_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, *op);
        if is_unclear(op_type) || op_type == unknown {
            continue;
        }
        updates.push((index, op_type));
    }
    if updates.is_empty() {
        return;
    }
    let mut receivers: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        if let ValueData::Local(local) = scene.ir_arena.value(left) {
            if is_unclear(local.type_id) {
                receivers.entry(right as usize).or_default().push(left as usize);
            }
        }
    }
    for (index, type_id) in updates {
        if let ValueData::CastExpr { type_id: slot, .. } = &mut scene.ir_arena.values[index] {
            *slot = type_id;
        }
        if let Some(locals) = receivers.get(&index) {
            for &local_index in locals {
                if let ValueData::Local(local) = &mut scene.ir_arena.values[local_index] {
                    if is_unclear(local.type_id) {
                        local.type_id = type_id;
                    }
                }
            }
        }
    }
}

fn resolve_condition_exprs(scene: &mut Scene) {
    let mut updates: Vec<(usize, crate::base::constant::Constant, Option<u32>, String)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        let ValueData::ConditionExpr { binop } = &scene.ir_arena.values[index] else {
            continue;
        };
        if binop.operator != crate::base::operators::relational_binary_operator::INEQUALITY {
            continue;
        }
        let is_zero = matches!(
            scene.ir_arena.value(binop.op2),
            ValueData::Constant(constant) if constant.get_value() == "0" && constant.get_type_id() == scene.registry.number_type_id()
        );
        if !is_zero {
            continue;
        }
        let op1 = binop.op1;
        let op1_type = value_type_id_with_reg(&scene.ir_arena, &scene.registry, op1);
        let replacement = match scene.registry.type_canonicalizer.get(op1_type) {
            Some(TypeData::String) => Some(crate::base::constant::Constant::string("", scene.registry.string_type_id())),
            Some(TypeData::Boolean) => Some(crate::base::constant::Constant::boolean(false, scene.registry.boolean_type_id())),
            Some(TypeData::Class { .. }) | Some(TypeData::Unknown) | Some(TypeData::UnclearReference { .. }) => Some(crate::base::constant::Constant::new(
                "undefined",
                scene.registry.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false),
            )),
            Some(TypeData::Union { .. }) if union_is_class_null_undefined(&scene.registry, op1_type) => Some(crate::base::constant::Constant::new(
                "undefined",
                scene.registry.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false),
            )),
            _ => None,
        };
        let Some(replacement) = replacement else {
            continue;
        };
        let mut new_op1 = None;
        let mut operator = crate::base::operators::relational_binary_operator::INEQUALITY.to_string();
        if let ValueData::Local(local) = scene.ir_arena.value(op1) {
            if let Some(stmt_id) = local.declaring_stmt {
                if let StmtKind::Assign { left, right } = scene.ir_arena.stmt(stmt_id).kind.clone() {
                    if left == op1 {
                        if let ValueData::UnopExpr { op, operator: unop, .. } = scene.ir_arena.value(right) {
                            if unop == crate::base::operators::unary_operator::LOGICAL_NOT {
                                new_op1 = Some(*op);
                                operator = crate::base::operators::relational_binary_operator::EQUALITY.to_string();
                            }
                        }
                    }
                }
            }
        }
        updates.push((index, replacement, new_op1, operator));
    }
    for (index, constant, new_op1, operator) in updates {
        let op2 = scene.ir_arena.add_value(ValueData::Constant(constant));
        if let ValueData::ConditionExpr { binop } = &mut scene.ir_arena.values[index] {
            binop.op2 = op2;
            if let Some(op1) = new_op1 {
                binop.op1 = op1;
            }
            binop.operator = operator;
        }
    }
}

fn propagate_assigned_source_types(scene: &mut Scene) {
    let unknown = scene.registry.unknown_type_id();
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(left) else {
            continue;
        };
        if !is_unclear(local.type_id) && local.type_id != unknown {
            continue;
        }
        let source_type = crate::common::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, right);
        if source_type == 0 || source_type == unknown {
            continue;
        }
        if matches!(scene.registry.type_canonicalizer.get(source_type), Some(TypeData::Unknown) | None) {
            continue;
        }
        updates.push((left, source_type));
    }
    for (left, source_type) in updates {
        if let ValueData::Local(local) = &mut scene.ir_arena.values[left as usize] {
            if is_unclear(local.type_id) || local.type_id == unknown {
                local.type_id = source_type;
            }
        }
    }
}

fn resolve_default_import_instances(scene: &mut Scene) {
    use crate::base::r#type::TypeData;
    use crate::model::ark_export::ExportRef;
    let files: Vec<crate::model::ark_file::ArkFile> = scene.get_files();
    let mut assigned: Vec<(u32, u32)> = Vec::new();
    for file in &files {
        for info in file.get_import_infos() {
            if !info.is_default() {
                continue;
            }
            let Some(from) = info.get_from() else {
                continue;
            };
            let Some(target) = crate::model::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from) else {
                continue;
            };
            let Some(export) = target.get_export_infos().into_iter().find(|export| export.is_default()) else {
                continue;
            };
            let Some(ExportRef::Local(local_name)) = export.ark_export else {
                continue;
            };
            let class_type_id = scene.ir_arena.values.iter().find_map(|value| {
                let crate::base::ir::ValueData::Local(local) = value else {
                    return None;
                };
                if local.name != local_name {
                    return None;
                }
                match scene.registry.type_canonicalizer.get(local.type_id) {
                    Some(TypeData::Class { .. }) => Some(local.type_id),
                    _ => None,
                }
            });
            let Some(class_type_id) = class_type_id else {
                continue;
            };
            let clause = info.get_import_clause_name().to_string();
            for (index, value) in scene.ir_arena.values.iter().enumerate() {
                let crate::base::ir::ValueData::Local(local) = value else {
                    continue;
                };
                if local.name == clause && local.type_id != class_type_id {
                    assigned.push((index as u32, class_type_id));
                }
            }
        }
    }
    for (value_id, type_id) in assigned {
        if let crate::base::ir::ValueData::Local(local) = scene.ir_arena.value_mut(value_id) {
            local.type_id = type_id;
        }
    }
}

fn infer_async_return_promises(scene: &mut Scene) {
    let Some(SdkGlobal::Class(promise_class_id)) = crate::sdk::get_sdk_global(&scene.registry, crate::common::ts_const::PROMISE) else {
        return;
    };
    let Some(promise_signature) = scene.registry.class_sig_canonicalizer.get(promise_class_id as usize) else {
        return;
    };
    let void_type_id = scene.registry.type_canonicalizer.get_or_create_id(&crate::base::r#type::TypeData::Void, false);
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(model) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if model.get_modifiers() & crate::model::ark_base_model::modifier_type::ASYNC == 0 || model.get_asterisk_token() {
            continue;
        }
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let return_type_id = signature.method_sub_signature.return_type_id;
        let needs_promise = match scene.registry.type_canonicalizer.get(return_type_id) {
            Some(TypeData::Unknown) | None => true,
            Some(TypeData::Class {
                class_sig_id,
                real_generic_type_ids: None,
                ..
            }) => scene
                .registry
                .class_sig_canonicalizer
                .get(class_sig_id.max(0) as usize)
                .map(|signature| signature.class_name == crate::common::ts_const::PROMISE)
                .unwrap_or(false),
            _ => false,
        };
        if needs_promise {
            let returned = model.get_body().and_then(|body| {
                body.get_cfg().and_then(|cfg_id| scene.cfgs.get(cfg_id as usize)).and_then(|cfg| {
                    cfg.get_stmts().into_iter().find_map(|stmt_id| match &scene.ir_arena.stmt(stmt_id).kind {
                        crate::base::ir::StmtKind::Return { op } if *op != 0 => {
                            let type_id = crate::common::value_transformer::value_type_id(&scene.ir_arena, *op);
                            (!is_unknown_type(scene, type_id)).then_some(type_id)
                        }
                        _ => None,
                    })
                })
            });
            let inner = returned.unwrap_or(void_type_id);
            updates.push((id, scene.registry.class_type_id(&promise_signature, Some(vec![inner]))));
        }
    }
    for (id, type_id) in updates {
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) {
            signature.method_sub_signature.return_type_id = type_id;
        }
    }
}

type GenericMethodUpdate = (usize, Vec<(usize, u32)>, Option<u32>);

fn resolve_namespace_import_invokes(scene: &mut Scene) {
    let namespace_names: std::collections::HashSet<String> = (0..scene.registry.namespace_sig_canonicalizer.size())
        .filter_map(|id| scene.registry.namespace_sig_canonicalizer.get_model(id))
        .map(|namespace| namespace.get_name(&scene.registry))
        .collect();
    if namespace_names.is_empty() {
        return;
    }
    let mut imported: std::collections::HashSet<String> = std::collections::HashSet::new();
    for file in scene.get_files() {
        for info in file.get_import_infos() {
            let origin = info.get_origin_name();
            if namespace_names.contains(&origin) {
                imported.insert(info.get_import_clause_name().to_string());
            }
        }
    }
    if imported.is_empty() {
        return;
    }
    let mut updates: Vec<(u32, crate::base::ir::InvokeExprData)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceInvokeExpr { base, invoke } = value else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*base) else {
            continue;
        };
        if !imported.contains(&local.name) {
            continue;
        }
        if !matches!(
            scene.registry.type_canonicalizer.get(local.type_id),
            Some(TypeData::UnclearReference { .. }) | Some(TypeData::Unknown) | None
        ) {
            continue;
        }
        let name = invoke
            .method_name
            .clone()
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let mut default_class = None;
        for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
            let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
                continue;
            };
            if namespace.get_name(&scene.registry) != local.name {
                continue;
            }
            default_class = namespace.get_default_class(&scene.registry);
            break;
        }
        let Some(default_class) = default_class else {
            continue;
        };
        let Some(method) = default_class
            .get_static_method_with_name(&scene.registry, &name)
            .or_else(|| default_class.get_method_with_name(&scene.registry, &name))
        else {
            continue;
        };
        let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
            continue;
        };
        signature.declaring_class_sig_id = default_class.get_class_sig_id();
        signature.declaring_class_temp_sig_id = None;
        let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
        let mut invoke_expr = invoke.clone();
        invoke_expr.signature = Some(signature);
        invoke_expr.method_sig_id = method_sig_id;
        invoke_expr.temp_method_sig_id = temp_method_sig_id;
        updates.push((index as u32, invoke_expr));
    }
    for (index, invoke_expr) in updates {
        *scene.ir_arena.value_mut(index) = ValueData::StaticInvokeExpr { invoke: invoke_expr };
    }
}

fn resolve_field_assignment_types(scene: &mut Scene) {
    let mut assign_right: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            assign_right.entry(*left).or_insert(*right);
        }
    }
    let resolve_chain = |_scene: &Scene, mut value: u32| -> u32 {
        for _ in 0..4 {
            let Some(&next) = assign_right.get(&value) else {
                break;
            };
            if next == value {
                break;
            }
            value = next;
        }
        value
    };
    let mut inferred: std::collections::HashMap<(i32, String), u32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let field = match scene.ir_arena.value(*left) {
            ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => Some(field.clone()),
            _ => None,
        };
        let Some(field) = field else {
            continue;
        };
        let signature = if field.field_sig_id >= 0 {
            scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize)
        } else {
            field.temp_field_sig_id.and_then(|id| scene.registry.temp_field_sig_canonicalizer.get(id as usize))
        };
        let Some(signature) = signature else {
            continue;
        };
        let Some(class_id) = signature.declaring_class_sig_id else {
            continue;
        };
        let source = resolve_chain(scene, *right);
        let type_id = crate::common::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, source);
        if is_unknown_type(scene, type_id) || is_unclear(type_id) {
            continue;
        }
        inferred.entry((class_id, signature.field_name.clone())).or_insert(type_id);
    }
    if inferred.is_empty() {
        return;
    }
    let mut updates: Vec<(i32, u32)> = Vec::new();
    for id in 0..scene.registry.field_sig_canonicalizer.size() {
        let Some(field) = scene.registry.field_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let type_id = field.get_type_id(&scene.registry);
        if !is_unknown_type(scene, type_id) {
            continue;
        }
        let Some(class_id) = field.get_signature(&scene.registry).declaring_class_sig_id else {
            continue;
        };
        if let Some(&new_type) = inferred.get(&(class_id, field.get_name(&scene.registry))) {
            updates.push((id as i32, new_type));
        }
    }
    for (field_sig_id, type_id) in updates {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
            signature.type_id = type_id;
        }
    }
}

fn namespace_parents(scene: &Scene) -> std::collections::HashMap<i32, i32> {
    let mut parents = std::collections::HashMap::new();
    let mut stack: Vec<crate::model::ark_namespace::ArkNamespace> = Vec::new();
    for file in scene.get_files() {
        for namespace in file.get_namespaces(&scene.registry) {
            stack.push(namespace);
        }
    }
    while let Some(namespace) = stack.pop() {
        for child in namespace.get_namespaces(&scene.registry) {
            parents.insert(child.namespace_sig_id, namespace.namespace_sig_id);
            stack.push(child);
        }
    }
    parents
}

fn namespace_path_with(scene: &Scene, parents: &std::collections::HashMap<i32, i32>, namespace_id: i32) -> String {
    let mut segments = Vec::new();
    let mut current = Some(namespace_id);
    while let Some(id) = current.filter(|id| *id > 0) {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id as usize) else {
            break;
        };
        segments.push(namespace.get_name(&scene.registry));
        current = parents.get(&id).copied();
    }
    segments.reverse();
    segments.join(".")
}

fn namespace_default_class(scene: &Scene, namespace_id: i32) -> Option<i32> {
    for id in 0..scene.registry.class_sig_canonicalizer.size() {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if class.get_declaring_namespace_sig_id() == Some(namespace_id) && class.is_default_ark_class(&scene.registry) {
            return Some(id as i32);
        }
    }
    None
}

fn namespace_path_of(scene: &Scene, parents: &std::collections::HashMap<i32, i32>, namespace_id: i32) -> String {
    namespace_path_with(scene, parents, namespace_id)
}

fn field_ref_path(
    scene: &Scene,
    parents: &std::collections::HashMap<i32, i32>,
    defines: &std::collections::HashMap<u32, u32>,
    by_name: &std::collections::HashMap<String, u32>,
    value_id: u32,
    depth: u32,
) -> Option<String> {
    if depth > 6 {
        return None;
    }
    match scene.ir_arena.value(value_id) {
        ValueData::Local(local) => {
            let defined = defines.get(&value_id).copied().or_else(|| by_name.get(&local.name).copied());
            if let Some(source) = defined.filter(|source| *source != value_id) {
                if let Some(path) = field_ref_path(scene, parents, defines, by_name, source, depth + 1) {
                    return Some(path);
                }
            }
            Some(local.name.clone())
        }
        ValueData::InstanceFieldRef { base, field, .. } => {
            let base_path = field_ref_path(scene, parents, defines, by_name, *base, depth + 1)?;
            Some(format!("{base_path}.{}", field_name_for_ref(scene, field)))
        }
        ValueData::StaticFieldRef { field } => {
            if field.field_sig_id < 0 {
                return None;
            }
            let signature = scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize)?;
            let class_id = signature.declaring_class_sig_id?;
            for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
                let namespace = scene.registry.namespace_sig_canonicalizer.get_model(id)?;
                if namespace_default_class(scene, namespace.namespace_sig_id) == Some(class_id) {
                    return Some(namespace_path_with(scene, parents, namespace.namespace_sig_id));
                }
            }
            None
        }
        _ => None,
    }
}

fn resolve_namespace_class_constructors(scene: &mut Scene) {
    let files = scene.get_files();
    let mut namespace_imports: Vec<(usize, String, String)> = Vec::new();
    for (file_index, file) in files.iter().enumerate() {
        for info in file.import_infos.values() {
            if info.get_import_type_tag() != crate::model::ark_import::import_type::NAMESPACE_IMPORT {
                continue;
            }
            let Some(from) = info.get_from() else {
                continue;
            };
            namespace_imports.push((file_index, info.get_import_clause_name().to_string(), from.to_string()));
        }
    }
    let mut updates: Vec<(u32, crate::base::ir::InvokeExprData)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceInvokeExpr { base, invoke } = value else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*base) else {
            continue;
        };
        let name = invoke
            .method_name
            .clone()
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        for (file_index, clause, from) in &namespace_imports {
            if clause != &local.name {
                continue;
            }
            let file = &files[*file_index];
            let Some(target) = crate::model::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from) else {
                continue;
            };
            let Some(class) = target.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name) else {
                continue;
            };
            let Some(mut signature) = class
                .get_method_with_name(&scene.registry, "constructor")
                .and_then(|method| method.get_signature(&scene.registry).cloned())
            else {
                continue;
            };
            signature.declaring_class_sig_id = class.get_class_sig_id();
            signature.declaring_class_temp_sig_id = None;
            let (method_sig_id, temp_method_sig_id) = scene.registry.route_method_signature(&signature);
            let mut invoke_expr = invoke.clone();
            invoke_expr.signature = Some(signature);
            invoke_expr.method_name = Some("constructor".to_string());
            invoke_expr.method_sig_id = method_sig_id;
            invoke_expr.temp_method_sig_id = temp_method_sig_id;
            updates.push((index as u32, invoke_expr));
        }
    }
    for (index, invoke_expr) in updates {
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index as usize] {
            *invoke = invoke_expr;
        }
    }
}

fn resolve_namespace_var_accesses(scene: &mut Scene) {
    if scene.registry.namespace_var_types.is_empty() {
        return;
    }
    let table: Vec<((String, String), u32)> = scene.registry.namespace_var_types.iter().map(|(key, value)| (key.clone(), *value)).collect();
    let parents = namespace_parents(scene);
    let mut defines: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut defines_by_name: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            defines.entry(*left).or_insert(*right);
            if let ValueData::Local(local) = scene.ir_arena.value(*left) {
                defines_by_name.entry(local.name.clone()).or_insert(*right);
            }
        }
    }
    let namespace_classes: Vec<(String, i32)> = (0..scene.registry.namespace_sig_canonicalizer.size())
        .filter_map(|id| scene.registry.namespace_sig_canonicalizer.get_model(id))
        .filter_map(|namespace| {
            let class_id = namespace_default_class(scene, namespace.namespace_sig_id)?;
            Some((namespace_path_of(scene, &parents, namespace.namespace_sig_id), class_id))
        })
        .collect();
    let mut updates: Vec<(u32, i32, Option<u32>, u32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, field, .. } = value else {
            continue;
        };
        let Some(base_path) = field_ref_path(scene, &parents, &defines, &defines_by_name, *base, 0) else {
            continue;
        };
        let field_name = field_name_for_ref(scene, field);
        let full_path = format!("{base_path}.{field_name}");
        let table_hit = table.iter().find(|((namespace, name), _)| {
            let key = format!("{namespace}.{name}");
            full_path == key || full_path.ends_with(&format!(".{key}"))
        });
        let Some(((namespace_name, _), type_id)) = table_hit else {
            if let Some((_, class_id)) = namespace_classes.iter().find(|(path, _)| path == &full_path) {
                let parent_path = &full_path[..full_path.rfind('.').unwrap_or(0)];
                if let Some((parent_name, _)) = namespace_classes.iter().find(|(path, _)| path == parent_path) {
                    let Some(parent_class) = namespace_classes.iter().find(|(path, _)| path == parent_name).map(|(_, id)| *id) else {
                        continue;
                    };
                    let unknown = scene.registry.unknown_type_id();
                    let signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, parent_class, unknown, true, None);
                    let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
                    updates.push((index as u32, field_sig_id, temp_field_sig_id, unknown));
                    let _ = class_id;
                }
            }
            continue;
        };
        let Some((_, class_id)) = namespace_classes.iter().find(|(path, _)| path == namespace_name || path.ends_with(&format!(".{namespace_name}"))) else {
            continue;
        };
        let signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, *class_id, *type_id, true, None);
        let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&signature);
        updates.push((index as u32, field_sig_id, temp_field_sig_id, *type_id));
    }
    for (index, field_sig_id, temp_field_sig_id, type_id) in updates {
        *scene.ir_arena.value_mut(index) = ValueData::StaticFieldRef {
            field: crate::base::ir::FieldRefData {
                field_sig_id,
                temp_field_sig_id,
                real_generic_type_ids: None,
                instantiated_type_id: Some(type_id),
            },
        };
    }
}

fn sync_signature_parameter_locals(scene: &mut Scene) {
    let mut param_refs: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            if matches!(scene.ir_arena.value(*right), ValueData::ParameterRef { .. }) {
                param_refs.entry(*left).or_insert(*right);
            }
        }
    }
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(signature) = method.get_signature(&scene.registry) else {
            continue;
        };
        let locals = body.get_locals().clone();
        for parameter in &signature.method_sub_signature.parameters {
            if matches!(scene.registry.type_canonicalizer.get(parameter.type_id), Some(TypeData::Generic { constraint_id: None, .. })) {
                continue;
            }
            if let Some(&value_id) = locals.get(&parameter.name) {
                updates.push((value_id, parameter.type_id));
                if let Some(&param_ref) = param_refs.get(&value_id) {
                    updates.push((param_ref, parameter.type_id));
                }
            }
        }
    }
    for (value_id, type_id) in updates {
        match scene.ir_arena.value_mut(value_id) {
            ValueData::Local(local) if local.type_id != type_id => local.type_id = type_id,
            ValueData::ParameterRef { param_type_id, .. } if *param_type_id != type_id => *param_type_id = type_id,
            _ => {}
        }
    }
}

fn resolve_generic_constraints(scene: &mut Scene) {
    let mut method_updates: Vec<GenericMethodUpdate> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let scope_file = scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id.max(0) as usize)
            .map(|class| class.declaring_file_sig_id);
        let mut parameter_updates = Vec::new();
        for (index, parameter) in signature.method_sub_signature.parameters.iter().enumerate() {
            if let Some(new_type) = resolve_generic_in_type(scene, parameter.type_id, 0, scope_file) {
                parameter_updates.push((index, new_type));
            }
        }
        let return_update = resolve_generic_in_type(scene, signature.method_sub_signature.return_type_id, 0, scope_file);
        if !parameter_updates.is_empty() || return_update.is_some() {
            method_updates.push((id, parameter_updates, return_update));
        }
    }
    let mut generic_updates: Vec<(usize, Vec<u32>)> = Vec::new();
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(model) = scene.registry.method_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        let scope_file = scene
            .registry
            .method_sig_canonicalizer
            .get(id)
            .and_then(|signature| scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id.max(0) as usize))
            .map(|class| class.declaring_file_sig_id);
        let Some(generic_ids) = model.generic_type_ids.clone() else {
            continue;
        };
        let mut changed = false;
        let mut resolved = Vec::with_capacity(generic_ids.len());
        for generic_id in generic_ids {
            match resolve_generic_in_type(scene, generic_id, 0, scope_file) {
                Some(new_id) => {
                    changed = true;
                    resolved.push(new_id);
                }
                None => resolved.push(generic_id),
            }
        }
        if changed {
            generic_updates.push((id, resolved));
        }
    }
    for (id, resolved) in generic_updates {
        if let Some(model) = scene.registry.method_sig_canonicalizer.get_model_mut(id) {
            model.set_generic_type_ids(Some(resolved));
        }
    }
    for (id, parameter_updates, return_update) in method_updates {
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) {
            for (index, type_id) in parameter_updates {
                if let Some(parameter) = signature.method_sub_signature.parameters.get_mut(index) {
                    parameter.type_id = type_id;
                }
            }
            if let Some(type_id) = return_update {
                signature.method_sub_signature.return_type_id = type_id;
            }
        }
    }
}

fn resolve_generic_in_type(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>) -> Option<u32> {
    if depth > 5 {
        return None;
    }
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Generic {
            name,
            default_type_id,
            constraint_id,
            index,
        } => {
            let resolve_slot = |scene: &mut Scene, slot: Option<u32>| -> Option<u32> {
                let slot = slot?;
                if is_unclear(slot) {
                    resolve_unclear_type_at(scene, slot, 0, scope_file)
                } else {
                    resolve_generic_in_type(scene, slot, depth + 1, scope_file)
                }
            };
            let new_default = resolve_slot(scene, default_type_id);
            let new_constraint = resolve_slot(scene, constraint_id);
            if new_default.is_none() && new_constraint.is_none() {
                return None;
            }
            Some(scene.registry.generic_type_id(&name, new_default.or(default_type_id), new_constraint.or(constraint_id), index))
        }
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => {
            let reals = real_generic_type_ids?;
            let mut changed = false;
            let mut resolved = Vec::with_capacity(reals.len());
            for real in reals {
                match resolve_generic_in_type(scene, real, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(real),
                }
            }
            if !changed {
                return None;
            }
            let signature = if class_sig_id > 0 {
                scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)?
            } else {
                scene.registry.temp_class_sig_canonicalizer.get(temp_sig_id? as usize)?
            };
            Some(scene.registry.class_type_id(&signature, Some(resolved)))
        }
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => resolve_generic_in_type(scene, base_type_id, depth + 1, scope_file).map(|new_base| scene.registry.array_type_id(new_base, dimension, readonly_flag)),
        TypeData::Union { type_ids, curr_type_id } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for id in type_ids {
                match resolve_generic_in_type(scene, id, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(id),
                }
            }
            changed.then(|| scene.registry.union_type_id(&resolved, curr_type_id))
        }
        TypeData::Intersection { type_ids } => {
            let mut changed = false;
            let mut resolved = Vec::with_capacity(type_ids.len());
            for id in type_ids {
                match resolve_generic_in_type(scene, id, depth + 1, scope_file) {
                    Some(new_id) => {
                        changed = true;
                        resolved.push(new_id);
                    }
                    None => resolved.push(id),
                }
            }
            changed.then(|| scene.registry.intersection_type_id(&resolved))
        }
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            real_generic_type_ids,
        } => resolve_generic_in_type(scene, original_type_id, depth + 1, scope_file)
            .map(|new_original| scene.registry.alias_type_id(method_sig_id, &alias_name, new_original, generic_type_ids, real_generic_type_ids)),
        _ => None,
    }
}

fn resolve_unclear_locals(scene: &mut Scene) {
    let mut updates: Vec<(u32, u32)> = Vec::new();
    let candidates: Vec<(u32, u32)> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            crate::base::ir::ValueData::Local(local) => Some((index as u32, local.type_id)),
            _ => None,
        })
        .collect();
    for (index, type_id) in candidates {
        if let Some(resolved) = resolve_unclear_type_at(scene, type_id, 0, None) {
            if !is_unclear(resolved) && resolved != type_id {
                updates.push((index, resolved));
            }
        }
    }
    for (value_id, type_id) in updates {
        if let crate::base::ir::ValueData::Local(local) = scene.ir_arena.value_mut(value_id) {
            local.type_id = type_id;
        }
    }
}

fn resolve_function_reference_locals(scene: &mut Scene) {
    let mut updates: Vec<(u32, u32)> = Vec::new();
    for file in scene.get_files() {
        let Some(default_class) = file.get_default_class(&scene.registry) else {
            continue;
        };
        let mut functions: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
        for method in default_class.get_methods(&scene.registry, true) {
            let name = method.get_name(&scene.registry);
            if name.starts_with('%') || name == crate::common::ts_const::CONSTRUCTOR_NAME {
                continue;
            }
            if let Some(signature_id) = method.get_method_sig_id() {
                functions.entry(name).or_insert(signature_id as i32);
            }
        }
        if functions.is_empty() {
            continue;
        }
        let mut scan_classes = file.get_classes(&scene.registry);
        if let Some(default_class) = file.get_default_class(&scene.registry) {
            scan_classes.push(default_class);
        }
        for class in scan_classes {
            for method in class.get_methods(&scene.registry, true) {
                let Some(cfg_id) = method.get_cfg_id() else {
                    continue;
                };
                let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                    continue;
                };
                for block in &cfg.blocks {
                    for stmt_id in &block.stmts {
                        let stmt = scene.ir_arena.stmt(*stmt_id);
                        let mut values: Vec<u32> = Vec::new();
                        match stmt.kind {
                            crate::base::ir::StmtKind::Assign { left, right } => {
                                values.extend([left, right]);
                                match scene.ir_arena.value(right) {
                                    crate::base::ir::ValueData::InstanceInvokeExpr { base, invoke } => {
                                        values.push(*base);
                                        values.extend(invoke.args.iter().copied());
                                    }
                                    crate::base::ir::ValueData::PtrInvokeExpr { ptr, invoke } => {
                                        values.push(*ptr);
                                        values.extend(invoke.args.iter().copied());
                                    }
                                    crate::base::ir::ValueData::StaticInvokeExpr { invoke } => {
                                        values.extend(invoke.args.iter().copied());
                                    }
                                    _ => {}
                                }
                            }
                            crate::base::ir::StmtKind::Invoke { invoke_expr } => match scene.ir_arena.value(invoke_expr) {
                                crate::base::ir::ValueData::InstanceInvokeExpr { base, invoke } => {
                                    values.push(*base);
                                    values.extend(invoke.args.iter().copied());
                                }
                                crate::base::ir::ValueData::PtrInvokeExpr { ptr, invoke } => {
                                    values.push(*ptr);
                                    values.extend(invoke.args.iter().copied());
                                }
                                crate::base::ir::ValueData::StaticInvokeExpr { invoke } => {
                                    values.extend(invoke.args.iter().copied());
                                }
                                _ => {}
                            },
                            _ => {}
                        }
                        for value_id in values {
                            let crate::base::ir::ValueData::Local(local) = scene.ir_arena.value(value_id) else {
                                continue;
                            };
                            let unknown =
                                crate::utils::type_utils::is_unclear(local.type_id) || matches!(scene.registry.type_canonicalizer.get(local.type_id), Some(crate::base::r#type::TypeData::Unknown));
                            if !unknown {
                                continue;
                            }
                            if let Some(&signature_id) = functions.get(&local.name) {
                                updates.push((value_id, signature_id as u32));
                            }
                        }
                    }
                }
            }
        }
    }
    for (value_id, signature_id) in updates {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(signature_id as usize) else {
            continue;
        };
        let type_id = scene.registry.function_type_id(&signature, None);
        if let crate::base::ir::ValueData::Local(local) = scene.ir_arena.value_mut(value_id) {
            local.type_id = type_id;
        }
    }
}

fn select_overload_signature(scene: &Scene, class: &crate::model::ark_class::ArkClass, name: &str, args: &[u32]) -> Option<crate::model::ark_signature::MethodSignature> {
    let mut candidates: Vec<crate::model::ark_signature::MethodSignature> = Vec::new();
    for method in class.get_methods(&scene.registry, false) {
        let Some(signature) = method.get_signature(&scene.registry) else {
            continue;
        };
        if signature.method_sub_signature.method_name != name {
            continue;
        }
        if let Some(declares) = method.get_declare_sig_ids() {
            for declare_id in declares {
                if let Some(declare) = scene.registry.method_sig_canonicalizer.get(*declare_id as usize) {
                    if declare.method_sub_signature.parameters.len() == args.len() {
                        candidates.push(declare.clone());
                    }
                }
            }
        }
        candidates.push(signature.clone());
    }
    let mut fallback = None;
    for signature in candidates {
        let parameters = &signature.method_sub_signature.parameters;
        if parameters.len() != args.len() {
            continue;
        }
        if fallback.is_none() {
            fallback = Some(signature.clone());
        }
        let mut matched = true;
        for (parameter, &arg) in parameters.iter().zip(args) {
            let arg_type = crate::common::value_transformer::value_type_id_with_reg(&scene.ir_arena, &scene.registry, arg);
            if is_unknown_type(scene, arg_type) || is_unclear(arg_type) {
                continue;
            }
            if parameter.type_id != arg_type {
                matched = false;
                break;
            }
        }
        if matched {
            return Some(signature);
        }
    }
    fallback
}

fn resolve_instance_invokes(scene: &mut Scene) {
    let mut candidates = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        if let ValueData::InstanceInvokeExpr { base, invoke } = value {
            let base_type = match scene.ir_arena.value(*base) {
                ValueData::Local(local) => {
                    if local.name == "this" {
                        continue;
                    }
                    local.type_id
                }
                _ => continue,
            };
            let name = invoke
                .method_name
                .clone()
                .or_else(|| {
                    if invoke.method_sig_id >= 0 {
                        scene
                            .registry
                            .method_sig_canonicalizer
                            .get(invoke.method_sig_id as usize)
                            .map(|signature| signature.method_sub_signature.method_name.clone())
                    } else {
                        invoke.temp_method_sig_id.and_then(|id| {
                            scene
                                .registry
                                .temp_method_sig_canonicalizer
                                .get(id as usize)
                                .map(|signature| signature.method_sub_signature.method_name.clone())
                        })
                    }
                })
                .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()));
            let Some(name) = name.filter(|name| !name.is_empty() && name != "constructor") else {
                continue;
            };
            let unclear_name = unclear_reference_name(&scene.registry, base_type);
            let structural_type = matches!(
                scene.registry.type_canonicalizer.get(base_type),
                Some(TypeData::Array { .. }) | Some(TypeData::Tuple { .. }) | Some(TypeData::Union { .. }) | Some(TypeData::Intersection { .. })
            );
            if unclear_name.is_none() && is_unclear(base_type) && !structural_type && !matches!(scene.registry.type_canonicalizer.get(base_type), Some(TypeData::Unknown) | None) {
                continue;
            }
            candidates.push((index, base_type, name, unclear_name, invoke.args.clone()));
        }
    }
    for (index, base_type, name, unclear_name, args) in candidates {
        let signature = if let Some(class_name) = unclear_name {
            let mut found = None;
            for candidate in [class_name.clone(), format!("{class_name}Constructor")] {
                if let Some(signature) = find_member_across_named_classes(scene, &candidate, &name) {
                    found = Some(signature);
                    break;
                }
            }
            found
        } else {
            match resolve_class(scene, base_type) {
                Some((class, _)) => {
                    let class_name = class.get_name(&scene.registry);
                    match select_overload_signature(scene, &class, &name, &args) {
                        Some(mut signature) => {
                            signature.declaring_class_sig_id = class.get_class_sig_id();
                            Some(signature)
                        }
                        None => find_member_across_named_classes(scene, &class_name, &name),
                    }
                }
                None => type_class_name(&scene.registry, base_type).and_then(|class_name| find_member_across_named_classes(scene, &class_name, &name)),
            }
        };
        let Some(mut signature) = signature else {
            continue;
        };
        signature.declaring_class_temp_sig_id = None;
        let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
            invoke.method_sig_id = sig_id;
            invoke.temp_method_sig_id = temp_id;
            invoke.signature = Some(signature);
        }
    }
}

fn resolve_dynamic_import_members(scene: &mut Scene) {
    let files = scene.get_files();
    let mut module_locals: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*left) else {
            continue;
        };
        let mut value = *right;
        if let ValueData::AwaitExpr { promise } = scene.ir_arena.value(value) {
            value = *promise;
        }
        let ValueData::PtrInvokeExpr { invoke, .. } = scene.ir_arena.value(value) else {
            continue;
        };
        let name = invoke
            .method_name
            .clone()
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()));
        if name.as_deref() != Some("import") {
            continue;
        }
        let Some(specifier) = invoke.args.first().copied() else {
            continue;
        };
        let raw = match scene.ir_arena.value(specifier) {
            ValueData::Constant(constant) => constant.get_value().to_string(),
            _ => continue,
        };
        let target = raw.trim_matches(|c| c == '\'' || c == '"').to_string();
        if target.is_empty() {
            continue;
        }
        let mut resolved = None;
        for candidate in &files {
            if let Some(file) = crate::model::builder::ark_method_builder::resolve_import_file(&scene.registry, candidate, &target) {
                resolved = Some(file.get_file_sig_id());
                break;
            }
        }
        if let Some(file_id) = resolved {
            module_locals.insert(local.name.clone(), file_id);
        }
    }
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*left) else {
            continue;
        };
        let ValueData::AwaitExpr { promise } = scene.ir_arena.value(*right) else {
            continue;
        };
        let ValueData::Local(promise_local) = scene.ir_arena.value(*promise) else {
            continue;
        };
        if let Some(&file_id) = module_locals.get(&promise_local.name) {
            module_locals.insert(local.name.clone(), file_id);
        }
    }
    if module_locals.is_empty() {
        return;
    }
    let mut candidates: Vec<(usize, i32, String)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, field, .. } = value else {
            continue;
        };
        let ValueData::Local(local) = scene.ir_arena.value(*base) else {
            continue;
        };
        let Some(&file_id) = module_locals.get(&local.name) else {
            continue;
        };
        candidates.push((index, file_id, field_name_for_ref(scene, field)));
    }
    for (index, file_id, name) in candidates {
        let Some(file) = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize).cloned() else {
            continue;
        };
        let Some(default_class) = file.get_default_class(&scene.registry) else {
            continue;
        };
        let exported = file.get_export_infos().iter().any(|info| info.get_export_clause_name() == name)
            || default_class.get_static_method_with_name(&scene.registry, &name).is_some()
            || default_class.get_method_with_name(&scene.registry, &name).is_some();
        if !exported {
            continue;
        }
        let class_sig = default_class.get_signature(&scene.registry).clone();
        let (class_sig_id, temp_sig_id) = scene.registry.route_class_signature(&class_sig);
        let field_sig = crate::model::ark_signature::FieldSignature::new_class(&name, class_sig_id, scene.registry.unknown_type_id(), true, temp_sig_id);
        let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&field_sig);
        *scene.ir_arena.value_mut(index as u32) = ValueData::StaticFieldRef {
            field: FieldRefData {
                field_sig_id,
                temp_field_sig_id,
                real_generic_type_ids: None,
                instantiated_type_id: None,
            },
        };
    }
}

fn resolve_new_exprs(scene: &mut Scene) {
    let candidates: Vec<(usize, u32)> = scene
        .ir_arena
        .values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            ValueData::NewExpr { class_type_id } => Some((index, *class_type_id)),
            _ => None,
        })
        .collect();
    let mut namespace_member_types: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let namespace_name = namespace.get_name(&scene.registry);
        for class in namespace.get_classes(&scene.registry) {
            let class_name = class.get_name(&scene.registry);
            if class_name.is_empty() {
                continue;
            }
            if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
                namespace_member_types
                    .entry(format!("{namespace_name}.{class_name}"))
                    .or_insert_with(|| scene.registry.class_type_id(&signature, None));
            }
        }
    }
    let local_types: std::collections::HashMap<String, u32> = scene
        .ir_arena
        .values
        .iter()
        .filter_map(|value| match value {
            ValueData::Local(local) => Some((local.name.clone(), local.type_id)),
            _ => None,
        })
        .collect();
    for (index, class_type_id) in candidates {
        let temp_name = match scene.registry.type_canonicalizer.get(class_type_id) {
            Some(TypeData::Class {
                temp_sig_id: Some(temp_id),
                class_sig_id,
                ..
            }) if class_sig_id <= 0 => scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.class_name.clone()),
            _ => None,
        };
        if let Some(name) = temp_name.as_deref() {
            if let Some(&resolved_type) = namespace_member_types.get(name) {
                if let ValueData::NewExpr { class_type_id } = &mut scene.ir_arena.values[index] {
                    *class_type_id = resolved_type;
                }
                continue;
            }
        }
        let resolved = resolve_class(scene, class_type_id).or_else(|| {
            let name = match scene.registry.type_canonicalizer.get(class_type_id) {
                Some(TypeData::Class { temp_sig_id: Some(temp_id), .. }) => scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.class_name.clone()),
                _ => None,
            }?;
            let local_type = *local_types.get(&name)?;
            resolve_class(scene, local_type)
        });
        if let Some((_, formal_id)) = resolved {
            if let ValueData::NewExpr { class_type_id } = &mut scene.ir_arena.values[index] {
                *class_type_id = formal_id;
            }
        }
    }
    for stmt_index in 0..scene.ir_arena.stmts.len() {
        let assigned_type = match &scene.ir_arena.stmts[stmt_index].kind {
            StmtKind::Assign { left, right } => match (&scene.ir_arena.values[*left as usize], &scene.ir_arena.values[*right as usize]) {
                (ValueData::Local(_), ValueData::NewExpr { class_type_id }) => Some((*left, *class_type_id)),
                _ => None,
            },
            _ => None,
        };
        if let Some((left, type_id)) = assigned_type {
            if let ValueData::Local(local) = &mut scene.ir_arena.values[left as usize] {
                local.type_id = type_id;
            }
        }
    }
}

fn collect_classes(file: &ArkFile, reg: &Registry) -> Vec<ArkClass> {
    let mut classes = file.get_classes(reg);
    for namespace in file.get_namespaces(reg) {
        collect_namespace_classes(reg, &namespace, &mut classes);
    }
    classes
}

fn collect_namespace_classes(reg: &Registry, namespace: &crate::model::ark_namespace::ArkNamespace, classes: &mut Vec<ArkClass>) {
    classes.extend(namespace.get_classes(reg));
    for child in namespace.get_namespaces(reg) {
        collect_namespace_classes(reg, &child, classes);
    }
}

fn infer_class(scene: &mut Scene, class: &ArkClass) {
    let fields_started = timer(scene);
    for field in class.get_fields(&scene.registry) {
        infer_field(scene, &field);
    }
    if let Some(fields_started) = fields_started {
        scene.statistics.count("infer.field_ms", fields_started.elapsed().as_millis() as u64);
    }
    let methods_started = timer(scene);
    for method in class.get_methods(&scene.registry, true) {
        infer_method(scene, &method);
    }
    if let Some(methods_started) = methods_started {
        scene.statistics.count("infer.class_methods_ms", methods_started.elapsed().as_millis() as u64);
    }
}

fn is_unknown_type(scene: &Scene, type_id: u32) -> bool {
    type_id == 0 || matches!(scene.registry.type_canonicalizer.get(type_id), Some(TypeData::Unknown) | None)
}

fn infer_field(scene: &mut Scene, field: &ArkField) {
    if is_unclear(field.get_type_id(&scene.registry)) {
        let scope_file = scene
            .registry
            .class_sig_canonicalizer
            .get_model(field.get_declaring_class_id().max(0) as usize)
            .map(|class| class.declaring_file_id);
        let resolved = match scope_file {
            Some(file_id) => resolve_unclear_type_in_file(scene, field.get_type_id(&scene.registry), file_id),
            None => resolve_unclear_type(scene, field.get_type_id(&scene.registry)),
        };
        if let Some(type_id) = resolved {
            if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field.get_field_sig_id() as usize) {
                signature.type_id = type_id;
            }
        }
    }
    let initializer = field.get_initializer().to_vec();
    for stmt in initializer {
        infer_stmt(scene, None, stmt, &mut HashSet::new());
    }
    if !is_unknown_type(scene, field.get_type_id(&scene.registry)) {
        return;
    }
    let Some(last) = field.get_initializer().last().copied() else {
        return;
    };
    let initializer_value = match scene.ir_arena.stmt(last).kind.clone() {
        StmtKind::Assign { right, .. } => right,
        StmtKind::Invoke { invoke_expr } => invoke_expr,
        _ => return,
    };
    let type_id = infer_value(scene, initializer_value, &mut HashSet::new());
    if is_unclear(type_id) {
        return;
    }
    if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field.get_field_sig_id() as usize) {
        signature.type_id = type_id;
    }
}

fn timer(scene: &Scene) -> Option<std::time::Instant> {
    scene.statistics.is_enabled().then(std::time::Instant::now)
}

fn infer_method(scene: &mut Scene, method: &ArkMethod) {
    let started = timer(scene);
    infer_method_parameters(scene, method);
    let Some(body) = method.get_body() else {
        return;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return;
    };
    let stmt_ids: Vec<u32> = scene.cfgs[cfg_id as usize].get_stmts();
    let stmt_started = timer(scene);
    for &stmt_id in &stmt_ids {
        infer_stmt(scene, Some(method), stmt_id, &mut HashSet::new());
    }
    if let Some(stmt_started) = stmt_started {
        scene.statistics.count("infer.stmt_ms", stmt_started.elapsed().as_millis() as u64);
    }
    if let Some(started) = started {
        scene.statistics.count("infer.method_ms", started.elapsed().as_millis() as u64);
    }
}

fn collect_alias_type_ids(scene: &Scene) -> std::collections::HashMap<String, u32> {
    let mut aliases = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::AliasTypeDefine { alias_type_id, .. } = stmt.kind {
            if let Some(TypeData::AliasType { alias_name, .. }) = scene.registry.type_canonicalizer.get(alias_type_id) {
                aliases.insert(alias_name, alias_type_id);
            }
        }
    }
    aliases
}

fn alias_original_is_tuple(scene: &Scene, alias_id: u32) -> bool {
    let Some(TypeData::AliasType { original_type_id, .. }) = scene.registry.type_canonicalizer.get(alias_id) else {
        return false;
    };
    matches!(scene.registry.type_canonicalizer.get(original_type_id), Some(TypeData::Tuple { .. }))
}

fn alias_replacement(scene: &mut Scene, aliases: &std::collections::HashMap<String, u32>, type_id: u32) -> Option<u32> {
    if let Some(TypeData::Union { type_ids, curr_type_id }) = scene.registry.type_canonicalizer.get(type_id) {
        let members = type_ids.clone();
        let curr = curr_type_id;
        let mut changed = false;
        let mut rebuilt = Vec::with_capacity(members.len());
        for member in members {
            let keep_unresolved = matches!(scene.registry.type_canonicalizer.get(member), Some(TypeData::UnclearReference { name, .. }) if aliases.get(name.as_str()).map(|&alias_id| alias_original_is_tuple(scene, alias_id)).unwrap_or(false));
            if keep_unresolved {
                rebuilt.push(member);
                continue;
            }
            match alias_replacement(scene, aliases, member) {
                Some(new_id) => {
                    changed = true;
                    rebuilt.push(new_id);
                }
                None => rebuilt.push(member),
            }
        }
        return if changed { Some(scene.registry.union_type_id(&rebuilt, curr)) } else { None };
    }
    if let Some(TypeData::Array {
        base_type_id,
        dimension,
        readonly_flag,
    }) = scene.registry.type_canonicalizer.get(type_id)
    {
        let base = base_type_id;
        let new_base = alias_replacement(scene, aliases, base)?;
        return Some(scene.registry.array_type_id(new_base, dimension, readonly_flag));
    }
    if let Some(TypeData::Intersection { type_ids }) = scene.registry.type_canonicalizer.get(type_id) {
        let members = type_ids.clone();
        let mut changed = false;
        let mut rebuilt = Vec::with_capacity(members.len());
        for member in members {
            match alias_replacement(scene, aliases, member) {
                Some(new_id) => {
                    changed = true;
                    rebuilt.push(new_id);
                }
                None => rebuilt.push(member),
            }
        }
        return if changed { Some(scene.registry.intersection_type_id(&rebuilt)) } else { None };
    }
    let (name, real_generic_type_ids) = match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::UnclearReference { name, real_generic_type_ids } => (name.clone(), real_generic_type_ids.clone()),
        _ => return None,
    };
    let alias_id = *aliases.get(&name)?;
    let Some(mut reals) = real_generic_type_ids else {
        return Some(alias_id);
    };
    let (method_sig_id, alias_name, original_type_id, generic_type_ids) = match scene.registry.type_canonicalizer.get(alias_id)? {
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            generic_type_ids,
            ..
        } => (method_sig_id, alias_name.clone(), original_type_id, generic_type_ids.clone()),
        _ => return Some(alias_id),
    };
    let declared_generics: Vec<u32> = generic_type_ids.clone().unwrap_or_default();
    for &generic_id in declared_generics.get(reals.len()..).unwrap_or_default() {
        let default_type_id = match scene.registry.type_canonicalizer.get(generic_id) {
            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or_else(|| scene.registry.unknown_type_id()),
            _ => scene.registry.unknown_type_id(),
        };
        reals.push(default_type_id);
    }
    Some(scene.registry.alias_type_id(method_sig_id, &alias_name, original_type_id, Some(declared_generics), Some(reals)))
}

type AliasUpdate = (usize, Vec<(usize, u32)>, Option<u32>);

fn resolve_type_aliases(scene: &mut Scene) {
    let aliases = collect_alias_type_ids(scene);
    if aliases.is_empty() {
        return;
    }
    let method_count = scene.registry.method_sig_canonicalizer.size();
    let mut updates: Vec<AliasUpdate> = Vec::new();
    for id in 0..method_count {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let mut param_updates = Vec::new();
        for (index, parameter) in signature.method_sub_signature.parameters.iter().enumerate() {
            if let Some(new_id) = alias_replacement(scene, &aliases, parameter.type_id) {
                param_updates.push((index, new_id));
            }
        }
        let return_update = alias_replacement(scene, &aliases, signature.method_sub_signature.return_type_id);
        if !param_updates.is_empty() || return_update.is_some() {
            updates.push((id, param_updates, return_update));
        }
    }
    for (id, param_updates, return_update) in updates {
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) {
            for (index, new_id) in param_updates {
                if let Some(parameter) = signature.method_sub_signature.parameters.get_mut(index) {
                    parameter.type_id = new_id;
                }
            }
            if let Some(new_id) = return_update {
                signature.method_sub_signature.return_type_id = new_id;
            }
        }
    }
    let field_count = scene.registry.field_sig_canonicalizer.size();
    let mut field_updates: Vec<(usize, u32)> = Vec::new();
    for id in 0..field_count {
        let Some(signature) = scene.registry.field_sig_canonicalizer.get(id) else {
            continue;
        };
        if let Some(new_id) = alias_replacement(scene, &aliases, signature.type_id) {
            field_updates.push((id, new_id));
        }
    }
    for (id, new_id) in field_updates {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(id) {
            signature.type_id = new_id;
        }
    }
}

fn resolve_alias_type_defines(scene: &mut Scene) {
    let candidates: Vec<(usize, u32)> = scene
        .ir_arena
        .stmts
        .iter()
        .enumerate()
        .filter_map(|(index, stmt)| match stmt.kind {
            StmtKind::AliasTypeDefine { right_type_id, .. } => Some((index, right_type_id)),
            _ => None,
        })
        .collect();
    let mut updates: Vec<(usize, u32)> = Vec::new();
    for (index, right_type_id) in candidates {
        if let Some(new_right) = resolve_unclear_type(scene, right_type_id) {
            updates.push((index, new_right));
        }
    }
    for (index, new_right) in updates {
        if let StmtKind::AliasTypeDefine { right_type_id, .. } = &mut scene.ir_arena.stmts[index].kind {
            *right_type_id = new_right;
        }
    }
}

fn finalize_struct_constructor_params(scene: &mut Scene) {
    let class_count = scene.registry.class_sig_canonicalizer.size();
    for id in 0..class_count {
        let Some(mut class) = scene.registry.class_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        if class.get_category() != crate::model::ark_class::class_category::STRUCT {
            continue;
        }
        let Some(mut ctor) = class.get_method_with_name(&scene.registry, "constructor") else {
            continue;
        };
        let Some(class_sig) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) else {
            continue;
        };
        let class_type_id = scene.registry.class_type_id(&class_sig, None);
        let Some(mut signature) = ctor.get_signature(&scene.registry).cloned() else {
            continue;
        };
        let mut changed = false;
        for parameter in &mut signature.method_sub_signature.parameters {
            if parameter.name == "value" && matches!(scene.registry.type_canonicalizer.get(parameter.type_id), Some(TypeData::Class { .. })) && parameter.type_id != class_type_id {
                parameter.type_id = class_type_id;
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        ctor.set_implementation_signature(&mut scene.registry, signature);
        class.add_method(&mut scene.registry, &ctor);
        scene.registry.register_class(class.get_class_sig_id(), class);
    }
}

fn finalize_void_returns(scene: &mut Scene) {
    let method_count = scene.registry.method_sig_canonicalizer.size();
    for id in 0..method_count {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get(id) else {
            continue;
        };
        let method = match scene.registry.method_sig_canonicalizer.get_model(id) {
            Some(method) => method.clone(),
            None => continue,
        };
        let Some(body) = method.get_body() else {
            continue;
        };
        if body.get_cfg().is_none() {
            continue;
        }
        let is_async = method.get_modifiers() & crate::model::ark_base_model::modifier_type::ASYNC != 0;
        let is_generator = method.get_asterisk_token();
        if is_async || is_generator {
            continue;
        }
        let return_type_id = signature.method_sub_signature.return_type_id;
        let unknown_return = matches!(
            scene.registry.type_canonicalizer.get(return_type_id),
            Some(TypeData::Unknown) | Some(TypeData::UnclearReference { .. }) | None
        );
        if !unknown_return {
            continue;
        }
        let void_type = scene.registry.type_canonicalizer.get_or_create_id(&TypeData::Void, false);
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) {
            signature.method_sub_signature.return_type_id = void_type;
        }
    }
}

fn infer_method_parameters(scene: &mut Scene, method: &ArkMethod) {
    let Some(signature_id) = method.get_method_sig_id() else {
        return;
    };
    let Some(signature) = scene.registry.method_sig_canonicalizer.get(signature_id as usize) else {
        return;
    };
    let scope_file = scene
        .registry
        .class_sig_canonicalizer
        .get_model(signature.declaring_class_sig_id.max(0) as usize)
        .map(|class| class.declaring_file_id);
    let mut updates = Vec::new();
    for (index, parameter) in signature.method_sub_signature.parameters.iter().enumerate() {
        if is_unclear(parameter.type_id) {
            let resolved = match scope_file {
                Some(file_id) => resolve_unclear_type_in_file(scene, parameter.type_id, file_id),
                None => resolve_unclear_type(scene, parameter.type_id),
            };
            if let Some(type_id) = resolved {
                updates.push((index, type_id));
            }
        }
    }
    let return_update = if is_unclear(signature.method_sub_signature.return_type_id) {
        match scope_file {
            Some(file_id) => resolve_unclear_type_in_file(scene, signature.method_sub_signature.return_type_id, file_id),
            None => resolve_unclear_type(scene, signature.method_sub_signature.return_type_id),
        }
    } else {
        None
    };
    if updates.is_empty() && return_update.is_none() {
        return;
    }
    if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(signature_id as usize) {
        for (index, type_id) in updates {
            if let Some(parameter) = signature.method_sub_signature.parameters.get_mut(index) {
                parameter.type_id = type_id;
            }
        }
        if let Some(type_id) = return_update {
            signature.method_sub_signature.return_type_id = type_id;
        }
    }
}

fn pad_real_generic_type_ids(scene: &mut Scene, class: &ArkClass, real_generic_type_ids: Option<Vec<u32>>) -> Option<Vec<u32>> {
    let mut reals = real_generic_type_ids?;
    let Some(generic_ids) = class.get_generic_type_ids().map(|ids| ids.to_vec()) else {
        return Some(reals);
    };
    for &generic_id in generic_ids.get(reals.len()..).unwrap_or_default() {
        let default_type_id = match scene.registry.type_canonicalizer.get(generic_id) {
            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or_else(|| scene.registry.unknown_type_id()),
            _ => scene.registry.unknown_type_id(),
        };
        reals.push(default_type_id);
    }
    Some(reals)
}

fn resolve_unclear_type(scene: &mut Scene, type_id: u32) -> Option<u32> {
    resolve_unclear_type_at(scene, type_id, 0, None)
}

fn resolve_unclear_type_in_file(scene: &mut Scene, type_id: u32, file_id: i32) -> Option<u32> {
    resolve_unclear_type_at(scene, type_id, 0, Some(file_id))
}

fn find_namespace_by_name(scene: &Scene, name: &str) -> Option<crate::model::ark_namespace::ArkNamespace> {
    for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if namespace.get_name(&scene.registry) == name {
            return Some(namespace.clone());
        }
    }
    None
}

fn find_class_in_file(scene: &Scene, file_id: i32, name: &str) -> Option<ArkClass> {
    if !scene.class_name_index.is_empty() {
        let ids = scene.class_ids_by_name(name)?;
        return ids.iter().find_map(|id| {
            let class = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize)?;
            (class.declaring_file_id == file_id).then(|| class.clone())
        });
    }
    (0..scene.registry.class_sig_canonicalizer.size()).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        (class.declaring_file_id == file_id && class.get_signature(&scene.registry).class_name == name).then(|| class.clone())
    })
}

fn resolve_unclear_type_at(scene: &mut Scene, type_id: u32, depth: u32, scope_file: Option<i32>) -> Option<u32> {
    if depth > 4 {
        return None;
    }
    if let Some(TypeData::Union { type_ids, curr_type_id }) = scene.registry.type_canonicalizer.get(type_id) {
        let members = type_ids.clone();
        let curr = curr_type_id;
        let mut changed = false;
        let mut resolved = Vec::with_capacity(members.len());
        for member in members {
            match resolve_unclear_type_at(scene, member, depth + 1, scope_file) {
                Some(new_id) => {
                    changed = true;
                    resolved.push(new_id);
                }
                None => resolved.push(member),
            }
        }
        if changed {
            return Some(scene.registry.union_type_id(&resolved, curr));
        }
        return None;
    }
    if let Some(TypeData::Intersection { type_ids }) = scene.registry.type_canonicalizer.get(type_id) {
        let members = type_ids.clone();
        let mut changed = false;
        let mut resolved = Vec::with_capacity(members.len());
        for member in members {
            match resolve_unclear_type_at(scene, member, depth + 1, scope_file) {
                Some(new_id) => {
                    changed = true;
                    resolved.push(new_id);
                }
                None => resolved.push(member),
            }
        }
        if changed {
            return Some(scene.registry.intersection_type_id(&resolved));
        }
        return None;
    }
    if let Some(TypeData::Array {
        base_type_id,
        dimension,
        readonly_flag,
    }) = scene.registry.type_canonicalizer.get(type_id)
    {
        if let Some(new_base) = resolve_unclear_type_at(scene, base_type_id, depth + 1, scope_file) {
            return Some(scene.registry.array_type_id(new_base, dimension, readonly_flag));
        }
        return None;
    }
    if let Some(TypeData::AliasType {
        method_sig_id,
        alias_name,
        original_type_id,
        generic_type_ids,
        real_generic_type_ids,
    }) = scene.registry.type_canonicalizer.get(type_id)
    {
        if let Some(new_original) = resolve_unclear_type_at(scene, original_type_id, depth + 1, scope_file) {
            return Some(scene.registry.alias_type_id(method_sig_id, &alias_name, new_original, generic_type_ids, real_generic_type_ids));
        }
        return None;
    }
    let (name, generic_ids) = match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::UnclearReference { name, real_generic_type_ids } => {
            if name == crate::common::type_inference::BUILTIN_ARRAY {
                if let Some(&first) = real_generic_type_ids.as_ref().and_then(|reals| reals.first()) {
                    return Some(scene.registry.array_type_id(first, 1, None));
                }
            }
            (name.clone(), real_generic_type_ids)
        }
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } if class_sig_id <= 0 => {
            let temp_sig_id = temp_sig_id?;
            let signature = scene.registry.temp_class_sig_canonicalizer.get(temp_sig_id as usize)?;
            (signature.class_name.clone(), real_generic_type_ids)
        }
        _ => return None,
    };
    if let Some(file_id) = scope_file {
        if let Some(class) = find_class_in_file(scene, file_id, &name) {
            let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
            if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
                return Some(scene.registry.class_type_id(&signature, reals));
            }
        }
    }
    if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, &name) {
        if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
            let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
            if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_id as usize) {
                return Some(scene.registry.class_type_id(&signature, reals));
            }
        }
    }
    if let Some(class) = find_class_by_name(scene, &name) {
        let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
            return Some(scene.registry.class_type_id(&signature, reals));
        }
    }
    if let Some(class) = find_qualified_class(scene, &name) {
        let reals = pad_real_generic_type_ids(scene, &class, generic_ids.clone());
        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
            return Some(scene.registry.class_type_id(&signature, reals));
        }
    }
    let builtin = crate::common::type_inference::build_type_id_from_str(&mut scene.registry, &name);
    if !is_unclear(builtin) { Some(builtin) } else { None }
}

fn infer_stmt(scene: &mut Scene, method: Option<&ArkMethod>, stmt_id: u32, visited: &mut HashSet<ValueId>) {
    enum Shape {
        Assign(u32, u32),
        Invoke(u32),
        Condition(u32),
        Return(u32),
        Throw(u32),
        None,
    }

    let shape = match &scene.ir_arena.stmts[stmt_id as usize].kind {
        StmtKind::Assign { left, right } => Shape::Assign(*left, *right),
        StmtKind::Invoke { invoke_expr } => Shape::Invoke(*invoke_expr),
        StmtKind::If { condition_expr } => Shape::Condition(*condition_expr),
        StmtKind::Return { op } => Shape::Return(*op),
        StmtKind::Throw { op } => Shape::Throw(*op),
        StmtKind::ReturnVoid | StmtKind::Dummy { .. } | StmtKind::AliasTypeDefine { .. } => Shape::None,
    };

    let started = timer(scene);
    match shape {
        Shape::Assign(left, right) => {
            let right_type = infer_value(scene, right, visited);
            assign_type(scene, left, right_type, visited);
            let _ = infer_value(scene, left, visited);
            let instance_field = match &scene.ir_arena.values[left as usize] {
                ValueData::InstanceFieldRef { base, field, dynamic } => Some((*base, field.clone(), *dynamic)),
                _ => None,
            };
            if let Some((base, field, dynamic)) = instance_field {
                if !is_unclear(right_type) {
                    let base_type = infer_value(scene, base, visited);
                    if let Some((field_sig_id, _)) = resolve_instance_field(scene, base_type, &field, dynamic) {
                        if let ValueData::InstanceFieldRef { field: value_field, .. } = &mut scene.ir_arena.values[left as usize] {
                            value_field.field_sig_id = field_sig_id;
                        }
                        set_field_type_by_id(scene, field_sig_id, right_type);
                    } else {
                        set_field_type(scene, &field, right_type);
                    }
                }
            }
        }
        Shape::Invoke(invoke_expr) => {
            infer_value(scene, invoke_expr, visited);
        }
        Shape::Condition(condition_expr) => {
            infer_value(scene, condition_expr, visited);
        }
        Shape::Return(op) => {
            let type_id = infer_value(scene, op, visited);
            if let Some(method) = method {
                set_method_return_type(scene, method, type_id);
            }
        }
        Shape::Throw(op) => {
            infer_value(scene, op, visited);
        }
        Shape::None => {}
    }
    if let Some(started) = started {
        let elapsed = started.elapsed().as_millis() as u64;
        match &scene.ir_arena.stmts[stmt_id as usize].kind {
            StmtKind::Assign { .. } => scene.statistics.count("infer.assign_ms", elapsed),
            StmtKind::Invoke { .. } => scene.statistics.count("infer.invoke_ms", elapsed),
            StmtKind::If { .. } => scene.statistics.count("infer.if_ms", elapsed),
            StmtKind::Return { .. } => scene.statistics.count("infer.return_ms", elapsed),
            _ => scene.statistics.count("infer.other_ms", elapsed),
        }
    }
}

fn assign_type(scene: &mut Scene, left: u32, right_type: u32, visited: &mut HashSet<ValueId>) {
    if is_unclear(right_type) {
        return;
    }
    if let ValueData::Local(local) = scene.ir_arena.value_mut(left) {
        if is_unclear(local.type_id) {
            local.type_id = right_type;
        }
    }
    let _ = visited;
}

fn infer_value(scene: &mut Scene, id: u32, visited: &mut HashSet<ValueId>) -> u32 {
    if !visited.insert(id) {
        return 0;
    }
    match &scene.ir_arena.values[id as usize] {
        ValueData::Local(local) => {
            let mut type_id = local.type_id;
            if is_unclear(type_id) {
                let name = local.name.clone();
                if let Some(class) = find_class_by_name(scene, &name) {
                    if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
                        type_id = scene.registry.class_type_id(&signature, None);
                    }
                    if let ValueData::Local(value) = &mut scene.ir_arena.values[id as usize] {
                        value.type_id = type_id;
                    }
                }
            }
            return type_id;
        }
        ValueData::Constant(constant) => return constant.get_type_id(),
        ValueData::ThisRef { type_id } => return *type_id,
        ValueData::CaughtExceptionRef { type_id } => return *type_id,
        ValueData::ClosureFieldRef { type_id, .. } => return *type_id,
        ValueData::ParameterRef { param_type_id, .. } => {
            let type_id = *param_type_id;
            if is_unclear(type_id) {
                if let Some(resolved) = resolve_unclear_type(scene, type_id) {
                    if let ValueData::ParameterRef { param_type_id: value, .. } = &mut scene.ir_arena.values[id as usize] {
                        *value = resolved;
                    }
                    return resolved;
                }
            }
            return type_id;
        }
        _ => {}
    }
    let value = scene.ir_arena.value(id).clone();
    match value {
        ValueData::Local(_) | ValueData::Constant(_) | ValueData::ThisRef { .. } | ValueData::ParameterRef { .. } | ValueData::CaughtExceptionRef { .. } | ValueData::ClosureFieldRef { .. } => 0,
        ValueData::ArrayRef { base, .. } => {
            let base_type = infer_value(scene, base, visited);
            element_type(scene, base_type)
        }
        ValueData::InstanceFieldRef { base, field, dynamic } => {
            if let ValueData::Local(local) = scene.ir_arena.value(base) {
                let member_name = field_name_for_ref(scene, &field);
                if let Some(namespace) = find_namespace_by_name(scene, &local.name) {
                    if let Some(member) = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == member_name) {
                        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(member.get_class_sig_id() as usize) {
                            let type_id = scene.registry.class_type_id(&signature, None);
                            let field_signature = crate::model::ark_signature::FieldSignature::new_namespace(&member_name, namespace.get_namespace_sig_id(), type_id, true);
                            let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&field_signature);
                            *scene.ir_arena.value_mut(id) = ValueData::StaticFieldRef {
                                field: FieldRefData {
                                    field_sig_id,
                                    temp_field_sig_id,
                                    real_generic_type_ids: None,
                                    instantiated_type_id: Some(type_id),
                                },
                            };
                            return type_id;
                        }
                    }
                }
            }
            let base_type = infer_value(scene, base, visited);
            if dynamic {
                if let Some(TypeData::Array { base_type_id, .. }) = scene.registry.type_canonicalizer.get(base_type) {
                    let field_name = field_name_for_ref(scene, &field);
                    if let Some(index) = scene.ir_arena.values.iter().position(|value| matches!(value, ValueData::Local(local) if local.name == field_name)) {
                        *scene.ir_arena.value_mut(id) = ValueData::ArrayRef { base, index: index as ValueId };
                        return base_type_id;
                    }
                }
            }
            if let Some((class, _)) = resolve_class(scene, base_type) {
                let field_name = field_name_for_ref(scene, &field);
                if let Some(resolved_field) = class.get_static_field_with_name(&mut scene.registry, &field_name.clone()) {
                    let field_sig_id = resolved_field.get_field_sig_id();
                    let field_type_id = resolved_field.get_type_id(&scene.registry);
                    *scene.ir_arena.value_mut(id) = ValueData::StaticFieldRef {
                        field: FieldRefData {
                            field_sig_id,
                            temp_field_sig_id: None,
                            real_generic_type_ids: None,
                            instantiated_type_id: Some(field_type_id),
                        },
                    };
                    return field_type_id;
                }
            }
            if let Some((field_sig_id, type_id)) = resolve_instance_field(scene, base_type, &field, dynamic) {
                if let ValueData::InstanceFieldRef { field: value_field, .. } = scene.ir_arena.value_mut(id) {
                    value_field.field_sig_id = field_sig_id;
                    value_field.temp_field_sig_id = None;
                }
                if let Some((class, _)) = resolve_class(scene, base_type) {
                    let static_field_name = field_name_for_ref(scene, &field);
                    if let Some(resolved_field) = class.get_static_field_with_name(&mut scene.registry, &static_field_name) {
                        let field_sig_id = resolved_field.get_field_sig_id();
                        let field_type_id = resolved_field.get_type_id(&scene.registry);
                        *scene.ir_arena.value_mut(id) = ValueData::StaticFieldRef {
                            field: FieldRefData {
                                field_sig_id,
                                temp_field_sig_id: None,
                                real_generic_type_ids: None,
                                instantiated_type_id: Some(field_type_id),
                            },
                        };
                        return field_type_id;
                    }
                }
                if let Some((class, _)) = resolve_class(scene, base_type) {
                    let field_name = field_name_for_ref(scene, &field);
                    if let Some(resolved_field) = class.get_field_with_name(&mut scene.registry, &field_name) {
                        if resolved_field.is_static() {
                            let mut static_field = field.clone();
                            static_field.field_sig_id = field_sig_id;
                            *scene.ir_arena.value_mut(id) = ValueData::StaticFieldRef { field: static_field };
                        }
                    }
                    if let Some(method) = class.get_static_method_with_name(&scene.registry, &field_name) {
                        if let Some(method_signature) = method.get_signature(&scene.registry).cloned() {
                            let function_type = scene.registry.function_type_id(&method_signature, None);
                            let field_signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, class.get_class_sig_id(), function_type, true, None);
                            let mut model = crate::model::ark_field::ArkField::new(class.get_class_sig_id());
                            model.set_signature(&mut scene.registry, &field_signature);
                            let method_ref_id = model.get_field_sig_id();
                            *scene.ir_arena.value_mut(id) = ValueData::StaticFieldRef {
                                field: FieldRefData {
                                    field_sig_id: method_ref_id,
                                    temp_field_sig_id: None,
                                    real_generic_type_ids: None,
                                    instantiated_type_id: Some(function_type),
                                },
                            };
                            return function_type;
                        }
                    }
                }
                type_id
            } else {
                if let Some((class, _)) = resolve_class(scene, base_type) {
                    let field_name = field_name_for_ref(scene, &field);
                    if let Some(method) = class.get_static_method_with_name(&scene.registry, &field_name) {
                        if let Some(method_signature) = method.get_signature(&scene.registry).cloned() {
                            let function_type = scene.registry.function_type_id(&method_signature, None);
                            let field_signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, class.get_class_sig_id(), function_type, true, None);
                            let mut model = crate::model::ark_field::ArkField::new(class.get_class_sig_id());
                            model.set_signature(&mut scene.registry, &field_signature);
                            let method_ref_id = model.get_field_sig_id();
                            *scene.ir_arena.value_mut(id) = ValueData::StaticFieldRef {
                                field: FieldRefData {
                                    field_sig_id: method_ref_id,
                                    temp_field_sig_id: None,
                                    real_generic_type_ids: None,
                                    instantiated_type_id: Some(function_type),
                                },
                            };
                            return function_type;
                        }
                    }
                }
                field_type(&scene.registry, &field)
            }
        }
        ValueData::StaticFieldRef { field } => field_type(&scene.registry, &field),
        ValueData::InstanceInvokeExpr { base, invoke } => {
            let base_type = infer_value(scene, base, visited);
            let is_constructor = invoke
                .signature
                .as_ref()
                .map(|signature| signature.method_sub_signature.method_name == "constructor")
                .or_else(|| {
                    scene
                        .registry
                        .method_sig_canonicalizer
                        .get(invoke.method_sig_id.max(0) as usize)
                        .map(|signature| signature.method_sub_signature.method_name == "constructor")
                })
                .unwrap_or(false);
            if is_constructor && !is_unclear(base_type) {
                if let Some((method_sig_id, _)) = resolve_invoke(scene, Some(base_type), &invoke) {
                    if let ValueData::InstanceInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id) {
                        value_invoke.method_sig_id = method_sig_id;
                        value_invoke.temp_method_sig_id = None;
                    }
                }
                return base_type;
            }
            if let Some((method_sig_id, return_type)) = resolve_invoke(scene, Some(base_type), &invoke) {
                if let ValueData::InstanceInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id) {
                    value_invoke.method_sig_id = method_sig_id;
                    value_invoke.temp_method_sig_id = None;
                }
                let name = scene
                    .registry
                    .method_sig_canonicalizer
                    .get(method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.method_name.clone())
                    .unwrap_or_else(|| invoke_name(scene, &invoke));
                let static_invoke = scene
                    .registry
                    .method_sig_canonicalizer
                    .get(method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.static_flag)
                    .unwrap_or(false);
                if let Some((class, _)) = resolve_class(scene, base_type) {
                    let base_is_class_name = matches!(scene.ir_arena.value(base), ValueData::Local(local) if local.name == class.get_name(&scene.registry));
                    if base_is_class_name && static_invoke {
                        *scene.ir_arena.value_mut(id) = ValueData::StaticInvokeExpr { invoke: invoke.clone() };
                    } else if let Some(field) = class.get_field_with_name(&mut scene.registry, &name) {
                        let field_type = field.get_type_id(&scene.registry);
                        if let Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) = scene.registry.type_canonicalizer.get(field_type) {
                            let field_ref = scene.ir_arena.add_value(ValueData::InstanceFieldRef {
                                base,
                                field: FieldRefData {
                                    field_sig_id: field.get_field_sig_id(),
                                    temp_field_sig_id: None,
                                    real_generic_type_ids: None,
                                    instantiated_type_id: Some(field_type),
                                },
                                dynamic: false,
                            });
                            let mut ptr_invoke = invoke.clone();
                            ptr_invoke.method_sig_id = method_sig_id;
                            ptr_invoke.temp_method_sig_id = temp_sig_id;
                            *scene.ir_arena.value_mut(id) = ValueData::PtrInvokeExpr { ptr: field_ref, invoke: ptr_invoke };
                            return invoke_return_type(&scene.registry, &invoke);
                        }
                    }
                }
                return_type
            } else {
                invoke_return_type(&scene.registry, &invoke)
            }
        }
        ValueData::PtrInvokeExpr { ptr, invoke } => {
            let ptr_type = infer_value(scene, ptr, visited);
            if let Some(method_sig_id) = function_method_sig_id(scene, ptr_type) {
                let formal_type = scene
                    .registry
                    .method_sig_canonicalizer
                    .get(method_sig_id.max(0) as usize)
                    .map(|signature| signature.method_sub_signature.return_type_id)
                    .unwrap_or_else(|| invoke_return_type(&scene.registry, &invoke));
                if let ValueData::PtrInvokeExpr { invoke: value_invoke, .. } = scene.ir_arena.value_mut(id) {
                    value_invoke.method_sig_id = method_sig_id;
                    value_invoke.temp_method_sig_id = None;
                }
                formal_type
            } else {
                invoke_return_type(&scene.registry, &invoke)
            }
        }
        ValueData::StaticInvokeExpr { invoke } => {
            if let Some((method_sig_id, return_type)) = resolve_invoke(scene, None, &invoke) {
                match scene.ir_arena.value_mut(id) {
                    ValueData::StaticInvokeExpr { invoke: value_invoke } => value_invoke.method_sig_id = method_sig_id,
                    ValueData::PtrInvokeExpr { invoke: value_invoke, .. } => value_invoke.method_sig_id = method_sig_id,
                    _ => {}
                }
                return_type
            } else {
                invoke_return_type(&scene.registry, &invoke)
            }
        }
        ValueData::NewExpr { class_type_id } => {
            if let Some((_, formal_id)) = resolve_class(scene, class_type_id) {
                if let ValueData::NewExpr { class_type_id: value_type_id } = scene.ir_arena.value_mut(id) {
                    *value_type_id = formal_id;
                }
                formal_id
            } else {
                class_type_id
            }
        }
        ValueData::NewArrayExpr { base_type_id, .. } => scene.registry.array_type_id(base_type_id, 1, None),
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
            let left = infer_value(scene, binop.op1, visited);
            let right = infer_value(scene, binop.op2, visited);
            if left == right && !is_unclear(left) { left } else { binop.type_id }
        }
        ValueData::CastExpr { type_id, .. } => type_id,
        ValueData::InstanceOfExpr { .. } => scene.registry.boolean_type_id(),
        ValueData::TypeOfExpr { .. } => scene.registry.string_type_id(),
        ValueData::UnopExpr { op, type_id, .. } => {
            let operand = infer_value(scene, op, visited);
            if is_unclear(type_id) { operand } else { type_id }
        }
        ValueData::PhiExpr { args, .. } => args.first().map(|&arg| infer_value(scene, arg, visited)).unwrap_or(0),
        ValueData::DeleteExpr { .. } | ValueData::AwaitExpr { .. } | ValueData::YieldExpr { .. } => 0,
        ValueData::GlobalRef { .. } => 0,
    }
}

fn unclear_reference_name(registry: &Registry, type_id: u32) -> Option<String> {
    match registry.type_canonicalizer.get(type_id)? {
        TypeData::UnclearReference { name, .. } => Some(name),
        _ => None,
    }
}

fn type_class_name(registry: &Registry, type_id: u32) -> Option<String> {
    match registry.type_canonicalizer.get(type_id)? {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => {
            if class_sig_id > 0 {
                registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone())
            } else {
                temp_sig_id
                    .and_then(|id| registry.temp_class_sig_canonicalizer.get(id as usize))
                    .map(|signature| signature.class_name.clone())
            }
        }
        TypeData::UnclearReference { name, .. } => Some(name.clone()),
        other => builtin_class_name(&other).map(str::to_string),
    }
}

fn find_member_across_named_classes(scene: &Scene, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    let registry = &scene.registry;
    let ids = if scene.class_name_index.is_empty() {
        None
    } else {
        Some(scene.class_ids_by_name(class_name).map(|ids| ids.as_slice()).unwrap_or(&[]))
    };
    if let Some(ids) = ids {
        for id in ids {
            let Some(class) = registry.class_sig_canonicalizer.get_model(id.get() as usize) else {
                continue;
            };
            let method = class.get_method_with_name(registry, method_name).or_else(|| class.get_static_method_with_name(registry, method_name));
            if let Some(signature) = method.and_then(|method| method.get_signature(registry).cloned()) {
                return Some(signature);
            }
        }
        return None;
    }
    for id in 0..registry.class_sig_canonicalizer.size() {
        let Some(class) = registry.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if class.get_signature(registry).class_name != class_name {
            continue;
        }
        let method = class.get_method_with_name(registry, method_name).or_else(|| class.get_static_method_with_name(registry, method_name));
        if let Some(signature) = method.and_then(|method| method.get_signature(registry).cloned()) {
            return Some(signature);
        }
    }
    None
}

fn resolve_class(scene: &mut Scene, type_id: u32) -> Option<(ArkClass, u32)> {
    let type_data = scene.registry.type_canonicalizer.get(type_id)?;
    let (class_sig_id, temp_sig_id, real_generic_type_ids) = match type_data {
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => (class_sig_id, temp_sig_id, real_generic_type_ids),
        TypeData::Union { type_ids, .. } => {
            for type_id in type_ids {
                if let Some(resolved) = resolve_class(scene, type_id) {
                    return Some(resolved);
                }
            }
            return None;
        }
        other => {
            let name = builtin_class_name(&other)?;
            if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, name) {
                if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                    let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
                    let formal_id = scene.registry.class_type_id(&signature, None);
                    return Some((class, formal_id));
                }
            }
            let class = find_class_by_name(scene, name)?;
            let signature = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
            let formal_id = scene.registry.class_type_id(&signature, None);
            return Some((class, formal_id));
        }
    };
    let signature = if class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)?
    } else {
        scene.registry.temp_class_sig_canonicalizer.get(temp_sig_id? as usize)?
    };
    let class = if class_sig_id > 0 {
        scene.registry.class_sig_canonicalizer.get_model(class_sig_id as usize)?.clone()
    } else {
        find_class_by_signature(scene, &signature)?
    };
    let formal_signature = if class_sig_id > 0 { signature } else { class.get_signature(&scene.registry).clone() };
    let formal_id = scene.registry.class_type_id(&formal_signature, real_generic_type_ids);
    Some((class, formal_id))
}

fn builtin_class_name(type_data: &TypeData) -> Option<&'static str> {
    match type_data {
        TypeData::Number => Some("Number"),
        TypeData::String => Some("String"),
        TypeData::Boolean => Some("Boolean"),
        TypeData::BigInt => Some("BigInt"),
        TypeData::Array { .. } => Some("Array"),
        TypeData::Any | TypeData::Unknown => Some("Object"),
        TypeData::Literal { literal } => match literal {
            crate::base::r#type::LiteralValue::Str(_) => Some("String"),
            crate::base::r#type::LiteralValue::Number(_) => Some("Number"),
            crate::base::r#type::LiteralValue::Bool(_) => Some("Boolean"),
        },
        _ => None,
    }
}

fn find_qualified_class(scene: &Scene, name: &str) -> Option<ArkClass> {
    let (namespace_name, class_name) = name.rsplit_once('.')?;
    let namespace_names: Vec<&str> = namespace_name.split('.').collect();
    for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if namespace.get_name(&scene.registry) != *namespace_names.last().unwrap_or(&"") {
            continue;
        }
        for class in namespace.get_classes(&scene.registry) {
            if class.get_name(&scene.registry) == class_name {
                return Some(class);
            }
        }
    }
    None
}

fn find_class_by_name(scene: &Scene, name: &str) -> Option<ArkClass> {
    if let Some(ids) = scene.class_ids_by_name(name) {
        return ids.iter().find_map(|id| scene.registry.class_sig_canonicalizer.get_model(id.get() as usize).cloned());
    }
    if !scene.class_name_index.is_empty() {
        return None;
    }
    let size = scene.registry.class_sig_canonicalizer.size();
    (0..size).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        if class.get_signature(&scene.registry).class_name == name { Some(class.clone()) } else { None }
    })
}

fn find_class_by_signature(scene: &Scene, signature: &crate::model::ark_signature::ClassSignature) -> Option<ArkClass> {
    if scene.class_name_index.is_empty() {
        return find_class_by_signature_scan(scene, signature);
    }
    let prefix = format!("{}{}", signature.class_name, crate::common::consts::ANONYMOUS_CLASS_DELIMITER);
    for (name, id) in &scene.anonymous_class_names {
        if name.starts_with(&prefix) {
            return scene.registry.class_sig_canonicalizer.get_model(id.get() as usize).cloned();
        }
    }
    let ids = scene.class_ids_by_name(&signature.class_name)?;
    ids.iter().find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id.get() as usize)?;
        if signature.declaring_file_sig_id > 0 && class.get_declaring_file_id() != signature.declaring_file_sig_id {
            return None;
        }
        Some(class.clone())
    })
}

fn find_class_by_signature_scan(scene: &Scene, signature: &crate::model::ark_signature::ClassSignature) -> Option<ArkClass> {
    let size = scene.registry.class_sig_canonicalizer.size();
    let prefix = format!("{}{}", signature.class_name, crate::common::consts::ANONYMOUS_CLASS_DELIMITER);
    let nested = (0..size).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        if class.get_name(&scene.registry).starts_with(&prefix) { Some(class.clone()) } else { None }
    });
    if nested.is_some() {
        return nested;
    }
    (0..size).find_map(|id| {
        let class = scene.registry.class_sig_canonicalizer.get_model(id)?;
        if class.get_name(&scene.registry) != signature.class_name {
            return None;
        }
        if signature.declaring_file_sig_id > 0 && class.get_declaring_file_id() != signature.declaring_file_sig_id {
            return None;
        }
        Some(class.clone())
    })
}

fn field_type(reg: &Registry, field: &FieldRefData) -> u32 {
    if field.field_sig_id >= 0 {
        if let Some(signature) = reg.field_sig_canonicalizer.get(field.field_sig_id as usize) {
            if signature.is_unclear() {
                return 0;
            }
            return signature.type_id;
        }
    }
    if let Some(temp_id) = field.temp_field_sig_id {
        if let Some(signature) = reg.temp_field_sig_canonicalizer.get(temp_id as usize) {
            if signature.is_unclear() {
                return 0;
            }
            return signature.type_id;
        }
    }
    0
}

fn field_lookup_in_class(scene: &mut Scene, class: &ArkClass, name: &str) -> Option<(i32, u32)> {
    if let Some(resolved) = class.get_field_with_name(&mut scene.registry, name) {
        return Some((resolved.get_field_sig_id(), resolved.get_type_id(&scene.registry)));
    }
    let mut super_class = crate::model::builder::ark_method_builder::resolve_super_class(&scene.registry, class);
    while let Some(parent) = super_class {
        if let Some(resolved) = parent.get_field_with_name(&mut scene.registry, name) {
            return Some((resolved.get_field_sig_id(), resolved.get_type_id(&scene.registry)));
        }
        super_class = crate::model::builder::ark_method_builder::resolve_super_class(&scene.registry, &parent);
    }
    None
}

fn field_candidate_score(type_id: u32, any_type_id: u32) -> u8 {
    if is_unclear(type_id) {
        2
    } else if type_id == any_type_id {
        1
    } else {
        0
    }
}

fn instantiate_field_type(scene: &mut Scene, member_type: u32, field_sig_id: i32, field_type: u32) -> u32 {
    let Some(TypeData::Class {
        class_sig_id,
        real_generic_type_ids: Some(args),
        ..
    }) = scene.registry.type_canonicalizer.get(member_type)
    else {
        return field_type;
    };
    let Some(field_sig) = scene.registry.field_sig_canonicalizer.get(field_sig_id.max(0) as usize) else {
        return field_type;
    };
    if field_sig.declaring_class_sig_id != Some(class_sig_id) {
        return field_type;
    }
    let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize).cloned() else {
        return field_type;
    };
    let mut map = std::collections::HashMap::new();
    for (index, generic_id) in class.generic_type_ids.clone().unwrap_or_default().iter().enumerate() {
        let Some(TypeData::Generic { name, default_type_id, .. }) = scene.registry.type_canonicalizer.get(*generic_id) else {
            continue;
        };
        let arg = args.get(index).copied().or(default_type_id).unwrap_or_else(|| scene.registry.unknown_type_id());
        map.insert(name.clone(), arg);
    }
    if map.is_empty() { field_type } else { substitute_type(scene, &map, field_type) }
}

fn resolve_instance_field(scene: &mut Scene, base_type: u32, field: &FieldRefData, dynamic: bool) -> Option<(i32, u32)> {
    let name = if field.field_sig_id >= 0 {
        scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize)?.field_name.clone()
    } else {
        scene.registry.temp_field_sig_canonicalizer.get(field.temp_field_sig_id? as usize)?.field_name.clone()
    };
    let (member_types, current_member): (Vec<u32>, Option<u32>) = match scene.registry.type_canonicalizer.get(base_type) {
        Some(TypeData::Union { type_ids, curr_type_id }) => (type_ids, Some(curr_type_id)),
        _ => (vec![base_type], None),
    };
    if let Some(current_member) = current_member.filter(|id| *id > 0) {
        if member_types.contains(&current_member) {
            if let Some((class, _)) = resolve_class(scene, current_member) {
                if let Some((field_sig_id, raw_type)) = field_lookup_in_class(scene, &class, &name) {
                    let type_id = instantiate_field_type(scene, current_member, field_sig_id, raw_type);
                    return Some((field_sig_id, type_id));
                }
            }
        }
    }
    let any_type_id = scene.registry.any_type_id();
    let mut best: Option<(u8, i32, u32)> = None;
    let mut primary_class: Option<ArkClass> = None;
    for member in member_types {
        let Some((class, _)) = resolve_class(scene, member) else {
            continue;
        };
        if primary_class.is_none() {
            primary_class = Some(class.clone());
        }
        let Some((field_sig_id, raw_type)) = field_lookup_in_class(scene, &class, &name) else {
            continue;
        };
        let type_id = instantiate_field_type(scene, member, field_sig_id, raw_type);
        let score = field_candidate_score(type_id, any_type_id);
        if best.as_ref().map(|(best_score, _, _)| score < *best_score).unwrap_or(true) {
            best = Some((score, field_sig_id, type_id));
            if score == 0 {
                break;
            }
        }
    }
    if let Some((_, field_sig_id, type_id)) = best {
        return Some((field_sig_id, type_id));
    }
    let class = primary_class?;
    let class_name = class.get_name(&scene.registry);
    if dynamic && class_name.starts_with(crate::common::consts::ANONYMOUS_CLASS_PREFIX)
        || (dynamic && (class.get_category() == crate::model::ark_class::class_category::OBJECT || class.get_category() == crate::model::ark_class::class_category::TYPE_LITERAL))
    {
        let signature = crate::model::ark_signature::FieldSignature::new_class(
            &name,
            class.get_class_sig_id(),
            scene.registry.unknown_type_id(),
            false,
            class.get_declaring_namespace_sig_id().map(|_| 0),
        );
        let mut model = crate::model::ark_field::ArkField::new(class.get_class_sig_id());
        model.set_signature(&mut scene.registry, &signature);
        return Some((model.get_field_sig_id(), model.get_type_id(&scene.registry)));
    }
    if let Some(constructor) = builtin_constructor_class(scene, &class_name) {
        if let Some(resolved) = constructor
            .get_static_field_with_name(&mut scene.registry, &name)
            .or_else(|| constructor.get_field_with_name(&mut scene.registry, &name))
        {
            return Some((resolved.get_field_sig_id(), resolved.get_type_id(&scene.registry)));
        }
    }
    if class.get_declaring_file_id() > 0 {
        let is_sdk = scene
            .registry
            .file_sig_canonicalizer
            .get_model(class.get_declaring_file_id() as usize)
            .map(|file| !file.is_project_file())
            .unwrap_or(false);
        if is_sdk {
            let candidate_ids: Vec<crate::base::ids::ClassId> = scene
                .class_ids_by_name(&class_name)
                .cloned()
                .unwrap_or_else(|| (0..scene.registry.class_sig_canonicalizer.size() as i32).map(crate::base::ids::ClassId::new).collect());
            for id in candidate_ids {
                let Some(candidate) = scene.registry.class_sig_canonicalizer.get_model(id.get().max(0) as usize).cloned() else {
                    continue;
                };
                if candidate.get_class_sig_id() == class.get_class_sig_id() || candidate.get_name(&scene.registry) != class_name {
                    continue;
                }
                if let Some(resolved) = candidate.get_field_with_name(&mut scene.registry, &name) {
                    return Some((resolved.get_field_sig_id(), resolved.get_type_id(&scene.registry)));
                }
            }
        }
    }
    None
}

fn builtin_constructor_class(scene: &Scene, class_name: &str) -> Option<ArkClass> {
    let constructor_name = format!("{class_name}Constructor");
    let SdkGlobal::Class(class_id) = crate::sdk::get_sdk_global(&scene.registry, &constructor_name)? else {
        return None;
    };
    scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned()
}

fn resolve_builtin_constructor_method(scene: &mut Scene, class_name: &str, method_name: &str) -> Option<(i32, u32)> {
    let class = builtin_constructor_class(scene, class_name)?;
    let method = class.get_static_method_with_name(&scene.registry, method_name)?;
    if !method.is_static() {
        return None;
    }
    let mut signature = method.get_signature(&scene.registry)?.clone();
    let return_type = signature.method_sub_signature.return_type_id;
    signature.declaring_class_sig_id = class.get_class_sig_id();
    signature.declaring_class_temp_sig_id = None;
    let (signature_id, _) = scene.registry.route_method_signature(&signature);
    Some((signature_id, return_type))
}

fn class_generic_names(scene: &Scene, class_sig_id: i32) -> Vec<String> {
    if class_sig_id < 0 {
        return Vec::new();
    }
    let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_sig_id as usize) else {
        return Vec::new();
    };
    class
        .generic_type_ids
        .as_ref()
        .map(|ids| {
            ids.iter()
                .filter_map(|id| match scene.registry.type_canonicalizer.get(*id) {
                    Some(TypeData::Generic { name, .. }) => Some(name.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn receiver_generic_args(scene: &mut Scene, base_type: u32) -> Vec<u32> {
    match scene.registry.type_canonicalizer.get(base_type) {
        Some(TypeData::Array { base_type_id, dimension, .. }) => {
            let element = if dimension > 1 {
                scene.registry.array_type_id(base_type_id, dimension - 1, None)
            } else {
                base_type_id
            };
            vec![element]
        }
        Some(TypeData::Class {
            real_generic_type_ids: Some(args), ..
        }) => args,
        _ => Vec::new(),
    }
}

fn substitute_type(scene: &mut Scene, map: &std::collections::HashMap<String, u32>, type_id: u32) -> u32 {
    match scene.registry.type_canonicalizer.get(type_id) {
        Some(TypeData::Generic { name, .. }) => map.get(&name).copied().unwrap_or(type_id),
        Some(TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        }) => {
            let base = substitute_type(scene, map, base_type_id);
            if base == base_type_id {
                type_id
            } else {
                scene.registry.array_type_id(base, dimension, readonly_flag)
            }
        }
        Some(TypeData::Union { type_ids, curr_type_id }) => {
            let substituted: Vec<u32> = type_ids.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == type_ids {
                type_id
            } else {
                scene.registry.union_type_id(&substituted, curr_type_id)
            }
        }
        Some(TypeData::Intersection { type_ids }) => {
            let substituted: Vec<u32> = type_ids.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == type_ids { type_id } else { scene.registry.intersection_type_id(&substituted) }
        }
        Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids: Some(args),
            ..
        }) => {
            let substituted: Vec<u32> = args.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == args {
                return type_id;
            }
            if class_sig_id > 0 {
                if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize) {
                    return scene.registry.class_type_id(&signature, Some(substituted));
                }
            }
            if let Some(temp) = temp_sig_id {
                if let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp as usize) {
                    return scene.registry.class_type_id(&signature, Some(substituted));
                }
            }
            type_id
        }
        Some(TypeData::UnclearReference {
            name,
            real_generic_type_ids: Some(args),
        }) => {
            let substituted: Vec<u32> = args.iter().map(|id| substitute_type(scene, map, *id)).collect();
            if substituted == args {
                return type_id;
            }
            if let Some(class) = find_class_by_name(scene, &name) {
                if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) {
                    return scene.registry.class_type_id(&signature, Some(substituted));
                }
            }
            if let Some(alias_id) = scene.type_alias_id(&name) {
                if let Some(TypeData::AliasType { original_type_id, .. }) = scene.registry.type_canonicalizer.get(alias_id.get()) {
                    return substitute_type(scene, map, original_type_id);
                }
            }
            scene.registry.unclear_reference_type_id(&name, Some(substituted))
        }
        Some(TypeData::AliasType { original_type_id, .. }) => {
            let substituted = substitute_type(scene, map, original_type_id);
            if substituted == original_type_id { type_id } else { substituted }
        }
        _ => type_id,
    }
}

fn specialize_return_type(scene: &mut Scene, base_type: u32, method_sig_id: i32, return_type: u32) -> u32 {
    if method_sig_id < 0 {
        return return_type;
    }
    let Some(signature) = scene.registry.method_sig_canonicalizer.get(method_sig_id as usize) else {
        return return_type;
    };
    let names = class_generic_names(scene, signature.declaring_class_sig_id);
    if names.is_empty() {
        return return_type;
    }
    let Some(class) = scene.registry.class_sig_canonicalizer.get_model(signature.declaring_class_sig_id.max(0) as usize).cloned() else {
        return return_type;
    };
    let args = receiver_generic_args(scene, base_type);
    if args.is_empty() {
        return return_type;
    }
    let mut map = std::collections::HashMap::new();
    for (index, name) in names.iter().enumerate() {
        let arg = args.get(index).copied().unwrap_or_else(|| {
            let default = class
                .generic_type_ids
                .as_ref()
                .and_then(|ids| ids.get(index).copied())
                .and_then(|id| match scene.registry.type_canonicalizer.get(id) {
                    Some(TypeData::Generic { default_type_id, .. }) => default_type_id,
                    _ => None,
                });
            default.unwrap_or_else(|| scene.registry.unknown_type_id())
        });
        map.insert(name.clone(), arg);
    }
    substitute_type(scene, &map, return_type)
}

fn resolve_invoke(scene: &mut Scene, base_type: Option<u32>, invoke: &InvokeExprData) -> Option<(i32, u32)> {
    let (sig_id, return_type) = resolve_invoke_raw(scene, base_type, invoke)?;
    let specialized = match base_type.filter(|type_id| !is_unclear(*type_id)) {
        Some(base) => specialize_return_type(scene, base, sig_id, return_type),
        None => return_type,
    };
    Some((sig_id, specialized))
}

fn resolve_invoke_raw(scene: &mut Scene, base_type: Option<u32>, invoke: &InvokeExprData) -> Option<(i32, u32)> {
    let signature = if invoke.method_sig_id >= 0 {
        scene.registry.method_sig_canonicalizer.get(invoke.method_sig_id as usize)
    } else if let Some(temp_id) = invoke.temp_method_sig_id {
        scene.registry.temp_method_sig_canonicalizer.get(temp_id as usize)
    } else {
        None
    };
    let name = signature
        .as_ref()
        .map(|signature| signature.method_sub_signature.method_name.clone())
        .or_else(|| invoke.method_name.clone())?;
    let return_type_id = signature.as_ref().map(|signature| signature.method_sub_signature.return_type_id).unwrap_or(0);
    if name == "constructor" && signature.as_ref().map(|signature| signature.declaring_class_sig_id > 0).unwrap_or(false) {
        return Some((invoke.method_sig_id, return_type_id));
    }
    if let Some(base_type) = base_type.filter(|type_id| !is_unclear(*type_id)) {
        let is_function_like = matches!(scene.registry.type_canonicalizer.get(base_type), Some(TypeData::Function { .. }) | Some(TypeData::Closure { .. }));
        if is_function_like {
            if let Some(SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(&scene.registry, "Function") {
                if let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                    if let Some(signature) = class.get_method_with_name(&scene.registry, &name).and_then(|method| method.get_signature(&scene.registry).cloned()) {
                        let (sig_id, _) = scene.registry.route_method_signature(&signature);
                        return Some((sig_id, signature.method_sub_signature.return_type_id));
                    }
                }
            }
        }
        if let Some((class, _)) = resolve_class(scene, base_type) {
            if let Some(method) = class.get_method_with_name(&scene.registry, &name) {
                if let (Some(method_sig_id), Some(signature)) = (method.get_method_sig_id(), method.get_signature(&scene.registry)) {
                    if signature.declaring_class_sig_id == class.get_class_sig_id() && signature.declaring_class_temp_sig_id.is_none() {
                        return Some((method_sig_id as i32, signature.method_sub_signature.return_type_id));
                    }
                }
                if let Some(signature) = method.get_signature(&scene.registry).cloned() {
                    let method_return_type = signature.method_sub_signature.return_type_id;
                    let mut formal = signature;
                    formal.declaring_class_sig_id = class.get_class_sig_id();
                    formal.declaring_class_temp_sig_id = None;
                    let (sig_id, _) = scene.registry.route_method_signature(&formal);
                    return Some((sig_id, method_return_type));
                }
            }
            let mut parent = crate::model::builder::ark_method_builder::resolve_super_class(&scene.registry, &class);
            while let Some(current) = parent {
                if let Some(method) = current.get_method_with_name(&scene.registry, &name) {
                    if let Some(signature) = method.get_signature(&scene.registry).cloned() {
                        let return_type = signature.method_sub_signature.return_type_id;
                        let mut formal = signature;
                        formal.declaring_class_sig_id = current.get_class_sig_id();
                        formal.declaring_class_temp_sig_id = None;
                        let (sig_id, _) = scene.registry.route_method_signature(&formal);
                        return Some((sig_id, return_type));
                    }
                }
                parent = crate::model::builder::ark_method_builder::resolve_super_class(&scene.registry, &current);
            }
            if let Some((sig_id, return_type)) = find_method_signature(scene, &class.get_name(&scene.registry), &name) {
                return Some((sig_id, return_type));
            }
        }
    }
    if name == "construct-signature" {
        return Some((invoke.method_sig_id, return_type_id));
    }
    if let Some(signature) = signature.as_ref() {
        let declaring_name = signature
            .declaring_class_sig_id
            .checked_sub(0)
            .filter(|id| *id >= 0)
            .and_then(|id| scene.registry.class_sig_canonicalizer.get(id as usize))
            .map(|class| class.class_name.clone())
            .or_else(|| {
                signature
                    .declaring_class_temp_sig_id
                    .and_then(|id| scene.registry.temp_class_sig_canonicalizer.get(id as usize))
                    .map(|class| class.class_name.clone())
            });
        if let Some(declaring_name) = declaring_name {
            if let Some(resolved) = resolve_builtin_constructor_method(scene, &declaring_name, &name) {
                return Some(resolved);
            }
        }
    }
    if let Some(method) = find_method_by_name(scene, &name) {
        if method.get_signature(&scene.registry).is_some() {
            if let Some(sig_id) = method.get_method_sig_id() {
                return Some((sig_id as i32, return_type_id));
            }
        }
    }
    if name == "toString" {
        let object_sig = crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_OBJECT);
        let (class_sig_id, temp_class_id) = scene.registry.route_class_signature(&object_sig);
        let sub = crate::model::ark_signature::MethodSubSignature::new("toString", Vec::new(), scene.registry.string_type_id(), false);
        let method_sig = crate::model::ark_signature::MethodSignature::new(class_sig_id, sub, temp_class_id);
        let (sig_id, _) = scene.registry.route_method_signature(&method_sig);
        return Some((sig_id, scene.registry.string_type_id()));
    }
    Some((invoke.method_sig_id, return_type_id))
}

fn field_name_for_ref(scene: &Scene, field: &FieldRefData) -> String {
    if field.field_sig_id >= 0 {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize) {
            return signature.field_name.clone();
        }
    }
    field
        .temp_field_sig_id
        .and_then(|id| scene.registry.temp_field_sig_canonicalizer.get(id as usize))
        .map(|signature| signature.field_name.clone())
        .unwrap_or_default()
}

fn invoke_name(scene: &Scene, invoke: &InvokeExprData) -> String {
    if let Some(signature) = scene.registry.method_sig_canonicalizer.get(invoke.method_sig_id.max(0) as usize) {
        return signature.method_sub_signature.method_name.clone();
    }
    invoke
        .temp_method_sig_id
        .and_then(|id| scene.registry.temp_method_sig_canonicalizer.get(id as usize))
        .map(|signature| signature.method_sub_signature.method_name.clone())
        .unwrap_or_default()
}

fn find_method_signature(scene: &Scene, class_name: &str, method_name: &str) -> Option<(i32, u32)> {
    let ids: Vec<crate::base::ids::MethodId> = match scene.method_ids_by_name(method_name) {
        Some(ids) => ids.clone(),
        None => (0..scene.registry.method_sig_canonicalizer.size() as u32).map(crate::base::ids::MethodId::new).collect(),
    };
    for id in ids {
        let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(id.get() as usize) else {
            continue;
        };
        if signature.method_sub_signature.method_name != method_name {
            continue;
        }
        let class_sig_id = signature.declaring_class_sig_id;
        if class_sig_id < 0 {
            continue;
        }
        let Some(class_sig) = scene.registry.class_sig_canonicalizer.get_ref(class_sig_id as usize) else {
            continue;
        };
        if class_sig.class_name == class_name {
            return Some((id.get() as i32, signature.method_sub_signature.return_type_id));
        }
    }
    None
}

fn find_method_by_name(scene: &Scene, name: &str) -> Option<ArkMethod> {
    let ids: Vec<crate::base::ids::MethodId> = scene.method_ids_by_name(name).cloned().unwrap_or_default();
    let mut found = None;
    for id in ids {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id.get() as usize) else {
            continue;
        };
        let declaring_file = scene
            .registry
            .class_sig_canonicalizer
            .get_ref(method.get_declaring_class_id().max(0) as usize)
            .map(|class| class.declaring_file_sig_id)
            .unwrap_or(-1);
        let is_project = declaring_file >= 0 && scene.registry.file_sig_canonicalizer.get_model(declaring_file as usize).map(|file| file.project_file).unwrap_or(false);
        if !is_project {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(method.clone());
    }
    found
}

fn invoke_return_type(reg: &Registry, invoke: &InvokeExprData) -> u32 {
    if invoke.method_sig_id >= 0 {
        if let Some(signature) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            return signature.method_sub_signature.return_type_id;
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(signature) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return signature.method_sub_signature.return_type_id;
        }
    }
    0
}

fn element_type(scene: &mut Scene, type_id: u32) -> u32 {
    if let Some(TypeData::Array { base_type_id, .. }) = scene.registry.type_canonicalizer.get(type_id) {
        base_type_id
    } else {
        0
    }
}

fn set_field_type(scene: &mut Scene, field: &FieldRefData, type_id: u32) {
    if field.field_sig_id >= 0 {
        let current = scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize).map(|signature| signature.type_id);
        if let Some(current) = current {
            if !is_unknown_type(scene, current) {
                return;
            }
        }
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field.field_sig_id as usize) {
            signature.type_id = type_id;
        }
    }
}

fn set_field_type_by_id(scene: &mut Scene, field_sig_id: i32, type_id: u32) {
    if field_sig_id < 0 {
        return;
    }
    if let Some(signature) = scene.registry.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
        if is_unclear(signature.type_id) {
            signature.type_id = type_id;
        }
    }
}

fn set_method_return_type(scene: &mut Scene, method: &ArkMethod, type_id: u32) {
    if is_unclear(type_id) {
        return;
    }
    let Some(signature_id) = method.get_method_sig_id() else {
        return;
    };
    let generic_names: Vec<String> = method
        .get_generic_type_ids()
        .unwrap_or(&[])
        .iter()
        .filter_map(|id| match scene.registry.type_canonicalizer.get(*id) {
            Some(TypeData::Generic { name, .. }) => Some(name.clone()),
            _ => None,
        })
        .collect();
    if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(signature_id as usize) {
        let return_type_id = signature.method_sub_signature.return_type_id;
        let generic_return = match scene.registry.type_canonicalizer.get(return_type_id) {
            Some(TypeData::UnclearReference { name, .. }) => generic_names.iter().any(|candidate| candidate == name.as_str()),
            Some(TypeData::Generic { .. }) => true,
            _ => false,
        };
        if is_unclear(return_type_id) && !generic_return {
            signature.method_sub_signature.return_type_id = type_id;
        }
    }
}
