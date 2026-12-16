//! Scene lifecycle and query bindings.

use arkanalyzer::graph::pta::config::{ContextType, PointerAnalysisConfig, PtaAnalysisScale};
use arkanalyzer::graph::pta::glue::{pointer_analysis_for_method, pointer_analysis_for_whole_project};
use arkanalyzer::graph::pta::pts_ds::PtsCollectionType;
use arkanalyzer::graph::pta::report::{pta_report_json, pta_report_text};
use arkanalyzer::{Scene, SceneConfig, Sdk, build_scene_config_from_project, dump_file_to_ir};
use napi::bindgen_prelude::AsyncTask;
use napi_derive::napi;

use crate::convert::TypeDto;
use crate::convert::source::{DiagnosticDto, diagnostics_dto};
use crate::convert::r#type::type_dto;
use crate::error::{from_ark_error, guard, not_found};
use crate::handles::HandleDto;
use crate::shared::{SharedScene, with_scene, with_scene_ref};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BuildFlags {
    pub statistics: bool,
    pub leading_comments: bool,
    pub trailing_comments: bool,
    pub jsdoc: bool,
}

impl BuildFlags {
    fn apply(self, config: &mut SceneConfig) {
        config.options.enable_statistics = self.statistics;
        config.options.enable_leading_comments = self.leading_comments;
        config.options.enable_trailing_comments = self.trailing_comments;
        config.options.enable_jsdoc = self.jsdoc;
    }
}

pub struct BuildTask {
    scene: SharedScene,
    project: String,
    ohos_sdk_home: Option<String>,
    flags: BuildFlags,
}

impl napi::Task for BuildTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> napi::Result<()> {
        let mut config = build_scene_config_from_project(&self.project, self.ohos_sdk_home.as_deref(), None);
        self.flags.apply(&mut config);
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
    flags: std::sync::Arc<std::sync::Mutex<BuildFlags>>,
}

#[napi(object)]
pub struct ModuleDto {
    pub id: i32,
    pub module_path: String,
    pub module_name: String,
    pub package_name: String,
    pub load_state: u32,
    pub module_type: u32,
    pub file_count: u32,
}

#[napi(object)]
pub struct StmtPositionDto {
    pub class_name: String,
    pub method_name: String,
    pub parameter_count: u32,
    pub block_index: u32,
    pub stmt_index: u32,
    pub first_line: u32,
    pub first_col: u32,
    pub last_line: u32,
    pub last_col: u32,
}

#[napi(object)]
pub struct SdkInput {
    pub name: String,
    pub path: String,
    pub module_name: Option<String>,
}

#[napi(object)]
pub struct ModuleBuildStatsDto {
    pub module_id: i32,
    pub module_name: String,
    pub files_built: u32,
    pub files_disposed: u32,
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
            flags: std::sync::Arc::new(std::sync::Mutex::new(BuildFlags::default())),
        }
    }

    #[napi(js_name = "buildSceneFromProjectDir")]
    pub fn build_scene_from_project_dir(&self, project: String, ohos_sdk_home: Option<String>, sdks: Option<Vec<SdkInput>>, options_json: Option<String>) -> napi::Result<()> {
        let scene = self.inner.clone();
        let flags = *self.flags.lock().map_err(|_| crate::error::lock_poisoned())?;
        let label = format!("buildSceneFromProjectDir({project})");
        guard(&label, move || {
            let mut config = build_scene_config_from_project(&project, ohos_sdk_home.as_deref(), None);
            for sdk in sdks.unwrap_or_default() {
                config.sdks_obj.push(Sdk {
                    name: sdk.name,
                    path: sdk.path,
                    module_name: sdk.module_name.unwrap_or_default(),
                });
            }
            flags.apply(&mut config);
            config.options.save_source_code_by_default = true;
            if let Some(options) = options_json.as_deref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()) {
                if let Some(folders) = options.get("sdkGlobalFolders").and_then(|folders| folders.as_array()) {
                    config.options.sdk_global_folders = folders.iter().filter_map(|folder| folder.as_str().map(str::to_string)).collect();
                }
                if let Some(enable) = options.get("enableJSDoc").and_then(|value| value.as_bool()) {
                    config.options.enable_jsdoc = enable;
                }
                if let Some(enable) = options.get("enableLeadingComments").and_then(|value| value.as_bool()) {
                    config.options.enable_leading_comments = enable;
                }
                if let Some(enable) = options.get("enableTrailingComments").and_then(|value| value.as_bool()) {
                    config.options.enable_trailing_comments = enable;
                }
                if let Some(emit) = options.get("blockOrder").and_then(|value| value.as_bool()) {
                    config.options.emit_block_order = emit;
                }
                if config.options.enable_jsdoc || config.options.enable_leading_comments || config.options.enable_trailing_comments {
                    config.options.save_source_code_by_default = true;
                }
            }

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
            flags: self.flags.lock().map(|flags| *flags).unwrap_or_default(),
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

    #[napi(js_name = "getUnhandledFilePaths")]
    pub fn get_unhandled_file_paths(&self) -> napi::Result<Vec<String>> {
        with_scene_ref(&self.inner, |scene| Ok(scene.get_unhandled_file_paths().to_vec()))
    }

    #[napi(js_name = "getSyntaxErrorFilePaths")]
    pub fn get_syntax_error_file_paths(&self) -> napi::Result<Vec<String>> {
        with_scene_ref(&self.inner, |scene| Ok(scene.get_syntax_error_file_paths().to_vec()))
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
            Ok(scene.get_file_by_path(&path).map(|file| crate::api::file::NativeFile {
                scene: self.inner.clone(),
                id: file.get_file_sig_id(),
            }))
        })
    }

    #[napi(js_name = "getFileByName")]
    pub fn get_file_by_name(&self, name: String) -> napi::Result<Option<crate::api::file::NativeFile>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(scene.get_file_by_name(&name).map(|file| crate::api::file::NativeFile {
                scene: self.inner.clone(),
                id: file.get_file_sig_id(),
            }))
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
        with_scene_ref(&self.inner, |scene| {
            Ok(scene.get_class_with_name(&name).map(|class| crate::api::class::NativeClass {
                scene: self.inner.clone(),
                id: class.get_class_sig_id(),
            }))
        })
    }

    #[napi(js_name = "getNamespaceWithName")]
    pub fn get_namespace_with_name(&self, name: String) -> napi::Result<Option<crate::api::namespace::NativeNamespace>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(scene.get_namespace_with_name(&name).map(|namespace| crate::api::namespace::NativeNamespace {
                scene: self.inner.clone(),
                id: namespace.get_namespace_sig_id(),
            }))
        })
    }

    #[napi(js_name = "getMethodWithName")]
    pub fn get_method_with_name(&self, name: String) -> napi::Result<Option<crate::api::method::NativeMethod>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(scene
                .get_method_with_name(&name)
                .and_then(|method| method.get_method_sig_id())
                .map(|id| crate::api::method::NativeMethod { scene: self.inner.clone(), id }))
        })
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

    #[napi(js_name = "getFileJson")]
    pub fn get_file_json(&self, id: i32) -> napi::Result<Option<String>> {
        with_scene(&self.inner, |scene| {
            let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id.max(0) as usize).cloned() else {
                return Ok(None);
            };
            Ok(Some(arkanalyzer_core::save::json::dump_file_to_json(scene, &file)))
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

    #[napi(js_name = "getCallGraphSnapshot")]
    pub fn get_call_graph_snapshot(&self, algorithm: Option<String>, whole_project: Option<bool>, entries: Option<Vec<u32>>, include_sdk: Option<bool>) -> napi::Result<String> {
        let include_sdk = include_sdk.unwrap_or(false);
        with_scene_ref(&self.inner, |scene| {
            let graph = build_graph(scene, algorithm, whole_project, entries)?;
            Ok(arkanalyzer::dump_call_graph_snapshot(scene, &graph, include_sdk))
        })
    }

    #[napi(js_name = "getCallGraphSnapshotBinary")]
    pub fn get_call_graph_snapshot_binary(
        &self,
        algorithm: Option<String>,
        whole_project: Option<bool>,
        entries: Option<Vec<u32>>,
        include_sdk: Option<bool>,
    ) -> napi::Result<napi::bindgen_prelude::Buffer> {
        let include_sdk = include_sdk.unwrap_or(false);
        with_scene_ref(&self.inner, |scene| {
            let graph = build_graph(scene, algorithm, whole_project, entries)?;
            Ok(napi::bindgen_prelude::Buffer::from(arkanalyzer::dump_call_graph_snapshot_binary(scene, &graph, include_sdk)))
        })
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

    #[napi(js_name = "getFileSnapshotBinary")]
    pub fn get_file_snapshot_binary(&self, file_id: i32) -> napi::Result<Option<napi::bindgen_prelude::Buffer>> {
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_file_snapshot_binary(scene, file_id).map(napi::bindgen_prelude::Buffer::from)))
    }

    #[napi(js_name = "getSceneSnapshotDelta")]
    pub fn get_scene_snapshot_delta(&self, include_sdk: Option<bool>, known_file_ids: Option<Vec<i32>>, known_class_ids: Option<Vec<i32>>) -> napi::Result<String> {
        let include_sdk = include_sdk.unwrap_or(false);
        let known_file_ids = known_file_ids.unwrap_or_default();
        let known_class_ids = known_class_ids.unwrap_or_default();
        with_scene_ref(&self.inner, |scene| {
            Ok(arkanalyzer::scene_snapshot_delta_value(scene, include_sdk, &known_file_ids, &known_class_ids).to_string())
        })
    }

    #[napi(js_name = "getSceneSnapshotDeltaBinary")]
    pub fn get_scene_snapshot_delta_binary(&self, include_sdk: Option<bool>, known_file_ids: Option<Vec<i32>>, known_class_ids: Option<Vec<i32>>) -> napi::Result<napi::bindgen_prelude::Buffer> {
        let include_sdk = include_sdk.unwrap_or(false);
        let known_file_ids = known_file_ids.unwrap_or_default();
        let known_class_ids = known_class_ids.unwrap_or_default();
        with_scene_ref(&self.inner, |scene| {
            Ok(napi::bindgen_prelude::Buffer::from(arkanalyzer::scene_snapshot_delta_binary(
                scene,
                include_sdk,
                &known_file_ids,
                &known_class_ids,
            )))
        })
    }

    #[napi(js_name = "getSceneSnapshotBinary")]
    pub fn get_scene_snapshot_binary(&self, include_sdk: Option<bool>, file_ids: Option<Vec<i32>>, class_ids: Option<Vec<i32>>) -> napi::Result<napi::bindgen_prelude::Buffer> {
        with_scene_ref(&self.inner, |scene| {
            Ok(napi::bindgen_prelude::Buffer::from(arkanalyzer::dump_scene_snapshot_filtered_binary(
                scene,
                include_sdk.unwrap_or(false),
                &file_ids.unwrap_or_default(),
                &class_ids.unwrap_or_default(),
            )))
        })
    }

    #[napi(js_name = "getSceneSnapshot")]
    pub fn get_scene_snapshot(&self, include_sdk: Option<bool>, file_ids: Option<Vec<i32>>, class_ids: Option<Vec<i32>>) -> napi::Result<String> {
        let include_sdk = include_sdk.unwrap_or(false);
        let file_ids = file_ids.unwrap_or_default();
        let class_ids = class_ids.unwrap_or_default();
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_scene_snapshot_filtered(scene, include_sdk, &file_ids, &class_ids)))
    }

    #[napi(js_name = "getFileStmtPositions")]
    pub fn get_file_stmt_positions(&self, file_id: i32) -> napi::Result<Vec<StmtPositionDto>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(arkanalyzer::file_stmt_positions(scene, file_id)
                .into_iter()
                .map(|entry| StmtPositionDto {
                    class_name: entry.class_name,
                    method_name: entry.method_name,
                    parameter_count: entry.parameter_count,
                    block_index: entry.block_index,
                    stmt_index: entry.stmt_index,
                    first_line: entry.first_line,
                    first_col: entry.first_col,
                    last_line: entry.last_line,
                    last_col: entry.last_col,
                })
                .collect())
        })
    }

    #[napi(js_name = "getNamespaceSnapshot")]
    pub fn get_namespace_snapshot(&self, namespace_id: i32) -> napi::Result<Option<String>> {
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_namespace_snapshot(scene, namespace_id)))
    }

    #[napi(js_name = "getNamespaceSnapshotBinary")]
    pub fn get_namespace_snapshot_binary(&self, namespace_id: i32) -> napi::Result<Option<napi::bindgen_prelude::Buffer>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(arkanalyzer::dump_namespace_snapshot_binary(scene, namespace_id).map(napi::bindgen_prelude::Buffer::from))
        })
    }

    #[napi(js_name = "getMethodSnapshot")]
    pub fn get_method_snapshot(&self, method_id: i32) -> napi::Result<Option<String>> {
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_method_snapshot(scene, method_id)))
    }

    #[napi(js_name = "getMethodSnapshotBinary")]
    pub fn get_method_snapshot_binary(&self, method_id: i32) -> napi::Result<Option<napi::bindgen_prelude::Buffer>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(arkanalyzer::dump_method_snapshot_binary(scene, method_id).map(napi::bindgen_prelude::Buffer::from))
        })
    }

    #[napi(js_name = "getClassSnapshotBinary")]
    pub fn get_class_snapshot_binary(&self, class_id: i32) -> napi::Result<Option<napi::bindgen_prelude::Buffer>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(arkanalyzer::dump_class_snapshot_binary(scene, class_id).map(napi::bindgen_prelude::Buffer::from))
        })
    }

    #[napi(js_name = "getClassSnapshot")]
    pub fn get_class_snapshot(&self, class_id: i32) -> napi::Result<Option<String>> {
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_class_snapshot(scene, class_id)))
    }

    #[napi(js_name = "getModuleSnapshotBinary")]
    pub fn get_module_snapshot_binary(&self, module_id: i32, include_sdk: Option<bool>) -> napi::Result<Option<napi::bindgen_prelude::Buffer>> {
        with_scene_ref(&self.inner, |scene| {
            Ok(arkanalyzer::dump_module_snapshot_binary(scene, module_id, include_sdk.unwrap_or(false)).map(napi::bindgen_prelude::Buffer::from))
        })
    }

    #[napi(js_name = "getModuleSnapshot")]
    pub fn get_module_snapshot(&self, module_id: i32, include_sdk: Option<bool>) -> napi::Result<Option<String>> {
        let include_sdk = include_sdk.unwrap_or(false);
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_module_snapshot(scene, module_id, include_sdk)))
    }

    #[napi(js_name = "getFileSnapshot")]
    pub fn get_file_snapshot(&self, file_id: i32) -> napi::Result<Option<String>> {
        with_scene_ref(&self.inner, |scene| Ok(arkanalyzer::dump_file_snapshot(scene, file_id)))
    }

    #[napi(js_name = "removeFile")]
    pub fn remove_file(&self, file_id: i32) -> napi::Result<bool> {
        with_scene(&self.inner, |scene| Ok(scene.remove_file(file_id)))
    }

    #[napi(js_name = "removeClass")]
    pub fn remove_class(&self, class_id: i32) -> napi::Result<bool> {
        with_scene(&self.inner, |scene| Ok(scene.remove_class(class_id)))
    }

    #[napi(js_name = "removeMethod")]
    pub fn remove_method(&self, method_id: u32) -> napi::Result<bool> {
        with_scene(&self.inner, |scene| Ok(scene.remove_method(method_id)))
    }

    #[napi(js_name = "removeField")]
    pub fn remove_field(&self, field_id: i32) -> napi::Result<bool> {
        with_scene(&self.inner, |scene| Ok(scene.remove_field(field_id)))
    }

    #[napi(js_name = "compactOccupiedMemory")]
    pub fn compact_occupied_memory(&self) -> napi::Result<()> {
        with_scene(&self.inner, |scene| {
            scene.compact_occupied_memory();
            Ok(())
        })
    }

    #[napi(js_name = "setStatisticsEnabled")]
    pub fn set_statistics_enabled(&self, enabled: bool) -> napi::Result<()> {
        self.flags.lock().map_err(|_| crate::error::lock_poisoned())?.statistics = enabled;
        Ok(())
    }

    #[napi(js_name = "setCommentOptions")]
    pub fn set_comment_options(&self, leading: bool, trailing: bool, jsdoc: bool) -> napi::Result<()> {
        let mut flags = self.flags.lock().map_err(|_| crate::error::lock_poisoned())?;
        flags.leading_comments = leading;
        flags.trailing_comments = trailing;
        flags.jsdoc = jsdoc;
        Ok(())
    }

    #[napi(js_name = "getStatisticsReport")]
    pub fn get_statistics_report(&self) -> napi::Result<Option<String>> {
        with_scene_ref(&self.inner, |scene| Ok(scene.statistics_report()))
    }

    #[napi(js_name = "clear")]
    pub fn clear(&self) -> napi::Result<()> {
        with_scene(&self.inner, |scene| {
            scene.clear();
            Ok(())
        })
    }

    #[napi(js_name = "getPtaSnapshot")]
    pub fn get_pta_snapshot(&self, method_id: Option<i32>, k: Option<u32>, context: Option<String>, include_sdk: Option<bool>) -> napi::Result<String> {
        let config = build_pta_config(k, context)?;
        let include_sdk = include_sdk.unwrap_or(false);
        with_scene_ref(&self.inner, |scene| {
            let call_graph = arkanalyzer::build_call_graph(scene);
            let analysis = match method_id {
                Some(method_id) => pointer_analysis_for_method(scene, &call_graph, method_id, &config)
                    .map(|outcome| outcome.analysis)
                    .ok_or_else(|| crate::error::coded_error(crate::error::CODE_NOT_FOUND, format!("pointer analysis failed for method {method_id}")))?,
                None => pointer_analysis_for_whole_project(scene, &call_graph, &config)
                    .map(|outcome| outcome.analysis)
                    .ok_or_else(|| crate::error::coded_error(crate::error::CODE_NOT_FOUND, "no pointer analysis entries".to_string()))?,
            };
            Ok(arkanalyzer::dump_pta_snapshot(scene, &analysis, include_sdk))
        })
    }

    #[napi(js_name = "getPtaSnapshotBinary")]
    pub fn get_pta_snapshot_binary(&self, method_id: Option<i32>, k: Option<u32>, context: Option<String>, include_sdk: Option<bool>) -> napi::Result<napi::bindgen_prelude::Buffer> {
        let config = build_pta_config(k, context)?;
        let include_sdk = include_sdk.unwrap_or(false);
        with_scene_ref(&self.inner, |scene| {
            let call_graph = arkanalyzer::build_call_graph(scene);
            let analysis = match method_id {
                Some(method_id) => pointer_analysis_for_method(scene, &call_graph, method_id, &config)
                    .map(|outcome| outcome.analysis)
                    .ok_or_else(|| crate::error::coded_error(crate::error::CODE_NOT_FOUND, format!("pointer analysis failed for method {method_id}")))?,
                None => pointer_analysis_for_whole_project(scene, &call_graph, &config)
                    .map(|outcome| outcome.analysis)
                    .ok_or_else(|| crate::error::coded_error(crate::error::CODE_NOT_FOUND, "no pointer analysis entries".to_string()))?,
            };
            Ok(napi::bindgen_prelude::Buffer::from(arkanalyzer::dump_pta_snapshot_binary(scene, &analysis, include_sdk)))
        })
    }

    #[napi(js_name = "pointerAnalysis")]
    pub fn pointer_analysis(&self, method_id: Option<i32>, k: Option<u32>, context: Option<String>, format: Option<String>, output_directory: Option<String>) -> napi::Result<String> {
        let context = match context.as_deref().unwrap_or("func") {
            "callsite" => ContextType::CallSite,
            "obj" => ContextType::Obj,
            "func" => ContextType::Func,
            other => return Err(crate::error::coded_error(crate::error::CODE_CONFIG, format!("unsupported context type: {other}"))),
        };
        let output_directory = output_directory.unwrap_or_else(|| std::env::temp_dir().join("arkanalyzer-pta").to_string_lossy().to_string());
        let config = PointerAnalysisConfig::new(
            k.unwrap_or(2) as usize,
            context,
            &output_directory,
            false,
            false,
            false,
            PtaAnalysisScale::WholeProgram,
            PtsCollectionType::Set,
        )
        .map_err(|error| crate::error::coded_error(crate::error::CODE_CONFIG, error.to_string()))?;
        with_scene_ref(&self.inner, |scene| {
            let call_graph = arkanalyzer::build_call_graph(scene);
            let (analysis, mode) = match method_id {
                Some(method_id) => {
                    let outcome = pointer_analysis_for_method(scene, &call_graph, method_id, &config)
                        .ok_or_else(|| crate::error::coded_error(crate::error::CODE_NOT_FOUND, format!("pointer analysis failed for method {method_id}")))?;
                    (outcome.analysis, format!("method:{method_id}"))
                }
                None => {
                    let outcome = pointer_analysis_for_whole_project(scene, &call_graph, &config)
                        .ok_or_else(|| crate::error::coded_error(crate::error::CODE_NOT_FOUND, "no pointer analysis entries".to_string()))?;
                    (outcome.analysis, "whole-project".to_string())
                }
            };
            Ok(if format.as_deref() == Some("text") {
                pta_report_text(scene, &analysis, &mode)
            } else {
                pta_report_json(scene, &analysis, &mode)
            })
        })
    }

    #[napi(js_name = "dumpFileToSource")]
    pub fn dump_file_to_source(&self, id: i32) -> napi::Result<String> {
        with_scene(&self.inner, |scene| {
            let file = scene.get_file(id).ok_or_else(|| not_found(format!("file not found: {id}")))?;
            Ok(arkanalyzer::save::source_printer::dump_file_to_source(scene, &file))
        })
    }

    #[napi(js_name = "dumpProjectSource")]
    pub fn dump_project_source(&self) -> napi::Result<String> {
        with_scene(&self.inner, |scene| Ok(arkanalyzer::save::source_printer::dump_project_source(scene)))
    }

    #[napi(js_name = "buildViewTree")]
    pub fn build_view_tree(&self, class_id: i32) -> napi::Result<String> {
        with_scene_ref(&self.inner, |scene| {
            let class = scene.get_class(class_id).ok_or_else(|| not_found(format!("class not found: {class_id}")))?;
            let tree = arkanalyzer::graph::view_tree_builder::build_view_tree_for_class(scene, &class);
            Ok(arkanalyzer::save::view_tree_printer::dump_view_tree_to_json(&tree))
        })
    }

    #[napi(js_name = "dumpViewTreeDot")]
    pub fn dump_view_tree_dot(&self, class_id: i32) -> napi::Result<String> {
        with_scene_ref(&self.inner, |scene| {
            let class = scene.get_class(class_id).ok_or_else(|| not_found(format!("class not found: {class_id}")))?;
            let tree = arkanalyzer::graph::view_tree_builder::build_view_tree_for_class(scene, &class);
            Ok(arkanalyzer::save::view_tree_printer::dump_view_tree_to_dot(&tree))
        })
    }

    #[napi(js_name = "getModules")]
    pub fn get_modules(&self) -> napi::Result<Vec<ModuleDto>> {
        with_scene_ref(&self.inner, |scene| {
            let mut modules = Vec::new();
            for id in 0..scene.get_module_count() as i32 {
                let Some(module) = scene.get_module(id) else {
                    continue;
                };
                modules.push(ModuleDto {
                    id,
                    module_path: module.get_module_path().to_string(),
                    module_name: module.get_module_name().to_string(),
                    package_name: module.get_package_name().to_string(),
                    load_state: module.get_load_state(),
                    module_type: module.get_module_type(),
                    file_count: module.get_file_sig_ids().len() as u32,
                });
            }
            Ok(modules)
        })
    }

    #[napi(js_name = "dumpModuleDepGraphDot")]
    pub fn dump_module_dep_graph_dot(&self) -> napi::Result<String> {
        with_scene(&self.inner, |scene| {
            scene.build_module_dep_graph();
            Ok(arkanalyzer::save::graph_printer::dump_module_dep_graph_dot(scene))
        })
    }

    #[napi(js_name = "disposeModule")]
    pub fn dispose_module(&self, module_id: i32) -> napi::Result<u32> {
        with_scene(&self.inner, |scene| {
            let released = scene.dispose_module(module_id);
            if released > 0 {
                scene.compact_occupied_memory();
            }
            Ok(released as u32)
        })
    }

    #[napi(js_name = "disposeAllModules")]
    pub fn dispose_all_modules(&self) -> napi::Result<u32> {
        with_scene(&self.inner, |scene| Ok(scene.dispose_all_modules() as u32))
    }

    #[napi(js_name = "buildSceneByModule")]
    pub fn build_scene_by_module(&self, project: String, ohos_sdk_home: Option<String>, dispose_modules: Option<bool>) -> napi::Result<Vec<ModuleBuildStatsDto>> {
        let config = build_scene_config_from_project(&project, ohos_sdk_home.as_deref(), None);
        with_scene(&self.inner, move |scene| {
            let options = arkanalyzer_core::scene::ModuleBuildOptions {
                dispose_modules: dispose_modules.unwrap_or(false),
            };
            Ok(scene
                .build_scene_by_module(&config, &options)
                .into_iter()
                .map(|stats| ModuleBuildStatsDto {
                    module_id: stats.module_id,
                    module_name: stats.module_name,
                    files_built: stats.files_built as u32,
                    files_disposed: stats.files_disposed as u32,
                })
                .collect())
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

fn build_pta_config(k: Option<u32>, context: Option<String>) -> napi::Result<PointerAnalysisConfig> {
    let context = match context.as_deref().unwrap_or("func") {
        "callsite" => ContextType::CallSite,
        "obj" => ContextType::Obj,
        "func" => ContextType::Func,
        other => return Err(crate::error::coded_error(crate::error::CODE_CONFIG, format!("unsupported context type: {other}"))),
    };
    let output_directory = std::env::temp_dir().join("arkanalyzer-pta").to_string_lossy().to_string();
    PointerAnalysisConfig::new(
        k.unwrap_or(2) as usize,
        context,
        &output_directory,
        false,
        false,
        false,
        PtaAnalysisScale::WholeProgram,
        PtsCollectionType::Set,
    )
    .map_err(|error| crate::error::coded_error(crate::error::CODE_CONFIG, error.to_string()))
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
