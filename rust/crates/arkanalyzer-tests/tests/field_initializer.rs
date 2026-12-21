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
use arkanalyzer_core::base::ir::StmtKind;
use arkanalyzer_core::config::SceneConfig;
use std::path::Path;

fn scene() -> Scene {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join("tests/resources/model/field");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project.to_string_lossy(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

#[test]
fn field_initializers_are_attached_without_dummy_statements() {
    let scene = scene();
    let mut checked = 0;
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for field in class.get_fields(&scene.registry) {
                checked += usize::from(check_field_initializer(&scene, &field));
            }
        }
    }
    assert!(checked > 0, "at least one field must expose an initializer");
}

fn check_field_initializer(scene: &Scene, field: &arkanalyzer::ArkField) -> bool {
    let initializer = field.get_initializer();
    if initializer.is_empty() {
        return false;
    }
    for &stmt in initializer {
        assert!(
            !matches!(scene.ir_arena.stmt(stmt.into()).kind, StmtKind::Dummy { .. }),
            "a Dummy statement leaked into the initializer of {}",
            field.get_name(&scene.registry)
        );
    }
    let last = *initializer.last().expect("initializer");
    assert!(
        matches!(scene.ir_arena.stmt(last.into()).kind, StmtKind::Assign { .. }),
        "the last initializer statement must be an assignment, got {}",
        scene.ir_arena.stmt_to_string(&scene.registry, last.into(), 0)
    );
    true
}
