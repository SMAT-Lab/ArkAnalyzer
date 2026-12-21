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
use arkanalyzer_core::save::source_printer::dump_file_to_source;
use arkanalyzer_core::scene::Scene;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/cfg");

#[test]
fn source_printer_rebuilds_switch_statements() {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry).ends_with("switch/SwitchSample.ts"))
        .expect("SwitchSample.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("switch (a) {"), "{source}");
    assert!(source.contains("case 2:"), "{source}");
    assert!(source.contains("case 3:"), "{source}");
    assert!(source.contains("default:"), "{source}");
    assert!(source.contains("break;"), "{source}");
    assert!(source.contains("switch (b) {"), "nested switch must stay nested: {source}");
    assert!(!source.contains(";:"), "case labels must not leak block code: {source}");
    let case1 = source.split("function case2").next().expect("case1");
    let first = case1.find("case 2:").expect("case 2");
    let second = case1.find("case 3:").expect("case 3");
    let fallback = case1.find("default:").expect("default");
    assert!(first < second && second < fallback, "case order must be preserved: {case1}");
    assert!(case1.contains("b = 3;\n      break;"), "case 3 must end with break: {case1}");
}
