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

pub mod files;
pub mod json5;

use crate::config::files::get_all_files;
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Sdk {
    pub name: String,
    pub path: String,
    pub module_name: String,
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SceneOptions {
    pub support_file_exts: Vec<String>,
    pub ignore_file_names: Vec<String>,
    pub save_source_code_by_default: bool,
    /// Keep each project file's AST in Scene::asts for `get_ast`. Off by default: ASTs are large.
    pub save_ast_by_default: bool,
    pub enable_leading_comments: bool,
    pub enable_trailing_comments: bool,
    pub enable_jsdoc: bool,
    pub enable_built_in: bool,
    pub enable_oh_modules_body: bool,
    pub enable_method_body_build: bool,
    pub tsconfig: Option<String>,
    pub sdk_global_folders: Vec<String>,
    pub validate_canonicalizers: bool,
    pub enable_statistics: bool,
    pub emit_block_order: bool,
    /// Project file parse worker count. `0` resolves to the host parallelism.
    pub parse_threads: usize,
}

impl Default for SceneOptions {
    fn default() -> Self {
        Self {
            support_file_exts: vec![".ets".to_string(), ".ts".to_string()],
            ignore_file_names: Vec::new(),
            save_source_code_by_default: false,
            save_ast_by_default: false,
            enable_leading_comments: false,
            enable_trailing_comments: false,
            enable_jsdoc: false,
            enable_built_in: false,
            enable_oh_modules_body: false,
            enable_method_body_build: false,
            tsconfig: None,
            sdk_global_folders: Vec::new(),
            validate_canonicalizers: false,
            enable_statistics: false,
            emit_block_order: false,
            parse_threads: 0,
        }
    }
}

impl SceneOptions {
    pub fn resolved_parse_threads(&self) -> usize {
        let requested = if self.parse_threads == 0 {
            std::thread::available_parallelism().map(|count| count.get()).unwrap_or(1)
        } else {
            self.parse_threads
        };
        requested.max(1)
    }
}

fn default_config_options() -> SceneOptions {
    SceneOptions {
        support_file_exts: strs(&[".ets", ".ts", ".js", ".d.ets", ".d.ts"]),
        ignore_file_names: strs(&[
            "node_modules",
            "build-tools",
            "hvigorfile.ts",
            "hvigorfile.js",
            "hvigor-wrapper.js",
            "build",
            ".cxx",
            ".test",
            ".preview",
        ]),
        save_source_code_by_default: false,
        save_ast_by_default: false,
        enable_leading_comments: false,
        enable_trailing_comments: false,
        enable_jsdoc: false,
        enable_built_in: true,
        enable_oh_modules_body: false,
        enable_method_body_build: true,
        tsconfig: Some("tsconfig.json".to_string()),
        sdk_global_folders: strs(&["component", "@internal"]),
        validate_canonicalizers: false,
        enable_statistics: false,
        emit_block_order: false,
        parse_threads: 0,
    }
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn unique_file_extensions(extensions: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for ext in extensions {
        let normalized = ext.to_lowercase();
        if seen.insert(normalized.clone()) {
            out.push(normalized);
        }
    }
    out
}

fn merge_options_from_json(opts: &mut SceneOptions, v: &Value) {
    if let Some(a) = v["supportFileExts"].as_array() {
        opts.support_file_exts = a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    }
    if let Some(a) = v["ignoreFileNames"].as_array() {
        opts.ignore_file_names = a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    }
    if let Some(b) = v["saveSourceCodeByDefault"].as_bool() {
        opts.save_source_code_by_default = b;
    }
    if let Some(b) = v["saveAstByDefault"].as_bool() {
        opts.save_ast_by_default = b;
    }
    if let Some(b) = v["enableLeadingComments"].as_bool() {
        opts.enable_leading_comments = b;
    }
    if let Some(b) = v["enableTrailingComments"].as_bool() {
        opts.enable_trailing_comments = b;
    }
    if let Some(b) = v["enableJSDoc"].as_bool() {
        opts.enable_jsdoc = b;
    }
    if let Some(b) = v["enableBuiltIn"].as_bool() {
        opts.enable_built_in = b;
    }
    if let Some(b) = v["enableOhModulesBody"].as_bool() {
        opts.enable_oh_modules_body = b;
    }
    if let Some(b) = v["enableMethodBodyBuild"].as_bool() {
        opts.enable_method_body_build = b;
    }
    if let Some(s) = v["tsconfig"].as_str() {
        opts.tsconfig = Some(s.to_string());
    }
    if let Some(a) = v["sdkGlobalFolders"].as_array() {
        opts.sdk_global_folders = a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    }
    if let Some(b) = v["validateCanonicalizers"].as_bool() {
        opts.validate_canonicalizers = b;
    }
    if let Some(b) = v["enableStatistics"].as_bool() {
        opts.enable_statistics = b;
    }
    if let Some(n) = v["parseThreads"].as_u64() {
        opts.parse_threads = n as usize;
    }
}

#[derive(Clone, Debug)]
pub struct SceneConfig {
    pub target_project_name: String,
    pub target_project_directory: String,
    pub sdks_obj: Vec<Sdk>,
    pub sdk_files: Vec<String>,
    pub project_files: Vec<String>,
    pub include_dirs: Vec<String>,
    pub options: SceneOptions,
}

impl SceneConfig {
    pub fn new(options: Option<&Value>) -> Self {
        let mut opts = default_config_options();
        if let Some(o) = options {
            merge_options_from_json(&mut opts, o);
        }
        opts.support_file_exts = unique_file_extensions(&opts.support_file_exts);
        Self {
            target_project_name: String::new(),
            target_project_directory: String::new(),
            sdks_obj: Vec::new(),
            sdk_files: Vec::new(),
            project_files: Vec::new(),
            include_dirs: Vec::new(),
            options: opts,
        }
    }

    #[doc(alias = "buildConfig")]
    pub fn build_config(&mut self, target_project_name: &str, target_project_directory: &str, sdks: Vec<Sdk>, full_file_path: Option<&[String]>) {
        self.target_project_name = target_project_name.to_string();
        self.target_project_directory = target_project_directory.to_string();
        self.project_files = get_all_files(target_project_directory, &self.options.support_file_exts, &self.options.ignore_file_names);
        self.sdks_obj = sdks;
        if let Some(extra) = full_file_path {
            self.project_files.extend(extra.iter().cloned());
        }
    }

    #[doc(alias = "buildFromProjectDir")]
    pub fn build_from_project_dir(&mut self, target_project_directory: &str, include_dirs: &[String]) {
        self.target_project_directory = target_project_directory.to_string();
        self.include_dirs.clear();
        for d in include_dirs {
            if !self.include_dirs.contains(d) {
                self.include_dirs.push(d.clone());
            }
        }
        self.target_project_name = Path::new(target_project_directory).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        self.project_files = get_all_files(target_project_directory, &self.options.support_file_exts, &self.options.ignore_file_names);
    }

    pub fn try_build_from_json(&mut self, config_json_path: &str) -> crate::error::Result<()> {
        if !Path::new(config_json_path).exists() {
            return Err(crate::error::ArkError::Io(format!("config not found: {config_json_path}")));
        }
        let text = std::fs::read_to_string(config_json_path).map_err(|error| crate::error::ArkError::Io(format!("cannot read config {config_json_path}: {error}")))?;
        let configurations: Value = serde_json::from_str(&text).map_err(|error| crate::error::ArkError::Config(format!("invalid config {config_json_path}: {error}")))?;
        self.apply_config(configurations);
        if self.target_project_directory.is_empty() {
            return Err(crate::error::ArkError::Config(format!("missing targetProjectDirectory in {config_json_path}")));
        }
        Ok(())
    }

    #[doc(alias = "buildFromJson")]
    pub fn build_from_json(&mut self, config_json_path: &str) {
        let _ = self.try_build_from_json(config_json_path);
    }

    fn apply_config(&mut self, configurations: Value) {
        let target_project_name = configurations["targetProjectName"].as_str().unwrap_or("").to_string();
        let target_project_directory = configurations["targetProjectDirectory"].as_str().unwrap_or("").to_string();
        let sdks: Vec<Sdk> = configurations["sdks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| Sdk {
                        name: s["name"].as_str().unwrap_or("").to_string(),
                        path: s["path"].as_str().unwrap_or("").to_string(),
                        module_name: s["moduleName"].as_str().unwrap_or("").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if configurations["options"].is_object() {
            merge_options_from_json(&mut self.options, &configurations["options"]);
        }
        self.options.support_file_exts = unique_file_extensions(&self.options.support_file_exts);
        self.build_config(&target_project_name, &target_project_directory, sdks, None);
    }

    #[doc(alias = "getProjectFiles")]
    pub fn get_project_files(&self) -> &[String] {
        &self.project_files
    }
    #[doc(alias = "getTargetProjectName")]
    pub fn get_target_project_name(&self) -> &str {
        &self.target_project_name
    }
    #[doc(alias = "getTargetProjectDirectory")]
    pub fn get_target_project_directory(&self) -> &str {
        &self.target_project_directory
    }
}

#[doc(alias = "buildSceneConfigFromProject")]
pub fn build_scene_config_from_project(project: &str, ohos_sdk_home: Option<&str>, options: Option<&Value>) -> SceneConfig {
    let mut config = SceneConfig::new(options);
    let sdks = collect_sdks_from_ohos_sdk_home(ohos_sdk_home);
    let basename = Path::new(project).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    config.build_config(&basename, project, sdks, None);
    config
}

fn collect_sdks_from_ohos_sdk_home(explicit_home: Option<&str>) -> Vec<Sdk> {
    let sdk_home = match explicit_home {
        Some(h) => h.to_string(),
        None => match std::env::var("OHOS_SDK_HOME") {
            Ok(h) => h,
            Err(_) => return Vec::new(),
        },
    };
    let candidates = [("etsSdk", format!("{}/openharmony/ets", sdk_home)), ("hmsSdk", format!("{}/hms/ets", sdk_home))];
    let mut sdks = Vec::new();
    for (name, path) in candidates {
        if Path::new(&path).exists() {
            sdks.push(Sdk {
                module_name: String::new(),
                name: name.to_string(),
                path,
            });
        }
    }
    sdks
}
