mod api;
mod convert;
mod error;
mod handles;

use std::sync::{Arc, Mutex};

use arkanalyzer::{build_scene_config_from_project, dump_file_to_ir, Scene, SceneConfig};
use napi_derive::napi;

pub const NATIVE_API_VERSION: u32 = 1;

#[napi]
pub fn native_api_version() -> u32 {
    NATIVE_API_VERSION
}

#[napi]
pub struct NativeScene {
    inner: Arc<Mutex<Scene>>,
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
        Self { inner: Arc::new(Mutex::new(Scene::new())) }
    }

    #[napi(js_name = "buildSceneFromProjectDir")]
    pub fn build_scene_from_project_dir(&self, project: String, ohos_sdk_home: Option<String>) -> napi::Result<()> {
        let config = build_scene_config_from_project(&project, ohos_sdk_home.as_deref(), None);
        self.build(&config)
    }

    #[napi(js_name = "buildSceneFromConfig")]
    pub fn build_scene_from_config(&self, config_path: String) -> napi::Result<()> {
        let mut config = SceneConfig::new(None);
        config.build_from_json(&config_path);
        self.build(&config)
    }

    #[napi(js_name = "fileCount")]
    pub fn file_count(&self) -> napi::Result<u32> {
        let scene = self.lock()?;
        Ok(scene.registry.file_sig_canonicalizer.size() as u32)
    }

    #[napi(js_name = "projectFileNames")]
    pub fn project_file_names(&self) -> napi::Result<Vec<String>> {
        let scene = self.lock()?;
        let boundary = scene.registry.first_project_file_sig_id();
        let size = scene.registry.file_sig_canonicalizer.size();
        let mut names = Vec::new();
        for id in boundary..(size as i32) {
            if let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id as usize) {
                names.push(file.get_name(&scene.registry));
            }
        }
        Ok(names)
    }

    #[napi(js_name = "dumpFileToIr")]
    pub fn dump_file_to_ir(&self, id: u32) -> napi::Result<String> {
        let mut scene = self.inner.lock().map_err(|_| error::from_reason("scene lock poisoned"))?;
        let file = scene
            .registry
            .file_sig_canonicalizer
            .get_model(id as usize)
            .cloned()
            .ok_or_else(|| error::from_reason(format!("file not found: {id}")))?;
        Ok(dump_file_to_ir(&mut scene, &file))
    }

    fn build(&self, config: &SceneConfig) -> napi::Result<()> {
        let mut scene = self.lock()?;
        scene.build_scene_from_project_dir(config);
        Ok(())
    }

    fn lock(&self) -> napi::Result<std::sync::MutexGuard<'_, Scene>> {
        self.inner.lock().map_err(|_| error::from_reason("scene lock poisoned"))
    }
}
