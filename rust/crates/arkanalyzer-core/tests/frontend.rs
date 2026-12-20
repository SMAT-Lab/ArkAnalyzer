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
use arkanalyzer_core::frontend::{self, FrontendKind};
use arkanalyzer_core::scene::Scene;

#[test]
fn dispatch_selects_arkts_or_cpp_by_extension() {
    assert_eq!(frontend::kind_for_path("main.ets"), FrontendKind::ArkTs);
    assert_eq!(frontend::kind_for_path("main.ts"), FrontendKind::ArkTs);
    assert_eq!(frontend::kind_for_path("main.js"), FrontendKind::ArkTs);
    assert_eq!(frontend::kind_for_path("native.cpp"), FrontendKind::Cpp);
    assert_eq!(frontend::kind_for_path("native.h"), FrontendKind::Cpp);
    assert!(frontend::should_build_file("main.ts"));
    assert!(!frontend::should_build_file("native.cpp"));
    assert!(!frontend::cpp::is_ready());
}

#[test]
fn scene_builds_arkts_and_skips_cpp_even_when_cpp_exts_are_enabled() {
    let root = std::env::temp_dir().join(format!("arkanalyzer_frontend_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ts"), "export function main(): void {}\n").unwrap();
    std::fs::write(root.join("native.cpp"), "int main() { return 0; }\n").unwrap();
    std::fs::write(root.join("native.h"), "int helper(void);\n").unwrap();
    let path = root.to_str().unwrap().to_string();

    let mut config = SceneConfig::new(None);
    config.options.support_file_exts = vec![".ts".to_string(), ".cpp".to_string(), ".h".to_string()];
    config.build_from_project_dir(&path, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);

    let project_files: Vec<String> = scene.get_files().into_iter().filter(|file| file.is_project_file()).map(|file| file.get_name(&scene.registry)).collect();
    assert!(project_files.iter().any(|name| name.ends_with("main.ts")), "ArkTS file must still build: {project_files:?}");
    assert!(
        project_files.iter().all(|name| !name.ends_with(".cpp") && !name.ends_with(".h")),
        "C++ files must be skipped, not parsed as ArkTS: {project_files:?}"
    );
    assert!(scene.get_file_by_path(&root.join("native.cpp").to_string_lossy()).is_none());
    assert!(scene.get_file_by_path(&root.join("main.ts").to_string_lossy()).is_some());

    let _ = std::fs::remove_dir_all(&root);
}
