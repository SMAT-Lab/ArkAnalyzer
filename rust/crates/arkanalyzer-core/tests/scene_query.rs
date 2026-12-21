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
fn scene_query_helpers_expose_project_models() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scene/mainModule");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);

    let files = scene.get_files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].get_name(&scene.registry), "main.ts");
    assert_eq!(scene.get_file(files[0].get_file_sig_id()).expect("file by id").get_file_sig_id(), files[0].get_file_sig_id());

    assert_eq!(scene.get_sdk_files().len(), 45);

    let classes = scene.get_classes();
    assert!(!classes.is_empty());
    assert!(scene.get_class(classes[0].get_class_sig_id()).is_some());

    let methods = scene.get_methods();
    assert!(methods.iter().any(|method| method.get_name(&scene.registry) == "main"));
    let method_id = methods[0].get_method_sig_id().expect("method signature");
    assert!(scene.get_method(method_id).is_some());

    let fields = scene.get_fields();
    assert!(fields.is_empty());

    scene.clear();
    assert!(scene.get_files().is_empty());
    assert!(scene.get_classes().is_empty());
}
