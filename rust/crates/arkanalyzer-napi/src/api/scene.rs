//! Scene lifecycle and query bindings.

use arkanalyzer::{Scene, SceneConfig, build_scene_config_from_project, dump_file_to_ir};
use napi::bindgen_prelude::AsyncTask;
use napi_derive::napi;

use crate::convert::TypeDto;
use crate::convert::source::{DiagnosticDto, diagnostics_dto};
use crate::convert::r#type::type_dto;
use crate::error::{from_ark_error, guard, not_found};
use crate::handles::HandleDto;
use crate::shared::{SharedScene, with_scene, with_scene_ref};

pub struct BuildTask {
    scene: SharedScene,
    project: String,
    ohos_sdk_home: Option<String>,
}

impl napi::Task for BuildTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> napi::Result<()> {
        let config = build_scene_config_from_project(&self.project, self.ohos_sdk_home.as_deref(), None);
        let mut guard = self.scene.lock().map_err(|_| crate::error::lock_poisoned())?;
        guard.build_scene_from_project_dir(&config);
        Ok(())
    }

    fn resolve(&mut self, _env: napi::Env, _output: ()) -> napi::Result<()> {
        Ok(())
    }
}

#[napi]
pub struct NativeScene {
    pub(crate) inner: SharedScene,
}

impl Default for NativeScene {
    fn default() -> Self {
        Self::new()
    }
}

#[napi]
impl NativeScene {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(Scene::new())),
        }
    }

    #[napi(js_name = "buildSceneFromProjectDir")]
    pub fn build_scene_from_project_dir(&self, project: String, ohos_sdk_home: Option<String>) -> napi::Result<()> {
        let scene = self.inner.clone();
        guard("buildSceneFromProjectDir", move || {
            let config = build_scene_config_from_project(&project, ohos_sdk_home.as_deref(), None);
            with_scene(&scene, |scene| {
                scene.build_scene_from_project_dir(&config);
                Ok(())
            })
        })
    }

    #[napi(js_name = "buildSceneFromProjectDirAsync")]
    pub fn build_scene_from_project_dir_async(&self, project: String, ohos_sdk_home: Option<String>) -> AsyncTask<BuildTask> {
        AsyncTask::new(BuildTask {
            scene: self.inner.clone(),
            project,
            ohos_sdk_home,
        })
    }

    #[napi(js_name = "buildSceneFromConfig")]
    pub fn build_scene_from_config(&self, config_path: String) -> napi::Result<()> {
        let scene = self.inner.clone();
        guard("buildSceneFromConfig", move || {
            let mut config = SceneConfig::new(None);
            config.try_build_from_json(&config_path).map_err(from_ark_error)?;
            with_scene(&scene, |scene| {
                scene.build_scene_from_project_dir(&config);
                Ok(())
            })
        })
    }

    #[napi(js_name = "inferTypes")]
    pub fn infer_types(&self, times: Option<u32>) -> napi::Result<()> {
        let scene = self.inner.clone();
        guard("inferTypes", move || {
            with_scene(&scene, |scene| {
                scene.infer_types(times.unwrap_or(1).max(1));
                Ok(())
            })
        })
    }

    #[napi(getter)]
    pub fn file_count(&self) -> napi::Result<u32> {
        with_scene_ref(&self.inner, |scene| Ok(scene.registry.file_sig_canonicalizer.size() as u32))
    }

    #[napi(js_name = "projectFileNames")]
    pub fn project_file_names(&self) -> napi::Result<Vec<String>> {
        with_scene_ref(&self.inner, |scene| Ok(scene.get_files().iter().map(|file| file.get_name(&scene.registry)).collect()))
    }

    #[napi(js_name = "sdkFileNames")]
    pub fn sdk_file_names(&self) -> napi::Result<Vec<String>> {
        with_scene_ref(&self.inner, |scene| {
            let mut names = Vec::new();
            let boundary = scene.registry.first_project_file_sig_id().max(0);
            for id in 0..boundary {
                if let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id as usize) {
                    names.push(file.get_name(&scene.registry));
                }
            }
            Ok(names)
        })
    }

    #[napi(js_name = "getFiles")]
    pub fn get_files(&self) -> napi::Result<Vec<crate::api::file::NativeFile>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(scene
                .get_files()
                .iter()
                .map(|file| crate::api::file::NativeFile {
                    scene: self.inner.clone(),
                    id: file.get_file_sig_id(),
                })
                .collect())
        })
    }

    #[napi(js_name = "getSdkFiles")]
    pub fn get_sdk_files(&self) -> napi::Result<Vec<crate::api::file::NativeFile>> {
        with_scene_ref(&self.inner, |scene| {
            let mut files = Vec::new();
            let boundary = scene.registry.first_project_file_sig_id().max(0);
            for id in 0..boundary {
                if scene.registry.file_sig_canonicalizer.get_model(id as usize).is_some() {
                    files.push(crate::api::file::NativeFile { scene: self.inner.clone(), id });
                }
            }
            Ok(files)
        })
    }

    #[napi(js_name = "getFileById")]
    pub fn get_file_by_id(&self, id: i32) -> napi::Result<Option<crate::api::file::NativeFile>> {
        with_scene_ref(&self.inner, |scene| {
            if id < 0 || scene.registry.file_sig_canonicalizer.get_model(id as usize).is_none() {
                return Ok(None);
            }
            Ok(Some(crate::api::file::NativeFile { scene: self.inner.clone(), id }))
        })
    }

    #[napi(js_name = "getFileByPath")]
    pub fn get_file_by_path(&self, path: String) -> napi::Result<Option<crate::api::file::NativeFile>> {
        with_scene_ref(&self.inner, |scene| {
            let mut target = path.replace('\\', "/");
            if let Ok(canonical) = std::fs::canonicalize(&path) {
                target = canonical.to_string_lossy().to_string().replace('\\', "/");
            }
            for id in 0..scene.registry.file_sig_canonicalizer.size() {
                let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id) else {
                    continue;
                };
                let file_path = file.get_absolute_file_path().replace('\\', "/");
                if file_path == target || file_path.ends_with(&target) {
                    return Ok(Some(crate::api::file::NativeFile {
                        scene: self.inner.clone(),
                        id: id as i32,
                    }));
                }
            }
            Ok(None)
        })
    }

    #[napi(js_name = "getFileByName")]
    pub fn get_file_by_name(&self, name: String) -> napi::Result<Option<crate::api::file::NativeFile>> {
        with_scene_ref(&self.inner, |scene| {
            for id in 0..scene.registry.file_sig_canonicalizer.size() {
                let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id) else {
                    continue;
                };
                if file.get_name(&scene.registry) == name {
                    return Ok(Some(crate::api::file::NativeFile {
                        scene: self.inner.clone(),
                        id: id as i32,
                    }));
                }
            }
            Ok(None)
        })
    }

    #[napi(js_name = "getClasses")]
    pub fn get_classes(&self) -> napi::Result<Vec<crate::api::class::NativeClass>> {
        with_scene_ref(&self.inner, |scene| {
            let mut classes = Vec::new();
            for file in scene.get_files() {
                for class in file.get_classes(&scene.registry) {
                    classes.push(crate::api::class::NativeClass {
                        scene: self.inner.clone(),
                        id: class.get_class_sig_id(),
                    });
                }
                for namespace in file.get_namespaces(&scene.registry) {
                    collect_namespace_classes(&self.inner, scene, &namespace, &mut classes);
                }
            }
            Ok(classes)
        })
    }

    #[napi(js_name = "getNamespaces")]
    pub fn get_namespaces(&self) -> napi::Result<Vec<crate::api::namespace::NativeNamespace>> {
        with_scene_ref(&self.inner, |scene| {
            let mut namespaces = Vec::new();
            for file in scene.get_files() {
                for namespace in file.get_namespaces(&scene.registry) {
                    collect_namespaces(&self.inner, scene, &namespace, &mut namespaces);
                }
            }
            Ok(namespaces)
        })
    }

    #[napi(js_name = "getClassWithName")]
    pub fn get_class_with_name(&self, name: String) -> napi::Result<Option<crate::api::class::NativeClass>> {
        let classes = self.get_classes()?;
        for class in classes {
            if class.name()? == name {
                return Ok(Some(class));
            }
        }
        Ok(None)
    }

    #[napi(js_name = "getNamespaceWithName")]
    pub fn get_namespace_with_name(&self, name: String) -> napi::Result<Option<crate::api::namespace::NativeNamespace>> {
        let namespaces = self.get_namespaces()?;
        for namespace in namespaces {
            if namespace.name()? == name {
                return Ok(Some(namespace));
            }
        }
        Ok(None)
    }

    #[napi(js_name = "getMethodWithName")]
    pub fn get_method_with_name(&self, name: String) -> napi::Result<Option<crate::api::method::NativeMethod>> {
        let classes = self.get_classes()?;
        for class in classes {
            if let Some(method) = class.get_method_with_name(name.clone())? {
                return Ok(Some(method));
            }
        }
        Ok(None)
    }

    #[napi(js_name = "getType")]
    pub fn get_type(&self, type_id: u32) -> napi::Result<TypeDto> {
        with_scene_ref(&self.inner, |scene| Ok(type_dto(scene, type_id)))
    }

    #[napi(js_name = "getHandle")]
    pub fn get_handle(&self, kind: u32, id: i32) -> napi::Result<HandleDto> {
        Ok(HandleDto {
            scene: 0,
            kind,
            id,
            message: crate::handles::kind_name(kind).to_string(),
        })
    }

    #[napi(js_name = "dumpFileToIr")]
    pub fn dump_file_to_ir(&self, id: i32) -> napi::Result<String> {
        with_scene(&self.inner, |scene| {
            let file = scene
                .registry
                .file_sig_canonicalizer
                .get_model(id.max(0) as usize)
                .cloned()
                .ok_or_else(|| not_found(format!("file not found: {id}")))?;
            Ok(dump_file_to_ir(scene, &file))
        })
    }

    #[napi(js_name = "dumpProjectText")]
    pub fn dump_project_text(&self) -> napi::Result<String> {
        with_scene(&self.inner, |scene| Ok(arkanalyzer::dump_project_text(scene)))
    }

    #[napi(js_name = "buildCallGraph")]
    pub fn build_call_graph(&self, algorithm: Option<String>, whole_project: Option<bool>, entries: Option<Vec<u32>>) -> napi::Result<String> {
        with_scene_ref(&self.inner, |scene| Ok(build_graph(scene, algorithm, whole_project, entries)?.dump_json()))
    }

    #[napi(js_name = "buildCallGraphDot")]
    pub fn build_call_graph_dot(&self, algorithm: Option<String>, whole_project: Option<bool>, entries: Option<Vec<u32>>) -> napi::Result<String> {
        with_scene_ref(&self.inner, |scene| Ok(build_graph(scene, algorithm, whole_project, entries)?.dump_dot()))
    }

    #[napi(js_name = "dumpProjectJson")]
    pub fn dump_project_json(&self) -> napi::Result<String> {
        with_scene(&self.inner, |scene| Ok(arkanalyzer::dump_scene_to_json(scene)))
    }

    #[napi(js_name = "takeDiagnostics")]
    pub fn take_diagnostics(&self) -> napi::Result<Vec<DiagnosticDto>> {
        with_scene_ref(&self.inner, |scene| Ok(diagnostics_dto(scene)))
    }

    #[napi(js_name = "clear")]
    pub fn clear(&self) -> napi::Result<()> {
        with_scene(&self.inner, |scene| {
            scene.clear();
            Ok(())
        })
    }
}

pub(crate) fn collect_namespace_classes(scene_handle: &SharedScene, scene: &Scene, namespace: &arkanalyzer::ArkNamespace, out: &mut Vec<crate::api::class::NativeClass>) {
    for class in namespace.get_classes(&scene.registry) {
        out.push(crate::api::class::NativeClass {
            scene: scene_handle.clone(),
            id: class.get_class_sig_id(),
        });
    }
    for child in namespace.get_namespaces(&scene.registry) {
        collect_namespace_classes(scene_handle, scene, &child, out);
    }
}

pub(crate) fn collect_namespaces(scene_handle: &SharedScene, scene: &Scene, namespace: &arkanalyzer::ArkNamespace, out: &mut Vec<crate::api::namespace::NativeNamespace>) {
    out.push(crate::api::namespace::NativeNamespace {
        scene: scene_handle.clone(),
        id: namespace.get_namespace_sig_id(),
    });
    for child in namespace.get_namespaces(&scene.registry) {
        collect_namespaces(scene_handle, scene, &child, out);
    }
}

fn build_graph(scene: &Scene, algorithm: Option<String>, whole_project: Option<bool>, entries: Option<Vec<u32>>) -> napi::Result<arkanalyzer::CallGraph> {
    let algorithm = algorithm.unwrap_or_else(|| "rta".to_string());
    match algorithm.as_str() {
        "cha" => Ok(arkanalyzer::build_call_graph(scene)),
        "rta" => {
            let entries: Vec<i32> = entries.unwrap_or_default().into_iter().map(|id| id as i32).collect();
            if whole_project.unwrap_or(true) || entries.is_empty() {
                Ok(arkanalyzer::build_rta_call_graph(scene, &arkanalyzer::RtaOptions::whole_project()))
            } else {
                Ok(arkanalyzer::build_rta_call_graph(scene, &arkanalyzer::RtaOptions::from_entries(entries)))
            }
        }
        other => Err(crate::error::coded_error(crate::error::CODE_CONFIG, format!("unsupported call graph algorithm: {other}"))),
    }
}
