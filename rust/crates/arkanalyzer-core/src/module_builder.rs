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

use crate::graph::module_dep_graph::{DEPENDENCY_TYPE_DEPENDENCIES, DEPENDENCY_TYPE_DEV_DEPENDENCIES, DEPENDENCY_TYPE_DYNAMIC, ModuleDepGraph};
use crate::model::ark_module::{ArkModule, MODULE_TYPE_PROJECT};
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

pub const BUILD_PROFILE_JSON5: &str = "build-profile.json5";
pub const OH_PACKAGE_JSON5: &str = "oh-package.json5";

pub fn normalize_path(input: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for component in input.components() {
        match component {
            Component::Prefix(prefix) => parts.push(prefix.as_os_str().to_string_lossy().to_string()),
            Component::RootDir => parts.push(String::new()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(segment) => parts.push(segment.to_string_lossy().to_string()),
        }
    }
    let joined = parts.join("/");
    if joined.starts_with('/') { joined } else { format!("/{joined}") }
}

pub fn read_json5_file(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(crate::config::json5::parse_json5(&text))
}

pub fn discover_project_modules(project_dir: &Path) -> Vec<ArkModule> {
    let profile = read_json5_file(&project_dir.join(BUILD_PROFILE_JSON5));
    let mut modules: Vec<ArkModule> = Vec::new();
    if let Some(Value::Array(entries)) = profile.as_ref().and_then(|value| value.get("modules")) {
        for entry in entries {
            let Some(src_path) = entry.get("srcPath").and_then(|value| value.as_str()) else {
                continue;
            };
            let module_path = normalize_path(&project_dir.join(src_path));
            let name = entry.get("name").and_then(|value| value.as_str()).unwrap_or_default();
            let mut module = ArkModule::new(&module_path);
            module.set_module_name(name);
            module.set_module_type(MODULE_TYPE_PROJECT);
            if let Some(package) = read_json5_file(&PathBuf::from(&module_path).join(OH_PACKAGE_JSON5)) {
                apply_package_metadata(&package, &mut module);
            }
            modules.push(module);
        }
    }
    if modules.is_empty() {
        let module_path = normalize_path(project_dir);
        let mut module = ArkModule::new(&module_path);
        let name = read_json5_file(&project_dir.join(OH_PACKAGE_JSON5))
            .and_then(|package| package.get("name").and_then(|value| value.as_str()).map(|name| name.to_string()))
            .unwrap_or_default();
        module.set_module_name(&name);
        module.set_module_type(MODULE_TYPE_PROJECT);
        modules.push(module);
    }
    modules
}

fn apply_package_metadata(package: &Value, module: &mut ArkModule) {
    if let Some(package_name) = package.get("name").and_then(|value| value.as_str()) {
        module.set_package_name(package_name);
        if module.get_module_name().is_empty() {
            module.set_module_name(package_name);
        }
    }
    collect_package_dependencies(package, module);
}

fn collect_package_dependencies(package: &Value, module: &mut ArkModule) {
    for (key, dependency_type) in [
        ("dependencies", DEPENDENCY_TYPE_DEPENDENCIES),
        ("dynamicDependencies", DEPENDENCY_TYPE_DYNAMIC),
        ("devDependencies", DEPENDENCY_TYPE_DEV_DEPENDENCIES),
    ] {
        let Some(Value::Object(entries)) = package.get(key) else {
            continue;
        };
        for (alias, version) in entries {
            let Some(version) = version.as_str() else {
                continue;
            };
            module.add_unresolved_dependency(alias, version);
            let _ = dependency_type;
        }
    }
}

pub fn link_module_dependencies(graph: &mut ModuleDepGraph) {
    let module_ids: Vec<i32> = graph.get_modules().keys().copied().collect();
    for module_id in module_ids {
        let Some(module) = graph.get_module(module_id) else {
            continue;
        };
        let dependencies = module.get_unresolved_dependencies().clone();
        let package = read_json5_file(&PathBuf::from(module.get_module_path()).join(OH_PACKAGE_JSON5));
        let Some(package) = package else {
            continue;
        };
        let _ = &dependencies;
        for (key, dependency_type) in [
            ("dependencies", DEPENDENCY_TYPE_DEPENDENCIES),
            ("dynamicDependencies", DEPENDENCY_TYPE_DYNAMIC),
            ("devDependencies", DEPENDENCY_TYPE_DEV_DEPENDENCIES),
        ] {
            let Some(Value::Object(entries)) = package.get(key) else {
                continue;
            };
            for (alias, version) in entries {
                link_module_dependency_entry(graph, module_id, alias, version, dependency_type);
            }
        }
    }
}

fn link_module_dependency_entry(graph: &mut ModuleDepGraph, module_id: i32, alias: &str, version: &Value, dependency_type: u32) {
    let Some(version) = version.as_str() else {
        return;
    };
    let Some(target_id) = resolve_dependency_module(graph, alias, version) else {
        return;
    };
    if target_id == module_id {
        return;
    }
    graph.add_dependency_edge(module_id, target_id, dependency_type);
}

#[doc(alias = "buildModuleDepGraph")]
pub fn build_module_dep_graph(project_dir: &Path) -> ModuleDepGraph {
    let modules = discover_project_modules(project_dir);
    let mut graph = ModuleDepGraph::new();
    for (index, module) in modules.iter().enumerate() {
        graph.add_module(index as i32, module.clone());
    }
    link_module_dependencies(&mut graph);
    graph
}

fn resolve_dependency_module(graph: &ModuleDepGraph, alias: &str, version: &str) -> Option<i32> {
    for (&module_id, module) in graph.get_modules() {
        if module.get_package_name() == alias || module.get_module_name() == alias {
            return Some(module_id);
        }
    }
    if version.starts_with("file:") {
        let candidate = version.trim_start_matches("file:");
        for (&module_id, module) in graph.get_modules() {
            if module.get_module_path().ends_with(candidate.trim_start_matches("./")) {
                return Some(module_id);
            }
        }
    }
    None
}
