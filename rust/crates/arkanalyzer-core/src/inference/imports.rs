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

use super::calls::lookup::field_name_for_ref;
use super::members::export_member_type_id;
use super::rewrite_value;
use crate::base::ir::FieldRefData;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::SharedStr;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear;
use crate::scene::Scene;

/// Type of the default-imported binding of `file_id` named `clause`, taken from the
/// exporting file's matching top-level variable (several files can each have their own
/// default-exported local of the same name but a different class).
pub(in crate::inference) fn default_import_type(scene: &Scene, file_id: i32, clause: &str) -> Option<u32> {
    use crate::base::r#type::TypeData;
    use crate::model::ark_export::ExportRef;
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize)?;
    let info = file.get_import_info(clause)?;
    if !info.is_default() {
        return None;
    }
    let from = info.get_from()?;
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from)?;
    let export = target.get_export_infos().into_iter().find(|export| export.is_default())?;
    let Some(ExportRef::Local(local_name)) = export.ark_export else {
        return None;
    };
    if let Some(scope_type) = scene.registry.file_scope_types.get(&target.get_file_sig_id()).and_then(|types| types.get(local_name.as_str()).copied()) {
        if matches!(scene.registry.type_canonicalizer.get_ref(scope_type), Some(TypeData::Class { .. })) {
            return Some(scope_type);
        }
    }
    let default_class = target.get_default_class(&scene.registry)?;
    let method = scene.registry.method_sig_canonicalizer.get_model(default_class.default_method_sig_id? as usize)?;
    let body = method.get_body()?;
    let value_id = *body.get_locals().get(&scene.ir_arena.strings, local_name.as_str())?;
    match scene.ir_arena.value(value_id.into()) {
        ValueData::Local(local) if matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(TypeData::Class { .. })) => Some(local.type_id),
        _ => None,
    }
}

/// Type of a namespace-import binding (`import * as ns from './mod'`): the exporting
/// file's default class, mirroring TS's `import * as ns` -> ALL-export resolution.
pub(in crate::inference) fn namespace_import_type(scene: &mut Scene, file_id: i32, clause: &str) -> Option<u32> {
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize)?;
    let info = file.get_import_info(clause)?;
    if info.get_import_type_tag() != crate::model::ark_import::import_type::NAMESPACE_IMPORT {
        return None;
    }
    let from = info.get_from()?;
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from)?;
    let class = target.get_default_class(&scene.registry)?;
    let signature = scene.registry.class_sig_canonicalizer.get_ref(class.get_class_sig_id() as usize)?.clone();
    Some(scene.registry.class_type_id(&signature, None))
}

pub(in crate::inference) fn resolve_default_import_instances(scene: &mut Scene) {
    use crate::base::r#type::TypeData;
    use crate::model::ark_export::ExportRef;
    let mut plans: Vec<(String, String)> = Vec::new();
    let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
    for file in scene.project_file_refs() {
        for info in file.get_import_infos() {
            if !info.is_default() {
                continue;
            }
            let Some(from) = info.get_from() else {
                continue;
            };
            let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from) else {
                continue;
            };
            let Some(export) = target.get_export_infos().into_iter().find(|export| export.is_default()) else {
                continue;
            };
            let Some(ExportRef::Local(local_name)) = export.ark_export else {
                continue;
            };
            let clause = info.get_import_clause_name().to_string();
            let local_name = local_name.to_string();
            wanted.insert(local_name.clone());
            wanted.insert(clause.clone());
            plans.push((local_name, clause));
        }
    }
    if plans.is_empty() {
        return;
    }
    let mut class_type_by_name: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut indices_by_name: std::collections::HashMap<String, Vec<u32>> = std::collections::HashMap::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let crate::base::ir::ValueData::Local(local) = value else {
            continue;
        };
        if !wanted.contains(crate::base::ir::local_str(&scene.ir_arena.strings, local)) {
            continue;
        }
        if let Some(indices) = indices_by_name.get_mut(crate::base::ir::local_str(&scene.ir_arena.strings, local)) {
            indices.push(index as u32);
        } else {
            indices_by_name.insert(crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string(), vec![index as u32]);
        }
        if matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(TypeData::Class { .. }))
            && !class_type_by_name.contains_key(crate::base::ir::local_str(&scene.ir_arena.strings, local))
        {
            class_type_by_name.insert(crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string(), local.type_id);
        }
    }
    let mut assigned: Vec<(u32, u32)> = Vec::new();
    for (source, clause) in plans {
        let Some(&class_type_id) = class_type_by_name.get(&source) else {
            continue;
        };
        let Some(indices) = indices_by_name.get(&clause) else {
            continue;
        };
        for &value_index in indices {
            let crate::base::ir::ValueData::Local(local) = &scene.ir_arena.values[value_index as usize] else {
                continue;
            };
            let already_class = !is_unclear(local.type_id) && matches!(scene.registry.type_canonicalizer.get_ref(local.type_id), Some(crate::base::r#type::TypeData::Class { .. }));
            if !already_class && local.type_id != class_type_id {
                assigned.push((value_index, class_type_id));
            }
        }
    }
    for (value_id, type_id) in assigned {
        if let crate::base::ir::ValueData::Local(local) = &mut scene.ir_arena.values[value_id as usize] {
            if local.type_id != type_id {
                local.type_id = type_id;
            }
        }
    }
}

pub(in crate::inference) fn resolve_namespace_import_invokes(scene: &mut Scene) {
    let namespace_names: std::collections::HashSet<String> = (0..scene.registry.namespace_sig_canonicalizer.size())
        .filter_map(|id| scene.registry.namespace_sig_canonicalizer.get_model(id))
        .map(|namespace| namespace.get_name(&scene.registry))
        .collect();
    if namespace_names.is_empty() {
        return;
    }
    let mut imported: std::collections::HashSet<String> = std::collections::HashSet::new();
    for file in scene.project_file_refs() {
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
        if !imported.contains(crate::base::ir::local_str(&scene.ir_arena.strings, local)) {
            continue;
        }
        if !matches!(
            scene.registry.type_canonicalizer.get_ref(local.type_id),
            Some(TypeData::UnclearReference { .. }) | Some(TypeData::Unknown) | None
        ) {
            continue;
        }
        let name = invoke
            .method_name
            .as_deref()
            .map(str::to_string)
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let default_class = scene
            .registry
            .namespace_name_index
            .get(crate::base::ir::local_str(&scene.ir_arena.strings, local))
            .and_then(|ids| ids.first())
            .and_then(|id| scene.registry.namespace_sig_canonicalizer.get_model(*id as usize))
            .and_then(|namespace| namespace.get_default_class(&scene.registry));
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
        let mut invoke_expr = (**invoke).clone();
        invoke_expr.signature = Some(SharedMethodSignature::new(signature));
        invoke_expr.method_sig_id = method_sig_id;
        invoke_expr.temp_method_sig_id = temp_method_sig_id;
        updates.push((index as u32, invoke_expr));
    }
    for (index, invoke_expr) in updates {
        rewrite_value(scene, index as usize, ValueData::StaticInvokeExpr { invoke: Box::new(invoke_expr) });
    }
}

fn namespace_parents(scene: &Scene) -> std::collections::HashMap<i32, i32> {
    let mut parents = std::collections::HashMap::new();
    let mut stack: Vec<crate::model::ark_namespace::ArkNamespace> = Vec::new();
    for file in scene.project_file_refs() {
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
    let namespace = scene.registry.namespace_sig_canonicalizer.get_model(namespace_id as usize)?;
    (namespace.default_class_sig_id >= 0).then_some(namespace.default_class_sig_id)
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
    match scene.ir_arena.value(value_id.into()) {
        ValueData::Local(local) => {
            let defined = defines
                .get(&value_id)
                .copied()
                .or_else(|| by_name.get(crate::base::ir::local_str(&scene.ir_arena.strings, local)).copied());
            if let Some(source) = defined.filter(|source| *source != value_id) {
                if let Some(path) = field_ref_path(scene, parents, defines, by_name, source, depth + 1) {
                    return Some(path);
                }
            }
            Some(crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string())
        }
        ValueData::InstanceFieldRef { base, field, .. } => {
            let base_path = field_ref_path(scene, parents, defines, by_name, (*base).into(), depth + 1)?;
            Some(format!("{base_path}.{}", field_name_for_ref(scene, field)))
        }
        ValueData::StaticFieldRef { field } => {
            if field.get_field_sig_id() < 0 {
                return None;
            }
            let signature = scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize)?;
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

pub(in crate::inference) fn resolve_namespace_class_constructors(scene: &mut Scene) {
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
            .as_deref()
            .map(str::to_string)
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        for (file_index, clause, from) in &namespace_imports {
            if clause != crate::base::ir::local_str(&scene.ir_arena.strings, local) {
                continue;
            }
            let file = &files[*file_index];
            let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from) else {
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
            let mut invoke_expr = (**invoke).clone();
            invoke_expr.signature = Some(SharedMethodSignature::new(signature));
            invoke_expr.method_name = Some(SharedStr::from("constructor"));
            invoke_expr.method_sig_id = method_sig_id;
            invoke_expr.temp_method_sig_id = temp_method_sig_id;
            updates.push((index as u32, invoke_expr));
        }
    }
    for (index, invoke_expr) in updates {
        if let ValueData::InstanceInvokeExpr { invoke, .. } = &mut scene.ir_arena.values[index as usize] {
            **invoke = invoke_expr;
        }
    }
}

pub(in crate::inference) fn resolve_namespace_var_accesses(scene: &mut Scene) {
    if scene.registry.namespace_var_types.is_empty() {
        return;
    }
    let indexes = collect_namespace_var_indexes(scene);
    let pending = collect_namespace_var_updates(scene, &indexes);
    let mut updates = Vec::with_capacity(pending.len());
    for update in pending {
        let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&update.signature);
        updates.push((update.value_index, field_sig_id, temp_field_sig_id, update.type_id));
    }
    apply_namespace_var_updates(scene, updates);
}

struct NamespaceVarUpdate {
    value_index: u32,
    signature: crate::model::ark_signature::FieldSignature,
    type_id: u32,
}

type NamespaceClassIndex = std::collections::HashMap<String, (usize, i32)>;

struct NamespaceVarIndexes {
    table: Vec<((String, String), u32)>,
    table_index: std::collections::HashMap<String, usize>,
    parents: std::collections::HashMap<i32, i32>,
    import_aliases: std::collections::HashMap<String, String>,
    defines: std::collections::HashMap<u32, u32>,
    defines_by_name: std::collections::HashMap<String, u32>,
    class_index: NamespaceClassIndex,
    class_suffix_index: NamespaceClassIndex,
    member_classes: std::collections::HashMap<String, (i32, u32)>,
}

fn collect_namespace_var_indexes(scene: &mut Scene) -> NamespaceVarIndexes {
    let table: Vec<((String, String), u32)> = scene.registry.namespace_var_types.iter().map(|(key, value)| (key.clone(), *value)).collect();
    let mut table_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (index, ((namespace, name), _)) in table.iter().enumerate() {
        table_index.entry(format!("{namespace}.{name}")).or_insert(index);
    }
    let parents = namespace_parents(scene);
    let import_aliases = collect_namespace_import_aliases(scene, &parents);
    let (defines, defines_by_name) = collect_namespace_var_defines(scene);
    let (class_index, class_suffix_index) = collect_namespace_class_indexes(scene, &parents);
    let member_classes = collect_namespace_member_classes(scene, &parents);
    NamespaceVarIndexes {
        table,
        table_index,
        parents,
        import_aliases,
        defines,
        defines_by_name,
        class_index,
        class_suffix_index,
        member_classes,
    }
}

fn collect_namespace_import_aliases(scene: &Scene, parents: &std::collections::HashMap<i32, i32>) -> std::collections::HashMap<String, String> {
    // `import * as alias from './x'` — alias resolves to the namespace path in x.
    let mut namespace_import_aliases: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for file in scene.project_file_refs() {
        for info in file.get_import_infos() {
            let origin = info.get_origin_name();
            if !scene.registry.namespace_name_index.contains_key(origin.as_str()) {
                continue;
            }
            let Some(from) = info.get_from() else {
                continue;
            };
            let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, file, from) else {
                continue;
            };
            let Some(namespace) = target.get_namespaces(&scene.registry).into_iter().find(|namespace| namespace.get_name(&scene.registry) == origin) else {
                continue;
            };
            namespace_import_aliases
                .entry(info.get_import_clause_name().to_string())
                .or_insert_with(|| namespace_path_with(scene, parents, namespace.namespace_sig_id));
        }
    }
    namespace_import_aliases
}

fn collect_namespace_var_defines(scene: &Scene) -> (std::collections::HashMap<u32, u32>, std::collections::HashMap<String, u32>) {
    let mut defines: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut defines_by_name: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        defines.entry((*left).into()).or_insert((*right).into());
        let ValueData::Local(local) = scene.ir_arena.value(*left) else {
            continue;
        };
        let name = crate::base::ir::local_str(&scene.ir_arena.strings, local);
        if !defines_by_name.contains_key(name) {
            defines_by_name.insert(name.to_string(), (*right).into());
        }
    }
    (defines, defines_by_name)
}

fn collect_namespace_class_indexes(scene: &Scene, parents: &std::collections::HashMap<i32, i32>) -> (NamespaceClassIndex, NamespaceClassIndex) {
    let namespace_classes: Vec<(String, i32)> = (0..scene.registry.namespace_sig_canonicalizer.size())
        .filter_map(|id| scene.registry.namespace_sig_canonicalizer.get_model(id))
        .filter_map(|namespace| {
            let class_id = namespace_default_class(scene, namespace.namespace_sig_id)?;
            Some((namespace_path_of(scene, parents, namespace.namespace_sig_id), class_id))
        })
        .collect();
    let mut namespace_class_index: std::collections::HashMap<String, (usize, i32)> = std::collections::HashMap::new();
    let mut namespace_class_suffix_index: std::collections::HashMap<String, (usize, i32)> = std::collections::HashMap::new();
    for (index, (path, class_id)) in namespace_classes.iter().enumerate() {
        let entry = (index, *class_id);
        namespace_class_index.entry(path.clone()).or_insert(entry);
        let mut start = 0usize;
        loop {
            namespace_class_suffix_index.entry(path[start..].to_string()).or_insert(entry);
            match path[start..].find('.') {
                Some(offset) => start += offset + 1,
                None => break,
            }
        }
    }
    (namespace_class_index, namespace_class_suffix_index)
}

fn collect_namespace_member_classes(scene: &mut Scene, parents: &std::collections::HashMap<i32, i32>) -> std::collections::HashMap<String, (i32, u32)> {
    let mut namespace_member_classes: std::collections::HashMap<String, (i32, u32)> = std::collections::HashMap::new();
    for id in 0..scene.registry.namespace_sig_canonicalizer.size() {
        let Some(namespace) = scene.registry.namespace_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let Some(default_class) = namespace_default_class(scene, namespace.namespace_sig_id) else {
            continue;
        };
        let path = namespace_path_of(scene, parents, namespace.namespace_sig_id);
        for class in namespace.get_classes(&scene.registry) {
            let name = class.get_name(&scene.registry);
            if name.is_empty() || name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
                continue;
            }
            let Some(signature) = scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize) else {
                continue;
            };
            let type_id = scene.registry.class_type_id(&signature, None);
            namespace_member_classes.entry(format!("{path}.{name}")).or_insert((default_class, type_id));
        }
    }
    namespace_member_classes
}

fn collect_namespace_var_updates(scene: &Scene, indexes: &NamespaceVarIndexes) -> Vec<NamespaceVarUpdate> {
    let threads = scene.options.resolved_parse_threads();
    let value_count = scene.ir_arena.values.len();
    if threads <= 1 || value_count < 2 {
        return collect_namespace_var_updates_range(scene, indexes, 0, value_count);
    }
    let chunk_size = value_count.div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..value_count)
            .step_by(chunk_size)
            .map(|start| {
                let end = (start + chunk_size).min(value_count);
                scope.spawn(move || collect_namespace_var_updates_range(scene, indexes, start, end))
            })
            .collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("namespace var worker panicked")).collect()
    })
}

fn collect_namespace_var_updates_range(scene: &Scene, indexes: &NamespaceVarIndexes, start: usize, end: usize) -> Vec<NamespaceVarUpdate> {
    let mut updates: Vec<NamespaceVarUpdate> = Vec::new();
    let unknown_type_id = scene.registry.unknown_type_id();
    for index in start..end {
        let value = &scene.ir_arena.values[index];
        let ValueData::InstanceFieldRef { base, field, .. } = value else {
            continue;
        };
        let Some(base_path) = field_ref_path(scene, &indexes.parents, &indexes.defines, &indexes.defines_by_name, (*base).into(), 0) else {
            continue;
        };
        let field_name = field_name_for_ref(scene, field);
        let base_path = match base_path.split_once('.') {
            Some((head, rest)) => indexes.import_aliases.get(head).map(|mapped| format!("{mapped}.{rest}")).unwrap_or_else(|| base_path.clone()),
            None => indexes.import_aliases.get(&base_path).cloned().unwrap_or(base_path.clone()),
        };
        let full_path = format!("{base_path}.{field_name}");
        let mut table_hit = indexes.table_index.get(&full_path).copied();
        for (offset, _) in full_path.match_indices('.') {
            if let Some(&index) = indexes.table_index.get(&full_path[offset + 1..]) {
                table_hit = Some(table_hit.map_or(index, |current| current.min(index)));
            }
        }
        let Some(table_hit) = table_hit else {
            push_namespace_class_update(indexes, &full_path, &field_name, index as u32, unknown_type_id, &mut updates);
            continue;
        };
        let ((namespace_name, _), type_id) = &indexes.table[table_hit];
        let Some(&(_, class_id)) = indexes.class_suffix_index.get(namespace_name.as_str()) else {
            continue;
        };
        let signature = crate::model::ark_signature::FieldSignature::new_class(&field_name, class_id, *type_id, true, None);
        updates.push(NamespaceVarUpdate {
            value_index: index as u32,
            signature,
            type_id: *type_id,
        });
    }
    updates
}

fn push_namespace_class_update(indexes: &NamespaceVarIndexes, full_path: &str, field_name: &str, value_index: u32, unknown: u32, updates: &mut Vec<NamespaceVarUpdate>) {
    if indexes.class_index.contains_key(full_path) {
        let parent_path = &full_path[..full_path.rfind('.').unwrap_or(0)];
        let Some(&(_, parent_class)) = indexes.class_index.get(parent_path) else {
            return;
        };
        let signature = crate::model::ark_signature::FieldSignature::new_class(field_name, parent_class, unknown, true, None);
        updates.push(NamespaceVarUpdate {
            value_index,
            signature,
            type_id: unknown,
        });
        return;
    }
    let Some(&(parent_class, member_type)) = indexes.member_classes.get(full_path) else {
        return;
    };
    let signature = crate::model::ark_signature::FieldSignature::new_class(field_name, parent_class, member_type, true, None);
    updates.push(NamespaceVarUpdate {
        value_index,
        signature,
        type_id: member_type,
    });
}

fn apply_namespace_var_updates(scene: &mut Scene, updates: Vec<(u32, i32, Option<u32>, u32)>) {
    for (index, field_sig_id, temp_field_sig_id, type_id) in updates {
        rewrite_value(
            scene,
            index as usize,
            ValueData::StaticFieldRef {
                field: crate::base::ir::FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), Some(crate::base::ids::TypeId::from(type_id))),
            },
        );
    }
}

/// TS's `inferDynamicImportType`: `import('./x')` has type Promise<T>, where T is the
/// imported module's export object (its default class type in this model).
pub(in crate::inference) fn dynamic_import_promise_type(scene: &mut Scene, specifier: &str) -> Option<u32> {
    let mut target_file_id = None;
    for candidate in scene.project_file_refs() {
        if let Some(file) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, candidate, specifier) {
            target_file_id = Some(file.get_file_sig_id());
            break;
        }
    }
    let target = scene.registry.file_sig_canonicalizer.get_model(target_file_id? as usize)?;
    let module_class = target.get_default_class(&scene.registry)?;
    let module_sig = module_class.get_signature(&scene.registry).clone();
    let module_type = scene.registry.class_type_id(&module_sig, None);
    let crate::registry::SdkGlobal::Class(promise_id) = crate::sdk::get_sdk_global(&scene.registry, "Promise")? else {
        return None;
    };
    let promise_class = scene.registry.class_sig_canonicalizer.get_model(promise_id as usize)?;
    let promise_sig = promise_class.get_signature(&scene.registry).clone();
    Some(scene.registry.class_type_id(&promise_sig, Some(vec![module_type])))
}

pub(in crate::inference) fn resolve_dynamic_import_members(scene: &mut Scene) {
    let files = scene.get_files();
    let mut module_locals = collect_dynamic_import_module_locals(scene, &files);
    propagate_dynamic_import_await_locals(scene, &mut module_locals);
    if module_locals.is_empty() {
        return;
    }
    let candidates = collect_dynamic_import_field_candidates(scene, &module_locals);
    apply_dynamic_import_field_candidates(scene, candidates);
}

fn collect_dynamic_import_module_locals(scene: &Scene, files: &[crate::model::ark_file::ArkFile]) -> std::collections::HashMap<ValueId, i32> {
    // Keyed by local ValueId, not by name: temp locals from `await import(...)` are all
    // named `%0`, and a name map made every other method's `%0.<field>` look like a
    // member access on the dynamically imported module.
    let mut module_locals: std::collections::HashMap<ValueId, i32> = std::collections::HashMap::new();
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let ValueData::Local(_) = scene.ir_arena.value(*left) else {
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
            .as_deref()
            .map(str::to_string)
            .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.to_string()));
        if name.as_deref() != Some("import") {
            continue;
        }
        let Some(specifier) = scene.ir_arena.invoke_args_of(invoke).first().copied() else {
            continue;
        };
        let raw = match scene.ir_arena.value(specifier) {
            ValueData::Constant(constant) => constant.get_value(&scene.ir_arena.strings).to_string(),
            _ => continue,
        };
        let target = raw.trim_matches(|c| c == '\'' || c == '"').to_string();
        if target.is_empty() {
            continue;
        }
        let mut resolved = None;
        for candidate in files {
            if let Some(file) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, candidate, &target) {
                resolved = Some(file.get_file_sig_id());
                break;
            }
        }
        if let Some(file_id) = resolved {
            module_locals.insert(*left, file_id);
        }
    }
    module_locals
}

fn propagate_dynamic_import_await_locals(scene: &Scene, module_locals: &mut std::collections::HashMap<ValueId, i32>) {
    for stmt in &scene.ir_arena.stmts {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let ValueData::Local(_) = scene.ir_arena.value(*left) else {
            continue;
        };
        let ValueData::AwaitExpr { promise } = scene.ir_arena.value(*right) else {
            continue;
        };
        if let Some(&file_id) = module_locals.get(promise) {
            module_locals.insert(*left, file_id);
        }
    }
}

fn collect_dynamic_import_field_candidates(scene: &Scene, module_locals: &std::collections::HashMap<ValueId, i32>) -> Vec<(usize, i32, String)> {
    let mut candidates: Vec<(usize, i32, String)> = Vec::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::InstanceFieldRef { base, field, .. } = value else {
            continue;
        };
        let ValueData::Local(_) = scene.ir_arena.value(*base) else {
            continue;
        };
        let Some(&file_id) = module_locals.get(base) else {
            continue;
        };
        candidates.push((index, file_id, field_name_for_ref(scene, field)));
    }
    candidates
}

fn apply_dynamic_import_field_candidates(scene: &mut Scene, candidates: Vec<(usize, i32, String)>) {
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
        register_local_export(scene, file_id, &name);
        let class_sig = default_class.get_signature(&scene.registry).clone();
        let (class_sig_id, temp_sig_id) = scene.registry.route_class_signature(&class_sig);
        let field_sig = crate::model::ark_signature::FieldSignature::new_class(&name, class_sig_id, scene.registry.unknown_type_id(), true, temp_sig_id);
        let (field_sig_id, temp_field_sig_id) = scene.registry.route_field_signature(&field_sig);
        rewrite_value(
            scene,
            index,
            ValueData::StaticFieldRef {
                field: FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None),
            },
        );
    }
}

fn register_local_export(scene: &mut Scene, file_id: i32, name: &str) {
    let Some(mut info) = scene
        .registry
        .file_sig_canonicalizer
        .get_model(file_id.max(0) as usize)
        .and_then(|file| file.get_export_infos().into_iter().find(|info| info.get_export_clause_name() == name))
    else {
        return;
    };
    if info.ark_export.is_some() || info.get_from().is_some() {
        return;
    }
    info.ark_export = Some(crate::model::ark_export::ExportRef::Local(scene.ir_arena.intern_shared(name)));
    let Some(mut model) = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize).cloned() else {
        return;
    };
    model.add_export_info(info);
    scene.registry.register_file(file_id, model);
}

/// Qualified type reference through a namespace import (`t.MyType`): TS resolves the
/// first segment (`t`) to the exporting file's default class and then the member via that
/// class's export info. Project files export aliases/classes/namespaces from the default
/// class's export table, which `file_type_alias_index` / export infos already index.
pub(in crate::inference) fn resolve_namespace_import_member_type(scene: &mut Scene, file_id: i32, name: &str) -> Option<u32> {
    let (head, member) = name.split_once('.')?;
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize)?.clone();
    let info = file.get_import_info(head)?;
    if info.get_import_type_tag() != crate::model::ark_import::import_type::NAMESPACE_IMPORT {
        return None;
    }
    let from = info.get_from()?.to_string();
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, &file, &from)?;
    let mut visited = std::collections::HashSet::new();
    export_member_type_id(scene, &target, member, &mut visited)
}

#[derive(Clone, Copy)]
enum ImportTypeEntity {
    Namespace(i32),
    Class(i32),
}

fn resolve_named_import_entity(scene: &Scene, file: &crate::model::ark_file::ArkFile, name: &str) -> Option<ImportTypeEntity> {
    if let Some(namespace) = file.get_namespaces(&scene.registry).into_iter().find(|namespace| namespace.get_name(&scene.registry) == name) {
        return Some(ImportTypeEntity::Namespace(namespace.get_namespace_sig_id()));
    }
    if let Some(class) = file.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name) {
        return Some(ImportTypeEntity::Class(class.get_class_sig_id()));
    }
    None
}

/// Resolve an `import('...').qualifier` spec recorded for an import-type alias.
/// TS builds these aliases from the lazy import export during inference; the qualifier is
/// walked as a namespace/class path (with `default` meaning the target file's default export).
pub(in crate::inference) fn resolve_import_type_spec(scene: &mut Scene, spec: &str, scope_file: Option<i32>) -> Option<u32> {
    let file_id = scope_file?;
    let rest = spec.strip_prefix("import(")?;
    let quote = rest.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let end = rest[1..].find(quote)? + 1;
    let from = &rest[1..end];
    let after = rest.get(end + 1..)?;
    let qualifier = after.strip_prefix(')')?.strip_prefix('.')?;
    if qualifier.is_empty() {
        return None;
    }
    let file = scene.registry.file_sig_canonicalizer.get_model(file_id.max(0) as usize)?.clone();
    let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, &file, from)?;
    let mut parts = qualifier.split('.');
    let first = parts.next()?;
    let mut current = if first == "default" {
        let export = target.get_export_infos().into_iter().find(|export| export.is_default())?;
        match export.ark_export.clone()? {
            crate::model::ark_export::ExportRef::Namespace(namespace_id) => ImportTypeEntity::Namespace(namespace_id as i32),
            crate::model::ark_export::ExportRef::Class(class_id) => ImportTypeEntity::Class(class_id as i32),
            crate::model::ark_export::ExportRef::Local(name) => resolve_named_import_entity(scene, &target, &name)?,
            _ => return None,
        }
    } else {
        resolve_named_import_entity(scene, &target, first)?
    };
    for part in parts {
        match current {
            ImportTypeEntity::Namespace(namespace_id) => {
                let namespace = scene.registry.namespace_sig_canonicalizer.get_model(namespace_id.max(0) as usize)?.clone();
                if let Some(class) = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == part) {
                    current = ImportTypeEntity::Class(class.get_class_sig_id());
                } else {
                    let nested = namespace.get_namespaces(&scene.registry).into_iter().find(|ns| ns.get_name(&scene.registry) == part)?;
                    current = ImportTypeEntity::Namespace(nested.get_namespace_sig_id());
                }
            }
            ImportTypeEntity::Class(class_id) => {
                let class = scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize)?.clone();
                let field = class.get_field_with_name(&mut scene.registry, part)?;
                return Some(field.get_type_id(&scene.registry));
            }
        }
    }
    match current {
        ImportTypeEntity::Class(class_id) => {
            let signature = scene.registry.class_sig_canonicalizer.get(class_id.max(0) as usize)?.clone();
            Some(scene.registry.class_type_id(&signature, None))
        }
        ImportTypeEntity::Namespace(_) => None,
    }
}
