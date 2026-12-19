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
use arkanalyzer_core::save::snapshot::dump_scene_snapshot;
use arkanalyzer_core::scene::Scene;
use serde_json::Value;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/query");

fn build_scene() -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

fn column<'a>(snapshot: &'a Value, entity: &str, name: &str) -> &'a Vec<Value> {
    snapshot[entity][name].as_array().unwrap_or_else(|| panic!("missing {entity}.{name}"))
}

#[test]
fn snapshot_columns_align_with_the_model() {
    let scene = build_scene();
    let snapshot: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("json");

    assert_eq!(snapshot["version"], 1);
    assert_eq!(snapshot["includeSdk"], false);
    assert_eq!(snapshot["counts"]["files"], scene.get_files().len());
    assert_eq!(snapshot["counts"]["classes"], scene.get_classes().len());
    assert_eq!(snapshot["counts"]["methods"], scene.get_methods().len());
    assert_eq!(snapshot["counts"]["fields"], scene.get_fields().len());
    let imports: usize = scene.get_files().iter().map(|file| file.import_infos.len()).sum();
    let exports: usize = scene.get_files().iter().map(|file| file.export_infos.len()).sum();
    assert_eq!(snapshot["counts"]["imports"], imports);
    assert_eq!(snapshot["counts"]["exports"], exports);

    let entities: [(&str, usize, &[&str]); 6] = [
        ("files", scene.get_files().len(), &["id", "name", "path", "language", "project", "classCount"]),
        (
            "classes",
            scene.get_classes().len(),
            &["id", "fileId", "namespaceId", "name", "category", "modifiers", "decorators", "project"],
        ),
        (
            "methods",
            scene.get_methods().len(),
            &[
                "id",
                "classId",
                "name",
                "signature",
                "static",
                "abstract",
                "generated",
                "hasBody",
                "blocks",
                "statements",
                "decorators",
                "project",
            ],
        ),
        ("fields", scene.get_fields().len(), &["id", "classId", "name", "type", "static", "decorators"]),
        ("imports", imports, &["fileId", "name", "originName", "from", "kind", "kindTag"]),
        ("exports", exports, &["fileId", "name", "originName", "from", "clauseType"]),
    ];
    for (entity, count, names) in entities {
        for name in names {
            assert_eq!(column(&snapshot, entity, name).len(), count, "{entity}.{name}");
        }
    }
}

#[test]
fn snapshot_carries_signatures_categories_and_body_sizes() {
    let scene = build_scene();
    let snapshot: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("json");

    let names = column(&snapshot, "classes", "name");
    assert!(names.contains(&Value::String("Foo".to_string())));
    assert!(names.contains(&Value::String("Baz".to_string())));

    let signatures = column(&snapshot, "methods", "signature");
    let signature_text: Vec<&str> = signatures.iter().filter_map(Value::as_str).collect();
    assert!(signature_text.iter().any(|text| text.contains("bar(")), "{signature_text:?}");
    assert!(signature_text.iter().any(|text| text.contains("create(")), "{signature_text:?}");

    let has_body = column(&snapshot, "methods", "hasBody");
    assert!(has_body.iter().any(Value::is_boolean));
    let blocks = column(&snapshot, "methods", "blocks");
    assert!(blocks.iter().filter_map(Value::as_u64).any(|count| count > 0));

    let field_types = column(&snapshot, "fields", "type");
    assert!(field_types.contains(&Value::String("number".to_string())), "{field_types:?}");
    let field_names = column(&snapshot, "fields", "name");
    assert!(field_names.contains(&Value::String("field".to_string())));
}

#[test]
fn snapshot_can_include_sdk_declarations() {
    let scene = build_scene();
    let project_only: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("json");
    let with_sdk: Value = serde_json::from_str(&dump_scene_snapshot(&scene, true)).expect("json");

    assert!(with_sdk["counts"]["files"].as_u64().unwrap() > project_only["counts"]["files"].as_u64().unwrap());
    assert!(with_sdk["counts"]["classes"].as_u64().unwrap() > project_only["counts"]["classes"].as_u64().unwrap());
    let project_flags = column(&with_sdk, "files", "project");
    assert!(project_flags.iter().any(|flag| flag == &Value::Bool(false)));
}

#[test]
fn snapshot_carries_import_and_export_edges() {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/resources/exports");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let snapshot: Value = serde_json::from_str(&dump_scene_snapshot(&scene, false)).expect("json");
    assert!(snapshot["counts"]["imports"].as_u64().unwrap() > 0, "{snapshot}");
    assert!(snapshot["counts"]["exports"].as_u64().unwrap() > 0, "{snapshot}");
    let names = column(&snapshot, "imports", "name");
    assert!(names.iter().any(|name| name.as_str().is_some()), "{names:?}");
}
