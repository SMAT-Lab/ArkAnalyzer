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

use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

use crate::scene::Scene;

/// A project file's parsed syntax tree, with the UTF-16 source text its node positions index.
pub struct FileAst {
    pub arena: Arena,
    pub root: NodeId,
    pub text: Vec<u16>,
}

impl FileAst {
    pub fn node_count(&self) -> usize {
        self.arena.nodes.len()
    }

    pub fn view(&self) -> crate::frontend::arkts::builder::AstView<'_> {
        crate::frontend::arkts::builder::AstView { ast: &self.arena, text: &self.text }
    }
}

impl Scene {
    /// Returns the AST retained for a file id, if any.
    ///
    /// ASTs are kept only when SceneOptions::save_ast_by_default is enabled or when
    /// Scene::set_ast has been called. Otherwise use Scene::parse_ast to parse on demand.
    pub fn get_ast(&self, file_id: i32) -> Option<&FileAst> {
        self.asts.get(&file_id).map(|ast| ast.as_ref())
    }

    /// Stores (or replaces) the AST for a file id.
    pub fn set_ast(&mut self, file_id: i32, ast: FileAst) {
        self.asts.insert(file_id, Box::new(ast));
    }

    /// Drops the retained AST for a file id.
    pub fn clear_ast(&mut self, file_id: i32) -> bool {
        self.asts.remove(&file_id).is_some()
    }

    /// Parses the file's source again on demand: uses the retained source text when present,
    /// otherwise reads absolute_file_path from disk.
    pub fn parse_ast(&self, file_id: i32) -> Option<FileAst> {
        let file = self.get_file(file_id)?;
        let source_text = match file.get_code() {
            Some(code) => code.to_string(),
            None => std::fs::read_to_string(file.get_absolute_file_path()).ok()?,
        };
        let path = file.get_absolute_file_path();
        if !crate::frontend::should_build_file(path) {
            return None;
        }
        let ext = crate::config::files::extname(path);
        let parsed = super::build::parse_project_file_text(path, &source_text, &ext);
        Some(FileAst {
            arena: parsed.arena,
            root: parsed.root,
            text: source_text.encode_utf16().collect(),
        })
    }
}
