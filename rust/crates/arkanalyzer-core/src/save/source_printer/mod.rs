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

mod body;
mod control_flow;
mod declarations;
mod types;
mod values;

#[cfg(test)]
mod tests;

use crate::model::ark_file::ArkFile;
use crate::model::ark_metadata::CommentItem;
use crate::scene::Scene;
use declarations::push_default_class_items;
use declarations::render_class;
use declarations::render_export_lines;
use declarations::render_imports;
use declarations::render_namespace;

const INDENT: &str = "  ";

struct SourceItem {
    line: f64,
    order: usize,
    text: String,
}

fn comment_text(comments: &[CommentItem], indent: &str) -> String {
    let mut out = String::new();
    for comment in comments {
        out.push_str(indent);
        out.push_str(&comment.content);
        out.push('\n');
    }
    out
}

fn render_items(mut items: Vec<SourceItem>) -> String {
    items.sort_by(|left, right| left.line.partial_cmp(&right.line).unwrap_or(std::cmp::Ordering::Equal).then(left.order.cmp(&right.order)));
    let mut out = String::new();
    for item in items {
        out.push_str(&item.text);
    }
    out
}

#[doc(alias = "dumpFileToSource")]
pub fn dump_file_to_source(scene: &mut Scene, file: &ArkFile) -> String {
    let reg = &scene.registry;
    let mut items: Vec<SourceItem> = Vec::new();
    for (line, text) in render_imports(file) {
        let order = items.len();
        items.push(SourceItem { line: line as f64, order, text });
    }
    for namespace in file.get_namespaces(reg) {
        let order = items.len();
        items.push(SourceItem {
            line: namespace.origin_full_positions.first().map(|position| position.get_first_line()).unwrap_or(0) as f64,
            order,
            text: render_namespace(scene, &namespace, 0),
        });
    }
    for class in file.get_classes(reg) {
        if class.is_default_ark_class(reg) {
            push_default_class_items(scene, &class, 0, &mut items);
            continue;
        }
        if class.get_name(reg).starts_with("%AC") {
            continue;
        }
        let order = items.len();
        items.push(SourceItem {
            line: class.get_origin_full_position().map(|position| position.get_first_line()).unwrap_or(0) as f64,
            order,
            text: render_class(scene, &class, 0),
        });
    }
    for (line, text) in render_export_lines(scene, file) {
        let order = items.len();
        items.push(SourceItem { line: line as f64, order, text });
    }
    render_items(items)
}

#[doc(alias = "dumpProjectSource")]
pub fn dump_project_source(scene: &mut Scene) -> String {
    let files = scene.get_files();
    let mut out = String::new();
    for file in files {
        out.push_str(&format!("// {}\n", file.get_name(&scene.registry)));
        out.push_str(&dump_file_to_source(scene, &file));
        out.push('\n');
    }
    out
}
