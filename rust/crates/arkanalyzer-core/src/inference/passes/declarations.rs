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

use super::super::lookup::find_class_by_name;
use super::super::types::resolve::find_class_in_file;
use super::super::types::resolve::find_imported_class;
use super::super::types::resolve::resolve_unclear_type;
use super::super::types::resolve::resolve_unclear_type_in_file;
use super::super::types::resolve::type_has_unclear_parts;
use super::super::values::method::collect_class_ids;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::inference::scratch::INFERRED_PARAM_SIGS;
use crate::registry::SdkGlobal;
use crate::scene::Scene;

/// TS's `TypeInference.getEnumValueType`: an enum member field's signature type is an
/// `EnumValueType` pointing back at that field. The builder leaves it at the initializer
/// type (usually NumberType); upgrade all enum-member fields before inference runs.
pub(in crate::inference) fn resolve_enum_member_field_types(scene: &mut Scene) {
    let mut class_ids: Vec<i32> = Vec::new();
    for file in scene.project_file_refs() {
        collect_class_ids(file, &scene.registry, &mut class_ids);
    }
    for class_id in class_ids {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize) else {
            continue;
        };
        if class.get_category() != crate::model::ark_class::class_category::ENUM {
            continue;
        }
        let fields = class.get_fields(&scene.registry);
        for field in fields {
            if field.get_category() != crate::model::ark_field::field_category::ENUM_MEMBER {
                continue;
            }
            let field_sig_id = field.get_field_sig_id();
            if field_sig_id < 0 {
                continue;
            }
            let current_type = match scene.registry.field_sig_canonicalizer.get_ref(field_sig_id as usize) {
                Some(sig) => sig.type_id,
                None => continue,
            };
            if matches!(scene.registry.type_canonicalizer.get_ref(current_type), Some(TypeData::EnumValue { .. })) {
                continue;
            }
            scene.registry.enum_field_declared_types.insert(field_sig_id, current_type);
            let enum_type = scene.registry.enum_value_type_id(field_sig_id, None);
            if let Some(sig) = scene.registry.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
                sig.type_id = enum_type;
            }
        }
    }
}

pub(in crate::inference) fn resolve_enum_member_locals(scene: &mut Scene) {
    // Bare enum-member identifiers inside the enum's own initializer (`Read = 1 << 1`,
    // `METHOD_DONE = BUILD_INIT | CLASS_DONE`) are created as Unknown locals that are not
    // registered in the method's locals map. TS resolves them to the enum member's
    // EnumValueType; key the project enum members by name and upgrade matching Unknown
    // locals.
    let mut field_id_by_name: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
    let class_count = scene.registry.class_sig_canonicalizer.size() as i32;
    for class_id in 0..class_count {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned() else {
            continue;
        };
        if class.get_category() != crate::model::ark_class::class_category::ENUM {
            continue;
        }
        let is_project = scene
            .registry
            .file_sig_canonicalizer
            .get_model(class.declaring_file_id.max(0) as usize)
            .map(|file| file.is_project_file())
            .unwrap_or(false);
        if !is_project {
            continue;
        }
        for field in class.get_fields(&scene.registry) {
            if field.is_static() {
                field_id_by_name.entry(field.get_name(&scene.registry)).or_insert(field.get_field_sig_id());
            }
        }
    }
    if field_id_by_name.is_empty() {
        return;
    }
    let mut pending: Vec<(u32, i32)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::Local(local) = value else {
            continue;
        };
        if local.type_id != 0 {
            continue;
        }
        let name = crate::base::ir::local_str(&scene.ir_arena.strings, local);
        if let Some(&field_sig_id) = field_id_by_name.get(name) {
            pending.push((index as u32, field_sig_id));
        }
    }
    for (value_id, field_sig_id) in pending {
        let type_id = scene.registry.enum_value_type_id(field_sig_id, None);
        if let Some(ValueData::Local(local)) = scene.ir_arena.values.get_mut(value_id as usize) {
            local.type_id = type_id;
        }
    }
}

fn new_expr_alias_targets(scene: &Scene) -> std::collections::HashMap<String, String> {
    let mut aliases: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for file in scene.project_file_refs() {
        for info in file.export_infos.values() {
            let Some(origin) = info.get_name_before_as() else {
                continue;
            };
            if origin != info.get_export_clause_name() && origin != crate::base::names::source::DEFAULT {
                aliases.insert(info.get_export_clause_name().to_string(), origin.to_string());
            }
        }
    }
    aliases
}

fn alias_new_expr_targets<I: Iterator<Item = usize>>(scene: &mut Scene, aliases: &std::collections::HashMap<String, String>, indices: I) -> Vec<(usize, u32)> {
    let mut targets: Vec<(usize, u32)> = Vec::new();
    for index in indices {
        let ValueData::NewExpr { class_type_id } = &scene.ir_arena.values[index] else {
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
    targets
}

fn apply_alias_new_expr_targets(scene: &mut Scene, targets: Vec<(usize, u32)>) {
    for (index, type_id) in targets {
        if let ValueData::NewExpr { class_type_id } = &mut scene.ir_arena.values[index] {
            *class_type_id = type_id;
        }
    }
}

pub(crate) fn resolve_alias_new_exprs(scene: &mut Scene) {
    let aliases = new_expr_alias_targets(scene);
    if aliases.is_empty() {
        return;
    }
    let targets = alias_new_expr_targets(scene, &aliases, 0..scene.ir_arena.values.len());
    apply_alias_new_expr_targets(scene, targets);
}

pub(crate) fn resolve_alias_new_exprs_streaming(scene: &mut Scene, indices: &mut Vec<usize>, value_scan_from: usize) {
    let end = scene.ir_arena.values.len();
    for (index, value) in scene.ir_arena.values.iter().enumerate().skip(value_scan_from.min(end)) {
        if matches!(value, ValueData::NewExpr { .. }) {
            indices.push(index);
        }
    }
    let aliases = new_expr_alias_targets(scene);
    if aliases.is_empty() {
        return;
    }
    let targets = alias_new_expr_targets(scene, &aliases, indices.iter().copied());
    apply_alias_new_expr_targets(scene, targets);
}

/// Map each value referenced by a method-body statement to the declaring file of its
/// enclosing method. Constructor invokes are resolved by name after the build; TS resolves
/// them through the enclosing class's scope, so an unimported class from another file must
/// not be picked up just because a same-named class exists somewhere in the project.
fn constructor_scope_files_from(scene: &Scene, candidates: &std::collections::HashSet<ValueId>, method_scan_from: usize) -> std::collections::HashMap<u32, i32> {
    let mut files = std::collections::HashMap::new();
    for id in method_scan_from..scene.registry.method_sig_canonicalizer.size() {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let Some(body) = method.get_body() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        let Some(file_id) = scene
            .registry
            .method_sig_canonicalizer
            .get_ref(id)
            .and_then(|signature| scene.registry.class_sig_canonicalizer.get_ref(signature.declaring_class_sig_id.max(0) as usize))
            .map(|class| class.declaring_file_sig_id)
        else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        for stmt_id in cfg.iter_stmts() {
            let Some(stmt) = scene.ir_arena.stmts.get(stmt_id.get() as usize) else {
                continue;
            };
            record_stmt_scope_values(stmt, candidates, &mut files, file_id);
        }
    }
    files
}

fn record_stmt_scope_values(stmt: &crate::base::ir::Stmt, candidates: &std::collections::HashSet<ValueId>, files: &mut std::collections::HashMap<u32, i32>, file_id: i32) {
    match &stmt.kind {
        StmtKind::Assign { left, right } => {
            for value_id in [*left, *right].into_iter().filter(|value_id| candidates.contains(value_id)) {
                files.entry(value_id.into()).or_insert(file_id);
            }
        }
        StmtKind::Invoke { invoke_expr } | StmtKind::If { condition_expr: invoke_expr } | StmtKind::Return { op: invoke_expr } | StmtKind::Throw { op: invoke_expr }
            if candidates.contains(invoke_expr) =>
        {
            files.entry((*invoke_expr).into()).or_insert(file_id);
        }
        _ => {}
    }
}

fn constructor_alias_targets(scene: &Scene) -> std::collections::HashMap<String, String> {
    let mut alias_targets: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for file in scene.project_file_refs() {
        for info in file.export_infos.values() {
            let Some(origin) = info.get_name_before_as() else {
                continue;
            };
            if origin != info.get_export_clause_name() {
                alias_targets.insert(info.get_export_clause_name().to_string(), origin.to_string());
            }
        }
    }
    alias_targets
}

fn unclear_constructor_name(scene: &Scene, index: usize) -> Option<String> {
    let ValueData::InstanceInvokeExpr { invoke, .. } = &scene.ir_arena.values[index] else {
        return None;
    };
    let signature = match invoke.signature.clone() {
        Some(signature) => signature,
        None => {
            let id = invoke.method_sig_id.max(0) as usize;
            let signature = scene.registry.method_sig_canonicalizer.get(id)?;
            SharedMethodSignature::new(signature)
        }
    };
    if signature.method_sub_signature.method_name != "constructor" {
        return None;
    }
    let unclear = match scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id.max(0) as usize) {
        Some(class) => class.declaring_file_sig_id <= 0,
        None => true,
    };
    if !unclear {
        return None;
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
    if name.is_empty() || name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
        return None;
    }
    Some(name)
}

fn resolve_unclear_constructor(scene: &mut Scene, index: usize, name: &str, scope_file: Option<i32>, alias_targets: &std::collections::HashMap<String, String>) -> bool {
    // Qualified names keep the historical global lookup (namespace members are resolved
    // through their namespace); unqualified names must be reachable from the call site.
    let in_scope = |class_name: &str| -> bool {
        match scope_file {
            Some(file_id) if !class_name.contains('.') => {
                find_class_in_file(scene, file_id, class_name).is_some()
                    || find_imported_class(scene, file_id, class_name).is_some()
                    || matches!(crate::sdk::get_sdk_global(&scene.registry, class_name), Some(SdkGlobal::Class(_)))
            }
            _ => true,
        }
    };
    let resolved_name = if in_scope(name) {
        name.to_string()
    } else if let Some(origin) = alias_targets.get(name) {
        if in_scope(origin) {
            origin.clone()
        } else {
            return false;
        }
    } else {
        return false;
    };
    let class = match scope_file {
        Some(file_id) if !resolved_name.contains('.') => find_class_in_file(scene, file_id, &resolved_name)
            .or_else(|| find_imported_class(scene, file_id, &resolved_name))
            .or_else(|| match crate::sdk::get_sdk_global(&scene.registry, &resolved_name) {
                Some(SdkGlobal::Class(class_id)) => scene.registry.class_sig_canonicalizer.get_model(class_id as usize).cloned(),
                _ => None,
            }),
        _ => find_class_by_name(scene, &resolved_name),
    };
    let Some(class) = class else {
        return false;
    };
    let Some(class_sig) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) else {
        return false;
    };
    let Some(method) = class.get_method_with_name(&scene.registry, "constructor") else {
        return false;
    };
    let Some(mut signature) = method.get_signature(&scene.registry).cloned() else {
        return false;
    };
    let _ = class_sig;
    signature.declaring_class_sig_id = class.get_class_sig_id();
    signature.declaring_class_temp_sig_id = None;
    let (sig_id, temp_id) = scene.registry.route_method_signature(&signature);
    if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index] {
        invoke.method_sig_id = sig_id;
        invoke.temp_method_sig_id = temp_id;
        invoke.signature = Some(SharedMethodSignature::new(signature));
    }
    true
}

pub(crate) fn resolve_unclear_constructors(scene: &mut Scene) {
    let mut candidates: Vec<(usize, String)> = Vec::new();
    for index in 0..scene.ir_arena.values.len() {
        if let Some(name) = unclear_constructor_name(scene, index) {
            candidates.push((index, name));
        }
    }
    let candidate_ids: std::collections::HashSet<ValueId> = candidates.iter().map(|&(index, _)| ValueId::from(index as u32)).collect();
    let scope_files = constructor_scope_files_from(scene, &candidate_ids, 0);
    let alias_targets = constructor_alias_targets(scene);
    for (index, name) in candidates {
        let scope_file = scope_files.get(&(index as u32)).copied();
        resolve_unclear_constructor(scene, index, &name, scope_file, &alias_targets);
    }
}

pub(crate) fn resolve_unclear_constructors_streaming(scene: &mut Scene, pending: &mut Vec<(usize, Option<i32>)>, value_scan_from: usize, method_scan_from: usize) {
    let end = scene.ir_arena.values.len();
    let start = value_scan_from.min(end);
    let mut new_candidates: Vec<(usize, String)> = Vec::new();
    for index in start..end {
        if let Some(name) = unclear_constructor_name(scene, index) {
            new_candidates.push((index, name));
        }
    }
    if !new_candidates.is_empty() {
        let candidate_ids: std::collections::HashSet<ValueId> = new_candidates.iter().map(|&(index, _)| ValueId::from(index as u32)).collect();
        let scope_files = constructor_scope_files_from(scene, &candidate_ids, method_scan_from);
        for (index, _) in &new_candidates {
            pending.push((*index, scope_files.get(&(*index as u32)).copied()));
        }
    }
    if pending.is_empty() {
        return;
    }
    let alias_targets = constructor_alias_targets(scene);
    let mut remaining: Vec<(usize, Option<i32>)> = Vec::with_capacity(pending.len());
    for &(index, scope_file) in pending.iter() {
        let Some(name) = unclear_constructor_name(scene, index) else {
            continue;
        };
        if !resolve_unclear_constructor(scene, index, &name, scope_file, &alias_targets) {
            remaining.push((index, scope_file));
        }
    }
    *pending = remaining;
}

pub(in crate::inference) fn sync_signature_parameter_locals(scene: &mut Scene) {
    let mut param_refs: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        if let StmtKind::Assign { left, right } = &stmt.kind {
            if matches!(scene.ir_arena.value(*right), ValueData::ParameterRef { .. }) {
                param_refs.entry((*left).into()).or_insert((*right).into());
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
        let locals = body.get_locals();
        for parameter in &signature.method_sub_signature.parameters {
            if matches!(scene.registry.type_canonicalizer.get_ref(parameter.type_id), Some(TypeData::Generic { constraint_id: None, .. })) {
                continue;
            }
            // An unannotated parameter's signature stays Unknown in TS, but the parameter
            // local is inferred from its default-value assignment (`distanceInMeters = 5` ->
            // Number). Do not overwrite that inferred local type with a wholly unknown
            // signature; generic parameters (with a constraint) still sync as usual.
            if parameter.type_id == scene.registry.unknown_type_id() {
                continue;
            }
            let Some(&value_id) = locals.get(&scene.ir_arena.strings, parameter.name.as_str()) else {
                continue;
            };
            updates.push((value_id, parameter.type_id));
            if let Some(&param_ref) = param_refs.get(&value_id) {
                updates.push((param_ref, parameter.type_id));
            }
        }
    }
    for (value_id, type_id) in updates {
        match scene.ir_arena.value_mut(value_id.into()) {
            ValueData::Local(local) if local.type_id != type_id => local.type_id = type_id,
            ValueData::ParameterRef { param_type_id, .. } if *param_type_id != type_id => *param_type_id = type_id,
            _ => {}
        }
    }
}

pub(in crate::inference) fn finalize_struct_constructor_params(scene: &mut Scene) {
    let class_count = scene.registry.class_sig_canonicalizer.size();
    let mut signature_updates: Vec<(u32, u32, crate::model::ark_signature::MethodSignature)> = Vec::new();
    for id in 0..class_count {
        let Some(mut class) = scene.registry.class_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        // TS's inferParameterType only rewrites `value` on @Component constructors.
        if !class.has_component_decorator() {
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
        for parameter in signature.method_sub_signature.parameters.iter_mut() {
            if parameter.name == "value" && matches!(scene.registry.type_canonicalizer.get_ref(parameter.type_id), Some(TypeData::Class { .. })) && parameter.type_id != class_type_id {
                parameter.type_id = class_type_id;
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        let old_signature_id = ctor.get_method_sig_id();
        let new_signature = signature.clone();
        ctor.set_implementation_signature(&mut scene.registry, signature);
        let new_signature_id = ctor.get_method_sig_id();
        if let (Some(old_id), Some(new_id)) = (old_signature_id, new_signature_id) {
            if old_id != new_id {
                signature_updates.push((old_id, new_id, new_signature));
            }
        }
        class.add_method(&mut scene.registry, &ctor);
        scene.registry.register_class(class.get_class_sig_id(), class);
    }
    if signature_updates.is_empty() {
        return;
    }
    for value in scene.ir_arena.values.iter_mut() {
        let invoke = match value {
            ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => invoke,
            _ => continue,
        };
        if let Some((_, new_id, signature)) = signature_updates.iter().find(|(old_id, _, _)| invoke.method_sig_id == *old_id as i32) {
            invoke.method_sig_id = *new_id as i32;
            invoke.temp_method_sig_id = None;
            invoke.signature = Some(SharedMethodSignature::new(signature.clone()));
        }
    }
}

pub(in crate::inference) fn finalize_void_returns(scene: &mut Scene) {
    let method_count = scene.registry.method_sig_canonicalizer.size();
    for id in 0..method_count {
        // Read body/cfg/modifiers from borrowed models; cloning every ArkMethod here both
        // allocated and touched a large amount of transient heap (scene_board: 453k methods).
        let needs_void = {
            let Some(signature) = scene.registry.method_sig_canonicalizer.get_ref(id) else {
                continue;
            };
            let return_type_id = signature.method_sub_signature.return_type_id;
            let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id) else {
                continue;
            };
            let is_async = method.get_modifiers() & crate::model::ark_base_model::modifier_type::ASYNC != 0;
            let is_generator = method.get_asterisk_token();
            if is_async || is_generator {
                continue;
            }
            let unclear_return = matches!(
                scene.registry.type_canonicalizer.get_ref(return_type_id),
                Some(TypeData::Unknown) | Some(TypeData::UnclearReference { .. }) | None
            ) || (!method.return_type_annotated && matches!(scene.registry.type_canonicalizer.get_ref(return_type_id), Some(TypeData::Undefined)))
                || (!method.return_type_annotated
                    && matches!(
                        scene.registry.type_canonicalizer.get_ref(return_type_id),
                        Some(TypeData::Class { class_sig_id, .. }) if *class_sig_id <= 0
                    ));
            if !unclear_return {
                continue;
            }
            match method.get_body() {
                Some(body) if body.get_cfg().is_some() => true,
                // TS builds and infers the `%dflt` method body of every file, including the
                // built-in/SDK declaration files. Rust skips SDK bodies, so the file default
                // method (and the alias signatures that point at it) keep Unknown; TS infers
                // void there because the body has no return statements. Project files with a
                // parse error never get a TS body either and must stay Unknown.
                _ => {
                    method.get_name(&scene.registry) == crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME
                        && method
                            .get_declaring_ark_class(&scene.registry)
                            .and_then(|class| scene.registry.file_sig_canonicalizer.get_model(class.declaring_file_id.max(0) as usize))
                            .map(|file| !file.is_project_file())
                            .unwrap_or(false)
                }
            }
        };
        if !needs_void {
            continue;
        }
        let void_type = scene.registry.type_canonicalizer.get_or_create_id(&TypeData::Void, false);
        if let Some(signature) = scene.registry.method_sig_canonicalizer.get_mut(id) {
            signature.method_sub_signature.return_type_id = void_type;
        }
    }
}

pub(in crate::inference) fn infer_method_parameters(scene: &mut Scene, signature_id: Option<u32>) {
    let Some(signature_id) = signature_id else {
        return;
    };
    let first_parameter_pass = INFERRED_PARAM_SIGS.with(|set| set.borrow_mut().insert(signature_id));
    let (parameter_types, return_type, scope_file) = match scene.registry.method_sig_canonicalizer.get_ref(signature_id as usize) {
        Some(signature) => {
            let has_unclear_parameter = first_parameter_pass && signature.method_sub_signature.parameters.iter().any(|parameter| type_has_unclear_parts(scene, parameter.type_id));
            if !has_unclear_parameter && !type_has_unclear_parts(scene, signature.method_sub_signature.return_type_id) {
                return;
            }
            (
                signature.method_sub_signature.parameters.iter().map(|parameter| parameter.type_id).collect::<Vec<u32>>(),
                signature.method_sub_signature.return_type_id,
                scene
                    .registry
                    .class_sig_canonicalizer
                    .get_ref(signature.declaring_class_sig_id.max(0) as usize)
                    .map(|class| class.declaring_file_sig_id),
            )
        }
        None => return,
    };
    let mut updates = Vec::new();
    for (index, parameter_type_id) in parameter_types.iter().enumerate() {
        if first_parameter_pass && type_has_unclear_parts(scene, *parameter_type_id) {
            let resolved = match scope_file {
                Some(file_id) => resolve_unclear_type_in_file(scene, *parameter_type_id, file_id),
                None => resolve_unclear_type(scene, *parameter_type_id),
            };
            if let Some(type_id) = resolved {
                updates.push((index, type_id));
            }
        }
    }
    let return_update = if type_has_unclear_parts(scene, return_type) {
        match scope_file {
            Some(file_id) => resolve_unclear_type_in_file(scene, return_type, file_id),
            None => resolve_unclear_type(scene, return_type),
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
