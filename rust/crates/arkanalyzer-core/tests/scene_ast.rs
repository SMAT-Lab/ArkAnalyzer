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

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/comments/project");

fn build(save_ast: bool) -> Scene {
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(PROJECT, &[]);
    config.options.save_ast_by_default = save_ast;
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene
}

#[test]
fn save_ast_by_default_retains_the_parsed_tree() {
    let scene = build(true);
    let file = scene.get_files().into_iter().next().expect("project file");
    let id = file.get_file_sig_id();
    let ast = scene.get_ast(id).expect("retained ast");
    assert!(ast.node_count() > 0);
    assert!(!ast.text.is_empty());
    assert!(ast.arena.get(ast.root).kind > 0, "root node is addressable");
    assert_eq!(ast.view().ast.nodes.len(), ast.node_count());
    assert_eq!(ast.view().text.len(), ast.text.len());
}

#[test]
fn get_ast_is_opt_in_and_parse_ast_works_on_demand() {
    let scene = build(false);
    let file = scene.get_files().into_iter().next().expect("project file");
    let id = file.get_file_sig_id();
    assert!(scene.get_ast(id).is_none(), "no AST is retained unless asked for");
    let ast = scene.parse_ast(id).expect("on-demand parse must work from disk");
    assert!(ast.node_count() > 0);
    assert!(!ast.text.is_empty());
}

#[test]
fn parse_ast_matches_the_retained_ast() {
    let retained = build(true);
    let id = retained.get_files()[0].get_file_sig_id();
    let on_demand = retained.parse_ast(id).expect("on demand");
    let kept = retained.get_ast(id).expect("retained");
    assert_eq!(on_demand.arena.nodes.len(), kept.arena.nodes.len());
    assert_eq!(on_demand.root, kept.root);
    assert_eq!(on_demand.text, kept.text);
}

#[test]
fn set_ast_installs_a_tree_and_clear_ast_drops_it() {
    let mut scene = build(false);
    let id = scene.get_files()[0].get_file_sig_id();
    let ast = scene.parse_ast(id).expect("parse");
    let count = ast.node_count();
    scene.set_ast(id, ast);
    assert_eq!(scene.get_ast(id).map(|ast| ast.node_count()), Some(count));
    assert!(scene.clear_ast(id));
    assert!(scene.get_ast(id).is_none());
    assert!(!scene.clear_ast(id));
}

#[test]
fn save_ast_by_default_is_a_json_option() {
    let options = serde_json::json!({"saveAstByDefault": true});
    let config = SceneConfig::new(Some(&options));
    assert!(config.options.save_ast_by_default);
    assert!(!SceneConfig::new(None).options.save_ast_by_default);
}
