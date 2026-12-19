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

//! ArkFile bindings.

use napi_derive::napi;

use crate::convert::source::{ExportDto, ImportDto, export_dto, import_dto};
use crate::error::{guard, not_found};
use crate::shared::{SharedScene, with_scene, with_scene_ref};

#[napi]
pub struct NativeFile {
    pub(crate) scene: SharedScene,
    pub(crate) id: i32,
}

#[napi]
impl NativeFile {
    #[napi(getter)]
    pub fn id(&self) -> i32 {
        self.id
    }

    #[napi(js_name = "getProjectName")]
    pub fn get_project_name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getProjectName", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_file_signature(&scene.registry).project_name.clone())
            })
        })
    }

    #[napi(js_name = "getFileJsDoc")]
    pub fn get_file_jsdoc(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getFileJsDoc", move || with_scene(&scene, |scene| Ok(arkanalyzer::file_jsdoc_json(scene, id))))
    }

    #[napi(getter)]
    pub fn name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.name", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_name(&scene.registry))
            })
        })
    }

    #[napi(getter)]
    pub fn path(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.path", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_absolute_file_path().to_string())
            })
        })
    }

    #[napi(getter)]
    pub fn project_dir(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.projectDir", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_project_dir().to_string())
            })
        })
    }

    #[napi(getter)]
    pub fn language(&self) -> napi::Result<i32> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.language", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_language())
            })
        })
    }

    #[napi(js_name = "isProjectFile")]
    pub fn is_project_file(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.isProjectFile", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.is_project_file())
            })
        })
    }

    #[napi(js_name = "getCode")]
    pub fn get_code(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getCode", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.load_code().unwrap_or_default())
            })
        })
    }

    #[napi(js_name = "getLineStarts")]
    pub fn get_line_starts(&self) -> napi::Result<Vec<u32>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getLineStarts", move || with_scene_ref(&scene, |scene| Ok(crate::convert::position::line_starts(scene, id))))
    }

    #[napi(js_name = "getClasses")]
    pub fn get_classes(&self) -> napi::Result<Vec<crate::api::class::NativeClass>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("file.getClasses", move || {
            with_scene_ref(&scene_handle, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                let mut classes: Vec<crate::api::class::NativeClass> = file
                    .get_classes(&scene.registry)
                    .iter()
                    .map(|class| crate::api::class::NativeClass {
                        scene: scene_handle.clone(),
                        id: class.get_class_sig_id(),
                    })
                    .collect();
                collect_file_classes(&scene_handle, scene, file, &mut classes);
                Ok(classes)
            })
        })
    }

    #[napi(js_name = "getClassesDirectly")]
    pub fn get_classes_directly(&self) -> napi::Result<Vec<crate::api::class::NativeClass>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("file.getClassesDirectly", move || {
            with_scene_ref(&scene_handle, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file
                    .get_classes(&scene.registry)
                    .iter()
                    .map(|class| crate::api::class::NativeClass {
                        scene: scene_handle.clone(),
                        id: class.get_class_sig_id(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getNamespaces")]
    pub fn get_namespaces(&self) -> napi::Result<Vec<crate::api::namespace::NativeNamespace>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("file.getNamespaces", move || {
            with_scene_ref(&scene_handle, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                let mut namespaces = Vec::new();
                collect_file_namespaces(&scene_handle, scene, file, &mut namespaces);
                Ok(namespaces)
            })
        })
    }

    #[napi(js_name = "getDefaultClass")]
    pub fn get_default_class(&self) -> napi::Result<Option<crate::api::class::NativeClass>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("file.getDefaultClass", move || {
            with_scene_ref(&scene_handle, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_default_class(&scene.registry).map(|class| crate::api::class::NativeClass {
                    scene: scene_handle.clone(),
                    id: class.get_class_sig_id(),
                }))
            })
        })
    }

    #[napi(js_name = "getClassWithName")]
    pub fn get_class_with_name(&self, name: String) -> napi::Result<Option<crate::api::class::NativeClass>> {
        for class in self.get_classes()? {
            if class.name()? == name {
                return Ok(Some(class));
            }
        }
        Ok(None)
    }

    #[napi(js_name = "getNamespaceWithName")]
    pub fn get_namespace_with_name(&self, name: String) -> napi::Result<Option<crate::api::namespace::NativeNamespace>> {
        for namespace in self.get_namespaces()? {
            if namespace.name()? == name {
                return Ok(Some(namespace));
            }
        }
        Ok(None)
    }

    #[napi(js_name = "getMethodWithName")]
    pub fn get_method_with_name(&self, name: String) -> napi::Result<Option<crate::api::method::NativeMethod>> {
        for class in self.get_classes()? {
            if let Some(method) = class.get_method_with_name(name.clone())? {
                return Ok(Some(method));
            }
        }
        Ok(None)
    }

    #[napi(js_name = "getImports")]
    pub fn get_imports(&self) -> napi::Result<Vec<ImportDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getImports", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_import_infos().iter().map(|info| import_dto(&scene.registry, info)).collect())
            })
        })
    }

    #[napi(js_name = "getExports")]
    pub fn get_exports(&self) -> napi::Result<Vec<ExportDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getExports", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file.get_export_infos().iter().map(|info| export_dto(info, &scene.registry)).collect())
            })
        })
    }

    #[napi(js_name = "getImportInfoBy")]
    pub fn get_import_info_by(&self, name: String) -> napi::Result<Option<ImportDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getImportInfoBy", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file
                    .get_import_infos()
                    .iter()
                    .find(|info| info.get_import_clause_name() == name)
                    .map(|info| import_dto(&scene.registry, info)))
            })
        })
    }

    #[napi(js_name = "getExportInfoBy")]
    pub fn get_export_info_by(&self, name: String) -> napi::Result<Option<ExportDto>> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("file.getExportInfoBy", move || {
            with_scene_ref(&scene, |scene| {
                let file = scene
                    .registry
                    .file_sig_canonicalizer
                    .get_model(id.max(0) as usize)
                    .ok_or_else(|| not_found(format!("file not found: {id}")))?;
                Ok(file
                    .get_export_infos()
                    .iter()
                    .find(|info| info.get_export_clause_name() == name)
                    .map(|info| export_dto(info, &scene.registry)))
            })
        })
    }
}

fn collect_file_classes(scene_handle: &SharedScene, scene: &arkanalyzer::Scene, file: &arkanalyzer::ArkFile, classes: &mut Vec<crate::api::class::NativeClass>) {
    for namespace in file.get_namespaces(&scene.registry) {
        crate::api::scene::collect_namespace_classes(scene_handle, scene, &namespace, classes);
    }
}

fn collect_file_namespaces(scene_handle: &SharedScene, scene: &arkanalyzer::Scene, file: &arkanalyzer::ArkFile, namespaces: &mut Vec<crate::api::namespace::NativeNamespace>) {
    for namespace in file.get_namespaces(&scene.registry) {
        crate::api::scene::collect_namespaces(scene_handle, scene, &namespace, namespaces);
    }
}
