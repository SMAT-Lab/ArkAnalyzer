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

use arkanalyzer_core::graph::view_tree::{ViewTree, ViewTreeNode};
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_file::ArkFile;
use arkanalyzer_core::scene::Scene;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

const KNOWN_GAPS: &[&str] = &[];

struct Snapshot {
    name: String,
    attributes: BTreeSet<String>,
    state_values: BTreeSet<String>,
    children: Vec<Snapshot>,
}

fn snapshot(node: &Rc<std::cell::RefCell<ViewTreeNode>>) -> Snapshot {
    let borrowed = node.borrow();
    Snapshot {
        name: borrowed.name.clone(),
        attributes: borrowed.attributes.iter().map(|(name, _)| name.clone()).collect(),
        state_values: borrowed.state_value_names.iter().cloned().collect(),
        children: borrowed.children.iter().map(snapshot).collect(),
    }
}

fn render(snapshot: &Snapshot) -> String {
    let mut out = String::new();
    render_into(snapshot, 0, &mut out);
    out
}

fn render_into(snapshot: &Snapshot, depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(&snapshot.name);
    if !snapshot.attributes.is_empty() {
        out.push_str(&format!(" attrs=[{}]", snapshot.attributes.iter().cloned().collect::<Vec<_>>().join(",")));
    }
    if !snapshot.state_values.is_empty() {
        out.push_str(&format!(" states=[{}]", snapshot.state_values.iter().cloned().collect::<Vec<_>>().join(",")));
    }
    out.push('\n');
    for child in &snapshot.children {
        render_into(child, depth + 1, out);
    }
}

fn compare(expect: &Value, actual: &Snapshot, path: &str, diffs: &mut Vec<String>) {
    if expect.get("skip").and_then(Value::as_bool).unwrap_or(false) {
        return;
    }
    let expect_name = expect.get("name").and_then(Value::as_str).unwrap_or("<missing>");
    if expect_name != actual.name {
        diffs.push(format!("{path}: name expected {expect_name:?}, got {:?}", actual.name));
        return;
    }
    let expect_children = expect.get("children").and_then(Value::as_array);
    let expect_len = expect_children.map(Vec::len).unwrap_or(0);
    if expect_len != actual.children.len() {
        diffs.push(format!("{path}: children expected {expect_len}, got {}", actual.children.len()));
        return;
    }
    if let Some(attributes) = expect.get("attributes").and_then(Value::as_array) {
        let expect_set: BTreeSet<&str> = attributes.iter().filter_map(Value::as_str).collect();
        if expect_set.len() != actual.attributes.len() {
            diffs.push(format!(
                "{path}: attributes size expected {}, got {} ({:?})",
                expect_set.len(),
                actual.attributes.len(),
                actual.attributes
            ));
        } else if let Some(missing) = expect_set.iter().find(|name| !actual.attributes.contains(**name)) {
            diffs.push(format!("{path}: missing attribute {missing:?} in {:?}", actual.attributes));
        }
    }
    if let Some(state_values) = expect.get("stateValues").and_then(Value::as_array) {
        let expect_set: BTreeSet<&str> = state_values.iter().filter_map(Value::as_str).collect();
        if expect_set.len() != actual.state_values.len() {
            diffs.push(format!(
                "{path}: stateValues size expected {}, got {} ({:?})",
                expect_set.len(),
                actual.state_values.len(),
                actual.state_values
            ));
        } else if let Some(unexpected) = actual.state_values.iter().find(|name| !expect_set.contains(name.as_str())) {
            diffs.push(format!("{path}: unexpected stateValue {unexpected:?}"));
        }
    } else if !actual.state_values.is_empty() {
        diffs.push(format!("{path}: unexpected stateValues {:?}", actual.state_values));
    }
    for (index, child) in actual.children.iter().enumerate() {
        compare(&expect_children.unwrap()[index], child, &format!("{path}/{index}"), diffs);
    }
}

fn resource_root() -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/viewtree");
    assert!(root.is_dir(), "viewtree resources not found at {root:?}; run the test from the repository checkout");
    root
}

fn scene_key(scene_spec: &Value) -> String {
    format!(
        "{}:{}",
        scene_spec.get("kind").and_then(Value::as_str).unwrap_or_default(),
        scene_spec.get("dir").and_then(Value::as_str).unwrap_or_default()
    )
}

fn build_scene(scene_spec: &Value) -> Scene {
    let root = resource_root();
    let kind = scene_spec.get("kind").and_then(Value::as_str).unwrap_or_default();
    let mut config = arkanalyzer_core::config::SceneConfig::new(None);
    if kind == "projectJson" {
        let config_path = root.join(scene_spec.get("config").and_then(Value::as_str).unwrap_or_default());
        let text = std::fs::read_to_string(&config_path).expect("read scene config");
        let mut json: Value = serde_json::from_str(&text).expect("parse scene config");
        let project_dir = config_path.parent().expect("project dir");
        json["targetProjectDirectory"] = Value::String(project_dir.to_string_lossy().to_string());
        let rewritten = std::env::temp_dir().join("arkanalyzer-viewtree-scene.json");
        std::fs::write(&rewritten, serde_json::to_string(&json).unwrap()).expect("write scene config");
        config.build_from_json(rewritten.to_str().unwrap());
    } else {
        let dir = scene_spec.get("dir").and_then(Value::as_str).unwrap_or(".");
        let project = root.join(dir);
        config.build_from_project_dir(project.to_str().unwrap(), &[]);
    }
    let mut scene = Scene::new();
    if kind == "projectJson" {
        let options = arkanalyzer_core::scene::ModuleBuildOptions {
            dispose_modules: false,
            ..Default::default()
        };
        scene.build_scene_by_module(&config, &options);
    } else {
        scene.build_scene_from_project_dir(&config);
    }
    scene.infer_types(1);
    scene
}

fn find_file(scene: &Scene, name: &str) -> Option<ArkFile> {
    scene.get_files().into_iter().find(|file| file.get_name(&scene.registry).ends_with(name))
}

fn find_class(scene: &Scene, file: &ArkFile, namespace: Option<&str>, name: &str) -> Option<ArkClass> {
    match namespace {
        Some(namespace) => file
            .get_namespaces(&scene.registry)
            .into_iter()
            .find(|ns| ns.get_name(&scene.registry) == namespace)
            .and_then(|ns| ns.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name)),
        None => file.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name),
    }
}

fn tree_for_class(scene: &Scene, class: &ArkClass) -> ViewTree {
    arkanalyzer_core::graph::view_tree_builder::build_view_tree(scene, class)
}

#[test]
fn matches_typescript_view_tree_expectations() {
    let golden_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/viewtree/viewtree-cases.json");
    let golden: Value = serde_json::from_str(&std::fs::read_to_string(&golden_path).expect("viewtree-cases.json")).expect("parse viewtree-cases.json");
    let scenes = golden.get("scenes").and_then(Value::as_object).expect("scenes");
    let cases = golden.get("cases").and_then(Value::as_array).expect("cases");
    let mut cache: HashMap<String, Scene> = HashMap::new();
    let mut failures: Vec<(String, Vec<String>)> = Vec::new();
    let mut skipped: Vec<&str> = Vec::new();
    for case in cases {
        let id = case.get("id").and_then(Value::as_str).unwrap_or("<unknown>");
        if case.get("skipReason").and_then(Value::as_str).is_some() {
            skipped.push(id);
            continue;
        }
        let scene_spec = scenes.get(case.get("scene").and_then(Value::as_str).unwrap_or_default()).expect("scene spec");
        let key = scene_key(scene_spec);
        let scene = cache.entry(key).or_insert_with(|| build_scene(scene_spec));
        let file_name = case.get("file").and_then(Value::as_str).unwrap_or_default();
        let Some(file) = find_file(scene, file_name) else {
            failures.push((id.to_string(), vec![format!("file {file_name} not found")]));
            continue;
        };
        let expect = case.get("expect").expect("expect");
        let tree = if let Some(method_name) = case.get("method").and_then(Value::as_str) {
            let _ = method_name;
            failures.push((id.to_string(), vec!["method-level view tree is not implemented".to_string()]));
            continue;
        } else {
            let class_name = case.get("class").and_then(Value::as_str).unwrap_or_default();
            let namespace = case.get("namespace").and_then(Value::as_str);
            let Some(class) = find_class(scene, &file, namespace, class_name) else {
                failures.push((id.to_string(), vec![format!("class {class_name} not found in {file_name}")]));
                continue;
            };
            tree_for_class(scene, &class)
        };
        let Some(root) = tree.get_root() else {
            failures.push((id.to_string(), vec!["view tree is empty".to_string()]));
            continue;
        };
        let actual = snapshot(&root);
        let mut diffs: Vec<String> = Vec::new();
        compare(expect, &actual, "", &mut diffs);
        if !diffs.is_empty() {
            diffs.push(format!("actual tree:\n{}", render(&actual)));
            failures.push((id.to_string(), diffs));
        }
    }

    let failing: BTreeSet<&str> = failures.iter().map(|(id, _)| id.as_str()).collect();
    let known: BTreeSet<&str> = KNOWN_GAPS.iter().copied().collect();
    let unexpected: Vec<&str> = failing.difference(&known).copied().collect();
    let fixed: Vec<&str> = known.difference(&failing).copied().collect();
    let verbose = std::env::var("VT_GOLDEN_VERBOSE").ok().as_deref() == Some("1");
    for (id, diffs) in &failures {
        if verbose || unexpected.contains(&id.as_str()) {
            eprintln!("FAIL {id}");
            for diff in diffs {
                eprintln!("  {diff}");
            }
        }
    }
    if verbose {
        eprintln!(
            "golden summary: {} cases, {} failing ({} not in KNOWN_GAPS), {} known gaps now passing",
            cases.len(),
            failures.len(),
            unexpected.len(),
            fixed.len()
        );
    }
    if !fixed.is_empty() {
        eprintln!("gap cases that now pass (remove from KNOWN_GAPS): {fixed:?}");
    }
    assert!(unexpected.is_empty(), "{} golden cases regressed: {unexpected:?}", unexpected.len());
}
