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

//! Columnar scene snapshot: every model entity becomes one column set so a
//! consumer can receive the whole scene through a single buffer.

use serde_json::{Value, json};

use crate::graph::call_graph::CallGraph;
use crate::graph::pta::pointer_analysis::PointerAnalysis;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::scene::Scene;

fn decorator_names(decorators: &[crate::base::decorator::Decorator]) -> Vec<Value> {
    decorators.iter().map(|decorator| Value::String(decorator.kind.clone())).collect()
}

fn method_block_stats(scene: &Scene, method: &ArkMethod) -> (u64, u64) {
    let Some(cfg_id) = method.get_cfg_id() else {
        return (0, 0);
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return (0, 0);
    };
    let blocks = cfg.blocks.len() as u64;
    let statements = cfg.blocks.iter().map(|block| block.stmts.len() as u64).sum();
    (blocks, statements)
}

fn is_project_file(scene: &Scene, file_id: i32) -> bool {
    file_id >= 0 && scene.registry.file_sig_canonicalizer.get_model(file_id as usize).map(|file| file.project_file).unwrap_or(false)
}

/// Serialises the scene as parallel arrays of entity columns.
///
/// `include_sdk` extends the snapshot to SDK declarations; otherwise only
/// project files, classes, methods and fields are emitted.
pub fn scene_snapshot_value(scene: &Scene, include_sdk: bool) -> Value {
    scene_snapshot_value_filtered(scene, include_sdk, None, None)
}

/// Serialises the scene, optionally restricted to the given file ids.
pub fn scene_snapshot_value_filtered(scene: &Scene, include_sdk: bool, file_ids: Option<&[i32]>, class_ids: Option<&[i32]>) -> Value {
    let reg = &scene.registry;
    let selected: Option<std::collections::HashSet<i32>> = file_ids.map(|ids| ids.iter().copied().collect());
    let selected_classes: Option<std::collections::HashSet<i32>> = class_ids.map(|ids| ids.iter().copied().collect());
    let keep_file = |file_id: i32| selected.as_ref().map(|ids| ids.contains(&file_id)).unwrap_or(true);
    let files: Vec<ArkFile> = if include_sdk {
        (0..reg.file_sig_canonicalizer.size()).filter_map(|id| reg.file_sig_canonicalizer.get_model(id).cloned()).collect()
    } else {
        scene.get_files()
    };
    let files: Vec<ArkFile> = files.into_iter().filter(|file| keep_file(file.file_sig_id)).collect();
    let classes: Vec<ArkClass> = if include_sdk {
        (0..reg.class_sig_canonicalizer.size()).filter_map(|id| reg.class_sig_canonicalizer.get_model(id).cloned()).collect()
    } else {
        scene.get_classes()
    };
    let classes: Vec<ArkClass> = classes
        .into_iter()
        .filter(|class| keep_file(class.declaring_file_id))
        .filter(|class| selected_classes.as_ref().map(|ids| ids.contains(&class.class_sig_id)).unwrap_or(true))
        .collect();
    let emitted_files: std::collections::HashSet<i32> = classes.iter().map(|class| class.declaring_file_id).collect();
    let files: Vec<ArkFile> = if selected_classes.is_some() {
        files.into_iter().filter(|file| emitted_files.contains(&file.file_sig_id)).collect()
    } else {
        files
    };
    snapshot_from_entities(scene, &files, &classes, include_sdk)
}

/// Serialises a single file (its classes, methods, fields, imports and exports)
/// as the same columnar layout as [`dump_scene_snapshot`].
#[doc(alias = "dumpSceneSnapshot")]
pub fn dump_scene_snapshot(scene: &Scene, include_sdk: bool) -> String {
    scene_snapshot_value(scene, include_sdk).to_string()
}

/// Serialises only the files/classes that are not in the known id sets.
pub fn scene_snapshot_delta_value(scene: &Scene, include_sdk: bool, known_file_ids: &[i32], known_class_ids: &[i32]) -> Value {
    let known_files: std::collections::HashSet<i32> = known_file_ids.iter().copied().collect();
    let known_classes: std::collections::HashSet<i32> = known_class_ids.iter().copied().collect();
    let files: Vec<i32> = scene.get_files().iter().map(|file| file.file_sig_id).filter(|id| !known_files.contains(id)).collect();
    let classes: Vec<i32> = (0..scene.registry.class_sig_canonicalizer.size() as i32)
        .filter(|id| !known_classes.contains(id))
        .filter(|id| {
            scene
                .registry
                .class_sig_canonicalizer
                .get_model(*id as usize)
                .map(|class| !known_files.contains(&class.declaring_file_id))
                .unwrap_or(false)
        })
        .collect();
    let files = if files.is_empty() { None } else { Some(files.as_slice()) };
    let classes = if classes.is_empty() { None } else { Some(classes.as_slice()) };
    scene_snapshot_value_filtered(scene, include_sdk, files, classes)
}

pub fn scene_snapshot_delta_binary(scene: &Scene, include_sdk: bool, known_file_ids: &[i32], known_class_ids: &[i32]) -> Vec<u8> {
    crate::save::binary::encode(&scene_snapshot_delta_value(scene, include_sdk, known_file_ids, known_class_ids))
}

/// Serialises the files owned by one module with the scene snapshot layout.
pub fn module_snapshot_value(scene: &Scene, module_id: i32, include_sdk: bool) -> Option<Value> {
    let module = scene.get_module(module_id)?;
    let file_ids: Vec<i32> = module.get_file_sig_ids().to_vec();
    let filter = if file_ids.is_empty() { None } else { Some(file_ids.as_slice()) };
    Some(scene_snapshot_value_filtered(scene, include_sdk, filter, None))
}

#[doc(alias = "dumpModuleSnapshot")]
pub fn dump_module_snapshot(scene: &Scene, module_id: i32, include_sdk: bool) -> Option<String> {
    module_snapshot_value(scene, module_id, include_sdk).map(|value| value.to_string())
}

#[doc(alias = "dumpModuleSnapshotBinary")]
pub fn dump_module_snapshot_binary(scene: &Scene, module_id: i32, include_sdk: bool) -> Option<Vec<u8>> {
    module_snapshot_value(scene, module_id, include_sdk).map(|value| crate::save::binary::encode(&value))
}

/// Serialises the scene restricted to `file_ids` (empty means no filtering).
#[doc(alias = "dumpSceneSnapshotFiltered")]
pub fn dump_scene_snapshot_filtered(scene: &Scene, include_sdk: bool, file_ids: &[i32], class_ids: &[i32]) -> String {
    let files = if file_ids.is_empty() { None } else { Some(file_ids) };
    let classes = if class_ids.is_empty() { None } else { Some(class_ids) };
    scene_snapshot_value_filtered(scene, include_sdk, files, classes).to_string()
}

pub fn file_snapshot_value(scene: &Scene, file_sig_id: i32) -> Option<Value> {
    let reg = &scene.registry;
    let file = reg.file_sig_canonicalizer.get_model(file_sig_id.max(0) as usize)?.clone();
    let classes: Vec<ArkClass> = (0..reg.class_sig_canonicalizer.size())
        .filter_map(|id| reg.class_sig_canonicalizer.get_model(id).cloned())
        .filter(|class| class.declaring_file_id == file_sig_id)
        .collect();
    Some(snapshot_from_entities(scene, std::slice::from_ref(&file), &classes, !file.project_file))
}

pub fn class_snapshot_value(scene: &Scene, class_sig_id: i32) -> Option<Value> {
    let class = scene.registry.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize)?;
    let include_sdk = !scene
        .registry
        .file_sig_canonicalizer
        .get_model(class.declaring_file_id.max(0) as usize)
        .map(|file| file.project_file)
        .unwrap_or(true);
    Some(scene_snapshot_value_filtered(scene, include_sdk, None, Some(&[class_sig_id])))
}

pub fn method_snapshot_value(scene: &Scene, method_sig_id: i32) -> Option<Value> {
    let method = scene.registry.method_sig_canonicalizer.get_model(method_sig_id.max(0) as usize)?;
    let mut value = class_snapshot_value(scene, method.get_declaring_class_id())?;
    let object = value.as_object_mut()?;
    let position = object.get("methods")?.get("id")?.as_array()?.iter().position(|id| id.as_i64() == Some(method_sig_id as i64))?;
    let methods = object.get_mut("methods")?.as_object_mut()?;
    for column in methods.values_mut() {
        if let Some(array) = column.as_array_mut() {
            if position < array.len() {
                let kept = array[position].clone();
                array.clear();
                array.push(kept);
            }
        }
    }
    if let Some(counts) = object.get_mut("counts").and_then(|counts| counts.as_object_mut()) {
        counts.insert("methods".to_string(), Value::from(1));
    }
    Some(value)
}

#[doc(alias = "dumpMethodSnapshot")]
pub fn dump_method_snapshot(scene: &Scene, method_sig_id: i32) -> Option<String> {
    method_snapshot_value(scene, method_sig_id).map(|value| value.to_string())
}

#[doc(alias = "dumpMethodSnapshotBinary")]
pub fn dump_method_snapshot_binary(scene: &Scene, method_sig_id: i32) -> Option<Vec<u8>> {
    method_snapshot_value(scene, method_sig_id).map(|value| crate::save::binary::encode(&value))
}

pub fn namespace_snapshot_value(scene: &Scene, namespace_sig_id: i32) -> Option<Value> {
    let namespace = scene.registry.namespace_sig_canonicalizer.get_model(namespace_sig_id.max(0) as usize)?;
    let class_ids: Vec<i32> = namespace.get_classes(&scene.registry).iter().map(|class| class.get_class_sig_id()).collect();
    let include_sdk = !scene
        .registry
        .file_sig_canonicalizer
        .get_model(namespace.declaring_file_id.max(0) as usize)
        .map(|file| file.project_file)
        .unwrap_or(true);
    let filter = if class_ids.is_empty() { None } else { Some(class_ids.as_slice()) };
    Some(scene_snapshot_value_filtered(scene, include_sdk, None, filter))
}

#[doc(alias = "dumpNamespaceSnapshot")]
pub fn dump_namespace_snapshot(scene: &Scene, namespace_sig_id: i32) -> Option<String> {
    namespace_snapshot_value(scene, namespace_sig_id).map(|value| value.to_string())
}

#[doc(alias = "dumpNamespaceSnapshotBinary")]
pub fn dump_namespace_snapshot_binary(scene: &Scene, namespace_sig_id: i32) -> Option<Vec<u8>> {
    namespace_snapshot_value(scene, namespace_sig_id).map(|value| crate::save::binary::encode(&value))
}

#[doc(alias = "dumpClassSnapshot")]
pub fn dump_class_snapshot(scene: &Scene, class_sig_id: i32) -> Option<String> {
    class_snapshot_value(scene, class_sig_id).map(|value| value.to_string())
}

#[doc(alias = "dumpClassSnapshotBinary")]
pub fn dump_class_snapshot_binary(scene: &Scene, class_sig_id: i32) -> Option<Vec<u8>> {
    class_snapshot_value(scene, class_sig_id).map(|value| crate::save::binary::encode(&value))
}

#[doc(alias = "dumpFileSnapshot")]
pub fn dump_file_snapshot(scene: &Scene, file_sig_id: i32) -> Option<String> {
    file_snapshot_value(scene, file_sig_id).map(|value| value.to_string())
}

#[doc(alias = "dumpFileSnapshotBinary")]
pub fn dump_file_snapshot_binary(scene: &Scene, file_sig_id: i32) -> Option<Vec<u8>> {
    file_snapshot_value(scene, file_sig_id).map(|value| crate::save::binary::encode(&value))
}

fn snapshot_from_entities(scene: &Scene, files: &[ArkFile], classes: &[ArkClass], include_sdk: bool) -> Value {
    let reg = &scene.registry;
    let methods: Vec<ArkMethod> = classes.iter().flat_map(|class| class.get_methods(reg, true)).collect();
    let fields: Vec<ArkField> = classes.iter().flat_map(|class| class.get_fields(reg)).collect();
    let file_columns = file_snapshot_columns(scene, files);
    let class_columns = class_snapshot_columns(scene, classes);
    let method_columns = method_snapshot_columns(scene, &methods);
    let field_columns = field_snapshot_columns(scene, &fields);
    let import_columns = import_snapshot_columns(files);
    let export_columns = export_snapshot_columns(files);
    json!({
        "version": 1,
        "includeSdk": include_sdk,
        "counts": {
            "files": files.len(),
            "classes": classes.len(),
            "methods": methods.len(),
            "fields": fields.len(),
            "imports": import_columns[0].len(),
            "exports": export_columns[0].len(),
        },
        "files": {
            "id": file_columns[0],
            "name": file_columns[1],
            "path": file_columns[2],
            "language": file_columns[3],
            "project": file_columns[4],
            "classCount": file_columns[5],
        },
        "classes": {
            "id": class_columns[0],
            "fileId": class_columns[1],
            "namespaceId": class_columns[2],
            "name": class_columns[3],
            "category": class_columns[4],
            "modifiers": class_columns[5],
            "decorators": class_columns[6],
            "project": class_columns[7],
        },
        "methods": {
            "id": method_columns[0],
            "classId": method_columns[1],
            "name": method_columns[2],
            "signature": method_columns[3],
            "static": method_columns[4],
            "abstract": method_columns[5],
            "generated": method_columns[6],
            "hasBody": method_columns[7],
            "blocks": method_columns[8],
            "statements": method_columns[9],
            "decorators": method_columns[10],
            "project": method_columns[11],
        },
        "fields": {
            "id": field_columns[0],
            "classId": field_columns[1],
            "name": field_columns[2],
            "type": field_columns[3],
            "static": field_columns[4],
            "decorators": field_columns[5],
        },
        "imports": {
            "fileId": import_columns[0],
            "name": import_columns[1],
            "originName": import_columns[2],
            "from": import_columns[3],
            "kind": import_columns[4],
            "kindTag": import_columns[5],
        },
        "exports": {
            "fileId": export_columns[0],
            "name": export_columns[1],
            "originName": export_columns[2],
            "from": export_columns[3],
            "clauseType": export_columns[4],
        },
    })
}

fn file_snapshot_columns(scene: &Scene, files: &[ArkFile]) -> [Vec<Value>; 6] {
    let reg = &scene.registry;
    let mut file_columns: [Vec<Value>; 6] = Default::default();
    for file in files {
        file_columns[0].push(json!(file.file_sig_id));
        file_columns[1].push(json!(file.get_name(reg)));
        file_columns[2].push(json!(file.get_absolute_file_path()));
        file_columns[3].push(json!(file.language));
        file_columns[4].push(json!(file.project_file));
        file_columns[5].push(json!(file.get_classes(reg).len() as u64));
    }
    file_columns
}

fn class_snapshot_columns(scene: &Scene, classes: &[ArkClass]) -> [Vec<Value>; 8] {
    let reg = &scene.registry;
    let mut class_columns: [Vec<Value>; 8] = Default::default();
    for class in classes {
        class_columns[0].push(json!(class.class_sig_id));
        class_columns[1].push(json!(class.declaring_file_id));
        class_columns[2].push(json!(class.declaring_namespace_sig_id));
        class_columns[3].push(json!(class.get_name(reg)));
        class_columns[4].push(json!(class.get_category()));
        class_columns[5].push(json!(class.base.get_modifiers()));
        class_columns[6].push(Value::Array(decorator_names(&class.get_decorators())));
        class_columns[7].push(json!(is_project_file(scene, class.declaring_file_id)));
    }
    class_columns
}

fn method_snapshot_columns(scene: &Scene, methods: &[ArkMethod]) -> [Vec<Value>; 12] {
    let reg = &scene.registry;
    let mut method_columns: [Vec<Value>; 12] = Default::default();
    for method in methods {
        let (blocks, statements) = method_block_stats(scene, method);
        method_columns[0].push(json!(method.get_method_sig_id()));
        method_columns[1].push(json!(method.get_declaring_class_id()));
        method_columns[2].push(json!(method.get_name(reg)));
        method_columns[3].push(json!(method.get_signature(reg).map(|signature| signature.to_string_repr(reg)).unwrap_or_default()));
        method_columns[4].push(json!(method.is_static()));
        method_columns[5].push(json!(method.base.contains_modifier(crate::model::ark_base_model::modifier_type::ABSTRACT)));
        method_columns[6].push(json!(method.is_generated()));
        method_columns[7].push(json!(method.get_body().is_some()));
        method_columns[8].push(json!(blocks));
        method_columns[9].push(json!(statements));
        method_columns[10].push(Value::Array(decorator_names(&method.get_decorators())));
        let declaring_file = reg
            .class_sig_canonicalizer
            .get_model(method.get_declaring_class_id().max(0) as usize)
            .map(|class| class.declaring_file_id)
            .unwrap_or(-1);
        method_columns[11].push(json!(is_project_file(scene, declaring_file)));
    }
    method_columns
}

fn field_snapshot_columns(scene: &Scene, fields: &[ArkField]) -> [Vec<Value>; 6] {
    let reg = &scene.registry;
    let mut field_columns: [Vec<Value>; 6] = Default::default();
    for field in fields {
        field_columns[0].push(json!(field.get_field_sig_id()));
        field_columns[1].push(json!(field.get_declaring_class_id()));
        field_columns[2].push(json!(field.get_name(reg)));
        field_columns[3].push(json!(crate::base::r#type::type_to_string(reg, field.get_type_id(reg))));
        field_columns[4].push(json!(field.is_static()));
        field_columns[5].push(Value::Array(decorator_names(&field.get_decorators())));
    }
    field_columns
}

fn import_snapshot_columns(files: &[ArkFile]) -> [Vec<Value>; 6] {
    let mut import_columns: [Vec<Value>; 6] = Default::default();
    for file in files {
        for info in file.import_infos.values() {
            import_columns[0].push(json!(file.file_sig_id));
            import_columns[1].push(json!(info.get_import_clause_name()));
            import_columns[2].push(json!(info.get_origin_name()));
            import_columns[3].push(json!(info.get_from()));
            import_columns[4].push(json!(info.get_import_type()));
            import_columns[5].push(json!(info.get_import_type_tag()));
        }
    }
    import_columns
}

fn export_snapshot_columns(files: &[ArkFile]) -> [Vec<Value>; 5] {
    let mut export_columns: [Vec<Value>; 5] = Default::default();
    for file in files {
        for info in file.export_infos.values() {
            export_columns[0].push(json!(file.file_sig_id));
            export_columns[1].push(json!(info.get_export_clause_name()));
            export_columns[2].push(json!(info.get_origin_name()));
            export_columns[3].push(json!(info.get_from()));
            export_columns[4].push(json!(info.get_export_clause_type()));
        }
    }
    export_columns
}

/// Serialises the scene snapshot with the self-describing binary encoding.
#[doc(alias = "dumpSceneSnapshotBinary")]
pub fn dump_scene_snapshot_binary(scene: &Scene, include_sdk: bool) -> Vec<u8> {
    crate::save::binary::encode(&scene_snapshot_value(scene, include_sdk))
}

#[doc(alias = "dumpSceneSnapshotFilteredBinary")]
pub fn dump_scene_snapshot_filtered_binary(scene: &Scene, include_sdk: bool, file_ids: &[i32], class_ids: &[i32]) -> Vec<u8> {
    let files = if file_ids.is_empty() { None } else { Some(file_ids) };
    let classes = if class_ids.is_empty() { None } else { Some(class_ids) };
    crate::save::binary::encode(&scene_snapshot_value_filtered(scene, include_sdk, files, classes))
}

fn call_graph_node_details(scene: &Scene, sig_id: i32) -> (String, String, String, bool) {
    let reg = &scene.registry;
    let Some(method) = reg.method_sig_canonicalizer.get_model(sig_id.max(0) as usize) else {
        return (String::new(), String::new(), String::new(), false);
    };
    let name = method.get_name(reg);
    let class_id = method.get_declaring_class_id();
    let Some(class) = reg.class_sig_canonicalizer.get_model(class_id.max(0) as usize) else {
        return (name, String::new(), String::new(), false);
    };
    let class_name = class.get_name(reg);
    let file = reg.file_sig_canonicalizer.get_model(class.declaring_file_id.max(0) as usize);
    let file_name = file.map(|file| file.get_name(reg)).unwrap_or_default();
    let is_project = file.map(|file| file.project_file).unwrap_or(false);
    (name, class_name, file_name, is_project)
}

/// Serialises a call graph as columnar arrays, optionally hiding SDK nodes.
///
/// Consumers can join `nodes.id` with `edges.caller`/`edges.callee` without
/// re-walking the model; counts are precomputed for quick sanity checks.
pub fn call_graph_snapshot_value(scene: &Scene, graph: &CallGraph, include_sdk: bool) -> Value {
    let mut node_columns: [Vec<Value>; 8] = Default::default();
    let mut included: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for node in graph.get_nodes().values() {
        if !include_sdk && node.is_sdk {
            continue;
        }
        included.insert(node.sig_id);
        let (name, class_name, file_name, is_project) = call_graph_node_details(scene, node.sig_id);
        node_columns[0].push(json!(node.sig_id));
        node_columns[1].push(json!(node.signature));
        node_columns[2].push(json!(node.kind.as_str()));
        node_columns[3].push(json!(node.is_sdk));
        node_columns[4].push(json!(name));
        node_columns[5].push(json!(class_name));
        node_columns[6].push(json!(file_name));
        node_columns[7].push(json!(is_project));
    }
    let mut edge_columns: [Vec<Value>; 4] = Default::default();
    for site in graph.get_call_sites() {
        if !included.contains(&site.caller) || !included.contains(&site.callee) {
            continue;
        }
        edge_columns[0].push(json!(site.caller));
        edge_columns[1].push(json!(site.callee));
        edge_columns[2].push(json!(site.stmt));
        edge_columns[3].push(json!(site.kind.as_str()));
    }
    let entry_count = graph.entries().len();
    let project_nodes = node_columns[7].iter().filter(|value| value.as_bool().unwrap_or(false)).count();
    let json_value = json!({
        "nodes": {
            "id": node_columns[0],
            "signature": node_columns[1],
            "kind": node_columns[2],
            "is_sdk": node_columns[3],
            "name": node_columns[4],
            "class": node_columns[5],
            "file": node_columns[6],
            "is_project": node_columns[7],
        },
        "edges": {
            "caller": edge_columns[0],
            "callee": edge_columns[1],
            "stmt": edge_columns[2],
            "kind": edge_columns[3],
        },
        "counts": {
            "nodes": node_columns[0].len(),
            "edges": edge_columns[0].len(),
            "entries": entry_count,
            "sdk_nodes": graph.sdk_node_count(),
            "project_nodes": project_nodes,
        },
    });
    json_value
}

/// Serialises a call graph snapshot with the self-describing binary encoding.
#[doc(alias = "dumpCallGraphSnapshotBinary")]
pub fn dump_call_graph_snapshot_binary(scene: &Scene, graph: &CallGraph, include_sdk: bool) -> Vec<u8> {
    crate::save::binary::encode(&call_graph_snapshot_value(scene, graph, include_sdk))
}

#[doc(alias = "dumpCallGraphSnapshot")]
pub fn dump_call_graph_snapshot(scene: &Scene, graph: &CallGraph, include_sdk: bool) -> String {
    call_graph_snapshot_value(scene, graph, include_sdk).to_string()
}

/// Serialises pointer-analysis results as columnar arrays.
///
/// `methods` lists every method that owns at least one non-empty points-to
/// set, `locals` indexes those sets, and `points_to` stores the sets in CSR
/// form (`offsets[i]..offsets[i + 1]` slices of `nodes`).
pub fn pta_snapshot_value(scene: &Scene, analysis: &PointerAnalysis, include_sdk: bool) -> Value {
    let reg = &scene.registry;
    let pag = analysis.pag();
    let mut nodes_by_value: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
    for node in pag.nodes() {
        if let Some(value_id) = node.value.value_id() {
            nodes_by_value.entry(value_id).or_default().push(node.id);
        }
    }
    let mut method_columns: [Vec<Value>; 5] = Default::default();
    let mut method_seen: std::collections::HashSet<i32> = std::collections::HashSet::new();
    let mut local_columns: [Vec<Value>; 4] = Default::default();
    let mut offsets: Vec<Value> = vec![json!(0u64)];
    let mut points_to_nodes: Vec<Value> = Vec::new();
    for method in scene.get_all_methods() {
        let Some(sig_id) = method.get_method_sig_id() else {
            continue;
        };
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let class_id = method.get_declaring_class_id();
        let class = reg.class_sig_canonicalizer.get_model(class_id.max(0) as usize);
        let file = class.and_then(|class| reg.file_sig_canonicalizer.get_model(class.declaring_file_id.max(0) as usize));
        let is_project = file.map(|file| file.project_file).unwrap_or(false);
        if !include_sdk && !is_project {
            continue;
        }
        let mut pending: Vec<(String, u32, Vec<i32>)> = Vec::new();
        for (local_name, local_id) in body.get_locals().iter(&scene.ir_arena.strings) {
            let mut targets: Vec<i32> = Vec::new();
            let nodes = nodes_by_value.get(local_id).map(Vec::as_slice).unwrap_or_default();
            for node in nodes.iter().filter_map(|node_id| pag.get_node(*node_id)) {
                targets.extend(node.get_point_to().iter_items());
            }
            if targets.is_empty() {
                continue;
            }
            targets.sort_unstable();
            targets.dedup();
            pending.push((local_name.to_string(), *local_id, targets));
        }
        if pending.is_empty() {
            continue;
        }
        if method_seen.insert(sig_id as i32) {
            method_columns[0].push(json!(sig_id as i32));
            method_columns[1].push(json!(method.get_name(reg)));
            method_columns[2].push(json!(class.map(|class| class.get_name(reg)).unwrap_or_default()));
            method_columns[3].push(json!(file.map(|file| file.get_name(reg)).unwrap_or_default()));
            method_columns[4].push(json!(is_project));
        }
        let mut cursor = offsets.last().and_then(|value| value.as_u64()).unwrap_or(0);
        for (local_name, local_id, targets) in pending {
            local_columns[0].push(json!(sig_id as i32));
            local_columns[1].push(json!(local_name));
            local_columns[2].push(json!(local_id));
            local_columns[3].push(json!(targets.len() as u64));
            cursor += targets.len() as u64;
            offsets.push(json!(cursor));
            points_to_nodes.extend(targets.into_iter().map(|node| json!(node as i64)));
        }
    }
    let json_value = json!({
        "methods": {
            "id": method_columns[0],
            "name": method_columns[1],
            "class": method_columns[2],
            "file": method_columns[3],
            "is_project": method_columns[4],
        },
        "locals": {
            "method": local_columns[0],
            "name": local_columns[1],
            "id": local_columns[2],
            "pts_count": local_columns[3],
        },
        "points_to": {
            "offsets": offsets,
            "nodes": points_to_nodes,
        },
        "counts": {
            "methods": method_columns[0].len(),
            "locals": local_columns[0].len(),
            "points_to": points_to_nodes.len(),
            "pag_nodes": pag.node_count(),
            "pag_edges": pag.edges().len(),
            "iterations": analysis.stat().iter_times,
            "processed_addr": analysis.stat().processed_addr,
            "processed_copy": analysis.stat().processed_copy,
            "processed_this": analysis.stat().processed_this,
            "processed_load": analysis.stat().processed_load,
            "processed_write": analysis.stat().processed_write,
        },
    });
    json_value
}

/// Serialises a pointer-analysis snapshot with the self-describing binary encoding.
#[doc(alias = "dumpPtaSnapshotBinary")]
pub fn dump_pta_snapshot_binary(scene: &Scene, analysis: &PointerAnalysis, include_sdk: bool) -> Vec<u8> {
    crate::save::binary::encode(&pta_snapshot_value(scene, analysis, include_sdk))
}

#[doc(alias = "dumpPtaSnapshot")]
pub fn dump_pta_snapshot(scene: &Scene, analysis: &PointerAnalysis, include_sdk: bool) -> String {
    pta_snapshot_value(scene, analysis, include_sdk).to_string()
}
