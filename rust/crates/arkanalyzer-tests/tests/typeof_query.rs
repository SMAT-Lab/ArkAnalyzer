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
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;
use std::path::Path;

#[test]
fn typeof_class_and_function_queries_are_qualified() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/type");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry).contains("test.ts")).expect("fixture file");
    let text = dump_file_to_ir(&mut scene, &file);
    assert!(
        text.contains("typeof @type/test.ts: %dflt.functionWithGeneric<number>(number)"),
        "missing qualified function typeof:\n{text}"
    );
    assert!(text.contains("typeof @type/test.ts: %dflt.aliasTypeWithLiteralType()"), "missing qualified function typeof:\n{text}");
}
