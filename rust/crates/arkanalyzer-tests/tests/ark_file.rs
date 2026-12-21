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
use std::path::{Path, PathBuf};

fn resources(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources").join(relative)
}

fn build(relative: &str) -> Scene {
    let project = resources(relative);
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn unhandled_files_are_reported() {
    let scene = build("model/file");
    assert_eq!(scene.unhandled_file_count(), scene.get_unhandled_file_paths().len());
    for path in scene.get_unhandled_file_paths() {
        assert!(Path::new(path).exists(), "an unhandled path must point at a real file: {path}");
        assert!(
            !scene.get_files().iter().any(|file| file.get_absolute_file_path() == path),
            "an unhandled file must not be registered as a project file: {path}"
        );
    }
}

#[test]
fn handled_files_follow_the_project_order() {
    let scene = build("model/file");
    let names: Vec<String> = scene.get_files().into_iter().map(|file| file.get_name(&scene.registry)).collect();
    assert_eq!(names, vec!["ArkTS1_1File.ets", "ArkTS1_2File.ets", "CompilationErrorFile.ts", "NormalFile.ts"]);
}

#[test]
fn models_report_the_language_of_their_declaring_file() {
    let scene = build("model/file");
    for file_id in 0..scene.registry.file_sig_canonicalizer.size() as i32 {
        let Some(file) = scene.get_file(file_id) else {
            continue;
        };
        let expected = file.get_language();
        for class in file.get_classes(&scene.registry) {
            assert_eq!(class.get_language(&scene.registry), expected, "class {}", class.get_name(&scene.registry));
            for field in class.get_fields(&scene.registry) {
                assert_eq!(field.get_language(&scene.registry), expected);
            }
            for method in class.get_methods(&scene.registry, true) {
                assert_eq!(method.get_language(&scene.registry), expected);
            }
        }
    }
}

#[test]
fn arkts_and_typescript_files_get_distinct_languages() {
    let scene = build("model/file");
    let language_of = |name: &str| {
        scene
            .get_files()
            .into_iter()
            .find(|file| file.get_name(&scene.registry) == name)
            .map(|file| file.get_language())
            .unwrap_or(-1)
    };
    let arkts11 = language_of("ArkTS1_1File.ets");
    let arkts12 = language_of("ArkTS1_2File.ets");
    let typescript = language_of("NormalFile.ts");
    assert_eq!(arkts11, 1, "ArkTS 1.1 file");
    assert_eq!(arkts12, 2, "ArkTS 1.2 file");
    assert_eq!(typescript, 0, "TypeScript file");
}

#[test]
fn file_source_code_keeps_the_license_header_and_tail() {
    let scene = build("model/method");
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "method.ts").expect("method.ts");
    let code = file.load_code().expect("source code").replace("\r\n", "\n");
    assert!(code.starts_with("/*\n * Copyright (c) 2024-2025 Huawei Device Co., Ltd."), "{:?}", &code[..80.min(code.len())]);
    assert!(code.contains("Licensed under the Apache License, Version 2.0"), "license text must be present");
    assert!(
        code.ends_with("namespace ConstructorTest {\n    export function constructor(): void {}\n}\n"),
        "unexpected tail: {:?}",
        &code[code.len().saturating_sub(80)..]
    );
}
