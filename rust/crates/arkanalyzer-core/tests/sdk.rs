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

use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::scene::Scene;

#[test]
fn sdk_built_in_closure() {
    let files = arkanalyzer_core::sdk::fetch_built_in_files();
    assert_eq!(files.len(), 45);
    assert_eq!(files[0].0, "lib.es5.d.ts");
    assert_eq!(files[1].0, "lib.es2015.core.d.ts");
    assert_eq!(files[10].0, "lib.es2015.d.ts");
    assert_eq!(files[44].0, "lib.es2021.d.ts");
}

#[test]
fn scene_main_module_file_count() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    assert_eq!(scene.registry.file_sig_canonicalizer.size(), 47);
    assert_eq!(scene.registry.first_project_file_sig_id(), 46);
    assert_eq!(scene.built_file_order, vec![46]);
}

#[test]
fn sdk_inference_resolves_concat_parameter_qualifier() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let reg = &scene.registry;
    let cid = match arkanalyzer_core::sdk::get_sdk_global(reg, "Array") {
        Some(arkanalyzer_core::registry::SdkGlobal::Class(cid)) => cid,
        other => panic!("Array sdk global missing or not class: {:?}", other),
    };
    let cls = reg.class_sig_canonicalizer.get_model(cid as usize).expect("Array class model");
    let m = cls.get_method_with_name(reg, "concat").expect("concat method");
    let sig = m.get_signature(reg).expect("concat signature");
    assert!(!sig.method_sub_signature.parameters.is_empty(), "concat has no parameters");
    let tid = sig.method_sub_signature.parameters[0].type_id;
    let s = arkanalyzer_core::base::r#type::type_to_string(reg, tid);
    assert_eq!(s, "@built-in/lib.es5.d.ts: ConcatArray<T>[]");
}
