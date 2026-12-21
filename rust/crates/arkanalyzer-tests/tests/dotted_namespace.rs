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

use arkanalyzer::Scene;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::model::ark_namespace::ArkNamespace;
use std::path::Path;

fn scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/model/namespace");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn collect_namespaces(scene: &Scene, namespace: &ArkNamespace, prefix: &str, out: &mut Vec<String>) {
    let path = if prefix.is_empty() {
        namespace.get_name(&scene.registry)
    } else {
        format!("{prefix}.{}", namespace.get_name(&scene.registry))
    };
    out.push(path.clone());
    for child in namespace.get_namespaces(&scene.registry) {
        collect_namespaces(scene, &child, &path, out);
    }
}

#[test]
fn dotted_namespace_declarations_build_nested_namespaces() {
    let scene = scene();
    let mut paths = Vec::new();
    for file in scene.get_files() {
        for namespace in file.get_namespaces(&scene.registry) {
            collect_namespaces(&scene, &namespace, "", &mut paths);
        }
    }
    for expected in ["Foo", "Foo.Bar", "Foo.Bar.Baz", "Foo.Bar.Baz.Bas", "C", "C.Baz", "C.Baz.Bas"] {
        assert!(paths.iter().any(|path| path == expected), "missing namespace {expected}: {paths:?}");
    }
}

#[test]
fn dotted_namespace_default_methods_have_bodies() {
    let scene = scene();
    let mut checked = 0;
    for file in scene.get_files() {
        if !file.get_name(&scene.registry).contains("Namespaces.ts") {
            continue;
        }
        for namespace in file.get_namespaces(&scene.registry) {
            let mut stack = vec![namespace];
            while let Some(namespace) = stack.pop() {
                let class = namespace.get_default_class(&scene.registry).expect("default class");
                let method_id = class.default_method_sig_id.expect("default method");
                let method = scene.registry.method_sig_canonicalizer.get_model(method_id as usize).expect("method model");
                assert!(method.get_body().is_some(), "default method without body in {}", namespace.get_name(&scene.registry));
                checked += 1;
                stack.extend(namespace.get_namespaces(&scene.registry));
            }
        }
    }
    assert!(checked > 0);
}
