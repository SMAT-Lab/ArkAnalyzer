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

use arkanalyzer_core::base::r#type::TypeData;
use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/arkIRTransformer");

#[test]
fn promise_construct_signature_executor_keeps_both_parameters() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);

    for id in 0..scene.registry.class_sig_canonicalizer.size() {
        let Some(class) = scene.registry.class_sig_canonicalizer.get_model(id).cloned() else {
            continue;
        };
        if class.get_name(&scene.registry) != "PromiseConstructor" {
            continue;
        }
        let Some(method) = class.get_method_with_name(&scene.registry, "construct-signature") else {
            continue;
        };
        let Some(signature) = method.get_signature(&scene.registry) else {
            continue;
        };
        let executor = &signature.method_sub_signature.parameters[0];
        let Some(TypeData::Function { method_sig_id, .. }) = scene.registry.type_canonicalizer.get(executor.type_id) else {
            panic!("executor must be a function type");
        };
        let executor_signature = scene.registry.method_sig_canonicalizer.get(method_sig_id as usize).expect("executor signature");
        assert_eq!(executor_signature.method_sub_signature.parameters.len(), 2);
        return;
    }
    panic!("PromiseConstructor.construct-signature not found");
}
