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
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::config::SceneConfig;
use std::path::Path;

fn scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/reachingDef");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn declared_function_type_drives_callback_parameters() {
    let scene = scene();
    let mut checked = 0;
    for id in 0..scene.registry.method_sig_canonicalizer.size() {
        let Some(method) = scene.registry.method_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if !method.get_name(&scene.registry).starts_with("%AM1$case2") {
            continue;
        }
        let Some(signature) = method.get_signature(&scene.registry) else {
            continue;
        };
        let first = signature.method_sub_signature.parameters.first().expect("callback parameter");
        let text = type_to_string(&scene.registry, first.type_id);
        assert!(text.contains("Error"), "expected Error parameter, got {text}");
        checked += 1;
    }
    assert_eq!(checked, 1);
}
