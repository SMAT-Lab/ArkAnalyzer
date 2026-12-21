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

use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag_builder::ExternalScopeResolver;
use crate::scene::Scene;

pub(super) struct GlueExternalResolver<'a> {
    pub(super) scene: &'a Scene,
}

fn local_name(value: &PagValue) -> Option<String> {
    match value {
        PagValue::Local { name, .. } if name != "this" => Some(name.clone()),
        _ => None,
    }
}

pub(super) fn default_local_in(scene: &Scene, file_id: i32, name: &str) -> Option<PagValue> {
    let file = scene.get_file(file_id)?;
    let default_class = scene.get_class(file.default_class_id)?;
    for method in default_class.get_methods(&scene.registry, false) {
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        if !method.get_name(&scene.registry).contains("%dflt") {
            continue;
        }
        if let Some(local_id) = body.get_locals().get(&scene.ir_arena.strings, name).copied() {
            return Some(PagValue::Local {
                value_id: local_id,
                name: name.to_string(),
            });
        }
    }
    None
}

pub(super) fn single_default_local(scene: &Scene, file_id: i32) -> Option<PagValue> {
    let file = scene.get_file(file_id)?;
    let default_class = scene.get_class(file.default_class_id)?;
    for method in default_class.get_methods(&scene.registry, false) {
        if !method.get_name(&scene.registry).contains("%dflt") {
            continue;
        }
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let candidates: Vec<&str> = body.get_locals().keys(&scene.ir_arena.strings).filter(|name| *name != "this" && !name.starts_with('%')).collect();
        if candidates.len() == 1 {
            let name = candidates[0].to_string();
            let local_id = *body.get_locals().get(&scene.ir_arena.strings, name.as_str())?;
            return Some(PagValue::Local { value_id: local_id, name });
        }
    }
    None
}

pub(super) fn resolve_import_file(scene: &Scene, from: &str) -> Option<crate::model::ark_file::ArkFile> {
    let stem = from.strip_prefix("./").unwrap_or(from);
    let stem = stem.trim_end_matches(".ts").trim_end_matches(".ets");
    let candidates = [format!("/{stem}.ts"), format!("/{stem}.ets"), format!("/{stem}/index.ts")];
    scene
        .get_files()
        .into_iter()
        .find(|file| candidates.iter().any(|candidate| file.absolute_file_path.ends_with(candidate)))
}

fn namespace_local_in(scene: &Scene, namespace_sig_id: i32, name: &str) -> Option<PagValue> {
    let namespace = scene.get_namespace(namespace_sig_id)?;
    let default_class = namespace.get_default_class(&scene.registry)?;
    for method in default_class.get_methods(&scene.registry, false) {
        if !method.get_name(&scene.registry).contains("%dflt") {
            continue;
        }
        if let Some(local_id) = method.body.as_ref().and_then(|body| body.get_locals().get(&scene.ir_arena.strings, name)).copied() {
            return Some(PagValue::Local {
                value_id: local_id,
                name: name.to_string(),
            });
        }
    }
    None
}

fn default_method_local(scene: &Scene, value: &PagValue, func_id: u32) -> Option<PagValue> {
    let name = local_name(value)?;
    let method = scene.get_method(func_id)?;
    let class = scene.get_class(method.get_declaring_class_id())?;
    let mut namespace_sig_id = class.get_declaring_namespace_sig_id();
    while let Some(id) = namespace_sig_id {
        if let Some(local) = namespace_local_in(scene, id, &name) {
            return Some(local);
        }
        namespace_sig_id = scene.get_namespace(id).and_then(|namespace| namespace.get_declaring_namespace_sig_id());
    }
    let file = scene.get_file(class.get_declaring_file_id())?;
    default_local_in(scene, file.file_sig_id, &name)
}

impl ExternalScopeResolver for GlueExternalResolver<'_> {
    fn default_method_source(&self, value: &PagValue, func_id: u32) -> Option<PagValue> {
        default_method_local(self.scene, value, func_id)
    }

    fn export_source(&self, value: &PagValue, func_id: u32) -> Option<PagValue> {
        let name = local_name(value)?;
        let method = self.scene.get_method(func_id)?;
        let class = self.scene.get_class(method.get_declaring_class_id())?;
        let file = self.scene.get_file(class.get_declaring_file_id())?;
        let import = file.import_infos.get(name.as_str())?;
        if let Some(export) = import.lazy_export_info.as_ref() {
            if let Some(crate::model::ark_export::ExportRef::Local(exported_name)) = export.ark_export.as_ref() {
                return default_local_in(self.scene, export.declaring_file_id, exported_name);
            }
        }
        let target = resolve_import_file(self.scene, import.import_from.as_deref()?)?;
        if let Some(local) = default_local_in(self.scene, target.file_sig_id, &import.get_origin_name()) {
            return Some(local);
        }
        if let Some(local) = target
            .export_infos
            .values()
            .filter(|export| export.export_clause_name == "default" || export.export_clause_name == import.get_origin_name())
            .find_map(|export| default_local_in(self.scene, target.file_sig_id, &export.get_origin_name()))
        {
            return Some(local);
        }
        if let Some(local) = single_default_local(self.scene, target.file_sig_id) {
            return Some(local);
        }
        default_local_in(self.scene, target.file_sig_id, &name)
    }
}
