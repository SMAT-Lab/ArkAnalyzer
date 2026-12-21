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
use crate::scene::Scene;

pub(crate) fn expand_export_all(scene: &mut Scene) {
    let files: Vec<crate::model::ark_file::ArkFile> = scene.get_files();
    for file in files {
        let mut additions: Vec<crate::model::ark_export::ExportInfo> = Vec::new();
        let mut expanded = false;
        for info in file.export_infos.values() {
            if !info.get_export_clause_name().starts_with(crate::base::names::source::TEMP_EXPORT_ALL_PREFIX) {
                continue;
            }
            expanded = true;
            let Some(from) = info.get_from().map(|value| value.to_string()) else {
                continue;
            };
            let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(&scene.registry, &file, &from) else {
                continue;
            };
            collect_export_all_additions(&file, &target, &mut additions);
        }
        if !expanded {
            continue;
        }
        if let Some(mut model) = scene.registry.file_sig_canonicalizer.get_model(file.get_file_sig_id().max(0) as usize).cloned() {
            let map = std::sync::Arc::make_mut(&mut model.export_infos);
            // TS removes the temporary `%*n` export entries after expanding them, so the
            // copied entries take their place in export order instead of leaving a stub.
            map.retain(|key, _| !key.starts_with(crate::base::names::source::TEMP_EXPORT_ALL_PREFIX));
            for addition in additions {
                let key = addition.export_clause_name.clone();
                map.insert(key, addition);
            }
            scene.registry.register_file(file.get_file_sig_id(), model);
        }
    }
}

fn collect_export_all_additions(file: &crate::model::ark_file::ArkFile, target: &crate::model::ark_file::ArkFile, additions: &mut Vec<crate::model::ark_export::ExportInfo>) {
    // TS expandTempExportAll copies every non-default, non-temporary export of the
    // target file (classes, locals, aliases, ...), skipping only names the declaring
    // file already exports directly.
    for nested in target.export_infos.values() {
        let name = nested.get_export_clause_name();
        if name == crate::base::names::source::DEFAULT || name.starts_with(crate::base::names::source::TEMP_EXPORT_ALL_PREFIX) {
            continue;
        }
        if file.export_infos.get(name).is_some_and(|existing| existing.get_from().is_none()) {
            continue;
        }
        // TS `expandTempExportAll` adds the target file's ExportInfo object unchanged
        // (it keeps a nested re-export's `from`, and its declaring file stays the target);
        // only the temporary `%*n` entry itself is removed.
        additions.push(nested.clone());
    }
}

fn resolve_export_alias(scene: &Scene, class_id: u32, origin_name: &str) -> Option<crate::model::ark_signature::ClassSignature> {
    if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_id as usize) {
        return Some(signature);
    }
    let class = find_class_by_name(scene, origin_name)?;
    scene.registry.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)
}

pub(crate) fn resolve_export_aliases(scene: &mut Scene) {
    let mut aliases = std::collections::HashMap::new();
    for file in scene.get_files() {
        for info in file.export_infos.values() {
            let Some(crate::model::ark_export::ExportRef::Class(class_id)) = info.ark_export else {
                continue;
            };
            let origin = info.get_origin_name();
            if info.export_clause_name == origin {
                continue;
            }
            let Some(signature) = resolve_export_alias(scene, class_id, &origin) else {
                continue;
            };
            aliases.insert(info.export_clause_name.clone(), signature);
        }
    }
    if aliases.is_empty() {
        return;
    }
    for id in 0..scene.registry.temp_class_sig_canonicalizer.len() {
        let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(id) else {
            continue;
        };
        if let Some(target) = aliases.get(signature.class_name.as_str()) {
            if let Some(slot) = scene.registry.temp_class_sig_canonicalizer.get_mut(id) {
                *slot = target.clone();
            }
        }
    }
}

pub(in crate::inference) fn resolve_local_export_types(scene: &mut Scene) {
    let files: Vec<crate::model::ark_file::ArkFile> = scene.get_files();
    for file in files {
        let Some(default_class) = file.get_default_class(&scene.registry) else {
            continue;
        };
        let Some(default_method_sig_id) = default_class.default_method_sig_id else {
            continue;
        };
        let locals: std::collections::HashSet<String> = match scene.registry.method_sig_canonicalizer.get_model(default_method_sig_id as usize).and_then(|method| method.get_body()) {
            Some(body) => body.get_locals().keys(&scene.ir_arena.strings).map(str::to_string).collect(),
            None => continue,
        };
        // TS's IRInference.inferExportInfos resolves each unresolved local clause through
        // findArkExportInFile: namespace -> alias -> class -> default-class method -> local.
        let default_body_alias_names: std::collections::HashSet<String> = scene
            .registry
            .method_sig_canonicalizer
            .get_model(default_method_sig_id as usize)
            .and_then(|method| method.get_body())
            .and_then(|body| body.alias_type_map.as_ref())
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        let mut updated: Vec<crate::model::ark_export::ExportInfo> = Vec::new();
        for info in file.get_export_infos() {
            if info.get_export_clause_type() != crate::model::ark_export::export_type::UNKNOWN || info.get_from().is_some() || info.ark_export.is_some() {
                continue;
            }
            let origin = info.get_origin_name();
            let mut next = info.clone();
            let namespace = file.get_namespaces(&scene.registry).into_iter().find(|namespace| namespace.get_name(&scene.registry) == origin);
            if let Some(namespace) = namespace {
                next.ark_export = Some(crate::model::ark_export::ExportRef::Namespace(namespace.get_namespace_sig_id() as u32));
                next.set_export_clause_type(crate::model::ark_export::export_type::NAME_SPACE);
            } else if default_body_alias_names.contains(&origin) {
                // TS returns the AliasType (ExportType.TYPE) for an alias defined in the
                // default method; Rust's ExportRef has no alias arm, so only the clause type
                // changes (ark_export stays unset just like before this pass).
                next.set_export_clause_type(crate::model::ark_export::export_type::TYPE);
            } else if let Some(class) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(&scene.registry, &file, &origin) {
                next.ark_export = Some(crate::model::ark_export::ExportRef::Class(class.get_class_sig_id() as u32));
                next.set_export_clause_type(crate::model::ark_export::export_type::CLASS);
            } else if let Some(method_id) = default_class
                .get_method_with_name(&scene.registry, &origin)
                .or_else(|| default_class.get_static_method_with_name(&scene.registry, &origin))
                .and_then(|method| method.get_method_sig_id())
            {
                next.ark_export = Some(crate::model::ark_export::ExportRef::Method(method_id));
                next.set_export_clause_type(crate::model::ark_export::export_type::METHOD);
            } else if locals.contains(&origin) {
                next.ark_export = Some(crate::model::ark_export::ExportRef::Local(scene.ir_arena.intern_shared(&origin)));
                next.set_export_clause_type(crate::model::ark_export::export_type::LOCAL);
            } else {
                continue;
            }
            updated.push(next);
        }
        if updated.is_empty() {
            continue;
        }
        if let Some(mut model) = scene.registry.file_sig_canonicalizer.get_model(file.get_file_sig_id() as usize).cloned() {
            for info in updated {
                model.add_export_info(info);
            }
            scene.registry.register_file(file.get_file_sig_id(), model);
        }
    }
}
