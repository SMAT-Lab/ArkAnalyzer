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

use super::Scene;
use crate::base::r#type::TypeData;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::FileSignature;

fn absolute_lookup_path(path: &str) -> String {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical.to_string_lossy().replace('\\', "/");
    }
    path.replace('\\', "/")
}

impl Scene {
    #[doc(alias = "getSyntaxErrorFilePaths")]
    pub fn get_syntax_error_file_paths(&self) -> &[String] {
        &self.syntax_error_file_paths
    }

    #[doc(alias = "getUnhandledFilePaths")]
    pub fn get_unhandled_file_paths(&self) -> &[String] {
        &self.unhandled_file_paths
    }

    pub fn unhandled_file_count(&self) -> usize {
        self.unhandled_file_paths.len()
    }

    #[doc(alias = "getFile")]
    pub fn get_file(&self, id: i32) -> Option<ArkFile> {
        if id < 0 {
            return None;
        }
        self.registry.file_sig_canonicalizer.get_model(id as usize).cloned()
    }

    /// Returns the file registered under `sig`, mirroring `Scene.getFile(FileSignature)`.
    #[doc(alias = "getFileBySig")]
    pub fn get_file_by_sig(&self, sig: &FileSignature) -> Option<ArkFile> {
        let id = self.registry.file_sig_canonicalizer.find_existing_id(sig);
        if id < 0 {
            return None;
        }
        self.get_file(id as i32)
    }

    /// Returns the file whose absolute path equals `path`, or the first file it is a suffix of.
    #[doc(alias = "getFileByPath")]
    pub fn get_file_by_path(&self, path: &str) -> Option<ArkFile> {
        let target = absolute_lookup_path(path);
        let mut suffix_match: Option<ArkFile> = None;
        for file in self.get_files().into_iter().chain(self.get_sdk_files()) {
            let file_path = absolute_lookup_path(file.get_absolute_file_path());
            if file_path == target {
                return Some(file);
            }
            if suffix_match.is_none() && file_path.ends_with(&target) {
                suffix_match = Some(file);
            }
        }
        suffix_match
    }

    #[doc(alias = "getFileByName")]
    pub fn get_file_by_name(&self, name: &str) -> Option<ArkFile> {
        self.get_files().into_iter().chain(self.get_sdk_files()).find(|file| file.get_name(&self.registry) == name)
    }

    #[doc(alias = "getFiles")]
    pub fn get_files(&self) -> Vec<ArkFile> {
        let start = self.registry.first_project_file_sig_id();
        if start < 0 {
            return Vec::new();
        }
        let end = self.registry.file_sig_canonicalizer.size() as i32;
        (start..end).filter_map(|id| self.registry.file_sig_canonicalizer.get_live_model(id as usize).cloned()).collect()
    }

    #[doc(alias = "getSdkFiles")]
    pub fn get_sdk_files(&self) -> Vec<ArkFile> {
        let end = self.registry.first_project_file_sig_id();
        let end = if end < 0 { self.registry.file_sig_canonicalizer.size() as i32 } else { end };
        (0..end).filter_map(|id| self.registry.file_sig_canonicalizer.get_live_model(id as usize).cloned()).collect()
    }

    pub fn project_file_refs(&self) -> impl Iterator<Item = &ArkFile> {
        let start = self.registry.first_project_file_sig_id();
        let end = self.registry.file_sig_canonicalizer.size() as i32;
        let range = if start < 0 { 0..0 } else { start..end };
        range.filter_map(|id| self.registry.file_sig_canonicalizer.get_live_model(id as usize))
    }

    #[doc(alias = "getClass")]
    pub fn get_class(&self, id: i32) -> Option<ArkClass> {
        if id < 0 {
            return None;
        }
        self.registry.class_sig_canonicalizer.get_model(id as usize).cloned()
    }

    #[doc(alias = "getClasses")]
    pub fn get_classes(&self) -> Vec<ArkClass> {
        let size = self.registry.class_sig_canonicalizer.size();
        let mut result: Vec<ArkClass> = Vec::new();
        let mut seen: std::collections::HashSet<i32> = std::collections::HashSet::new();
        for id in 0..size {
            let Some(class) = self.registry.class_sig_canonicalizer.get_live_model(id) else {
                continue;
            };
            if !seen.insert(class.class_sig_id) {
                continue;
            }
            let Some(file) = self.registry.file_sig_canonicalizer.get_live_model(class.declaring_file_id as usize) else {
                continue;
            };
            if !file.project_file {
                continue;
            }
            result.push(class.clone());
        }
        result
    }

    #[doc(alias = "getNamespace")]
    pub fn get_namespace(&self, id: i32) -> Option<ArkNamespace> {
        if id < 0 {
            return None;
        }
        self.registry.namespace_sig_canonicalizer.get_model(id as usize).cloned()
    }

    #[doc(alias = "getNamespaces")]
    pub fn get_namespaces(&self) -> Vec<ArkNamespace> {
        let mut result = Vec::new();
        for file in self.get_files() {
            result.extend(file.get_namespaces(&self.registry));
        }
        result
    }

    /// Returns every project class; equivalent to [`Scene::get_classes`].
    #[doc(alias = "getAllClasses")]
    pub fn get_all_classes(&self) -> Vec<ArkClass> {
        self.get_classes()
    }

    /// Returns the durable class bindings left behind by disposed modules.
    ///
    /// Disposed modules lose their file, class and method models; this is the lightweight
    /// signature/hierarchy snapshot that lets later modules (and whole-project CHA) still
    /// resolve their classes, methods and descendants.
    #[doc(alias = "getArchivedClasses")]
    pub fn get_archived_classes(&self) -> Vec<ArkClass> {
        let mut result = Vec::new();
        self.registry.class_sig_canonicalizer.for_each_archived_model(|class| result.push(class.clone()));
        result
    }

    /// Returns every method of every project class; equivalent to [`Scene::get_methods`].
    #[doc(alias = "getAllMethods")]
    pub fn get_all_methods(&self) -> Vec<ArkMethod> {
        self.get_methods()
    }

    #[doc(alias = "getMethod")]
    pub fn get_method(&self, id: u32) -> Option<ArkMethod> {
        self.registry.method_sig_canonicalizer.get_model(id as usize).cloned()
    }

    /// Returns every method of the project classes, including compiler-generated
    /// ones, matching `Scene.getMethods()` in the TypeScript implementation.
    #[doc(alias = "getMethods")]
    pub fn get_methods(&self) -> Vec<ArkMethod> {
        let mut result = Vec::new();
        for class in self.get_classes() {
            result.extend(class.get_methods(&self.registry, true));
        }
        result
    }

    #[doc(alias = "getClassWithName")]
    pub fn get_class_with_name(&self, name: &str) -> Option<ArkClass> {
        self.get_classes().into_iter().find(|class| class.get_name(&self.registry) == name)
    }

    #[doc(alias = "getMethodWithName")]
    pub fn get_method_with_name(&self, name: &str) -> Option<ArkMethod> {
        for class in self.get_classes() {
            if let Some(method) = class.get_method_with_name(&self.registry, name) {
                return Some(method);
            }
        }
        None
    }

    #[doc(alias = "getStaticMethodWithName")]
    pub fn get_static_method_with_name(&self, name: &str) -> Option<ArkMethod> {
        for class in self.get_classes() {
            if let Some(method) = class.get_static_method_with_name(&self.registry, name) {
                return Some(method);
            }
        }
        None
    }

    #[doc(alias = "getNamespaceWithName")]
    pub fn get_namespace_with_name(&self, name: &str) -> Option<ArkNamespace> {
        self.get_namespaces().into_iter().find(|namespace| namespace.get_name(&self.registry) == name)
    }

    /// Resolves a type id into its canonical type data. Accepts both `u32` and
    /// [`crate::base::ids::TypeId`].
    #[doc(alias = "getType")]
    pub fn get_type(&self, type_id: impl crate::base::ids::IntoTypeId) -> Option<TypeData> {
        self.registry.type_canonicalizer.get(type_id.into_type_id()?.get())
    }

    #[doc(alias = "getFields")]
    pub fn get_fields(&self) -> Vec<ArkField> {
        let mut result = Vec::new();
        for class in self.get_classes() {
            result.extend(class.get_fields(&self.registry));
        }
        result
    }

    #[doc(alias = "getFileLanguages")]
    pub fn get_file_languages(&self) -> Vec<(String, i32)> {
        let mut languages = Vec::new();
        for file in self.get_files() {
            languages.push((file.get_absolute_file_path().to_string(), file.language));
        }
        for file in self.get_sdk_files() {
            languages.push((file.get_absolute_file_path().to_string(), file.language));
        }
        languages
    }

    #[doc(alias = "hasMainMethod")]
    pub fn has_main_method(&self) -> bool {
        self.get_all_methods().iter().any(|method| method.get_name(&self.registry) == "main")
    }

    #[doc(alias = "getEntryPoints")]
    pub fn get_entry_points(&self) -> Vec<i32> {
        crate::graph::rta::pick_entries(self)
    }
}
