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

//! Attaches leading/trailing comments and JSDoc to models from the source text.

use crate::base::position::{FullPosition, build_line_starts, line_index_of_position};
use crate::config::SceneOptions;
use crate::model::ark_base_model::BaseModel;
use crate::model::ark_class::ArkClass;
use crate::model::ark_file::ArkFile;
use crate::model::ark_metadata::{ArkMetadataKind, ArkMetadataType, CommentItem, JsDocBlock, JsDocParamItem, JsDocReturnItem, JsDocTagItem, JsDocThrowItem};
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;

#[derive(Clone, Copy, Debug)]
struct CommentRange {
    start: usize,
    end: usize,
}

struct MetadataText<'a> {
    text: &'a [u16],
    comments: &'a [CommentRange],
    line_starts: &'a [u32],
}

fn is_line_break(ch: u16) -> bool {
    ch == 10 || ch == 13 || ch == 0x2028 || ch == 0x2029
}

fn is_space(ch: u16) -> bool {
    ch == 9 || ch == 11 || ch == 12 || ch == 32 || ch == 0xa0 || ch == 0xfeff
}

fn skip_string(text: &[u16], mut index: usize) -> usize {
    let quote = text[index];
    index += 1;
    while index < text.len() {
        let ch = text[index];
        if ch == '\\' as u16 {
            index += 2;
            continue;
        }
        if ch == quote {
            return index + 1;
        }
        index += 1;
    }
    text.len()
}

fn skip_line_comment(text: &[u16], mut index: usize) -> usize {
    while index < text.len() && !is_line_break(text[index]) {
        index += 1;
    }
    index
}

fn skip_block_comment(text: &[u16], mut index: usize) -> usize {
    while index + 1 < text.len() && !(text[index] == '*' as u16 && text[index + 1] == '/' as u16) {
        index += 1;
    }
    (index + 2).min(text.len())
}

fn scan_comments(text: &[u16]) -> Vec<CommentRange> {
    let mut comments = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let ch = text[index];
        if ch == '/' as u16 && index + 1 < text.len() {
            let next = text[index + 1];
            if next == '/' as u16 {
                let start = index;
                index += 2;
                index = skip_line_comment(text, index);
                comments.push(CommentRange { start, end: index });
                continue;
            }
            if next == '*' as u16 {
                let start = index;
                index += 2;
                index = skip_block_comment(text, index);
                comments.push(CommentRange { start, end: index });
                continue;
            }
        }
        if ch == '\'' as u16 || ch == '"' as u16 || ch == '`' as u16 {
            index = skip_string(text, index);
            continue;
        }
        index += 1;
    }
    comments
}

fn only_whitespace(text: &[u16], from: usize, to: usize) -> bool {
    from <= to && to <= text.len() && text[from..to].iter().all(|&ch| is_space(ch) || is_line_break(ch))
}

fn only_inline_whitespace(text: &[u16], from: usize, to: usize) -> bool {
    from <= to && to <= text.len() && text[from..to].iter().all(|&ch| is_space(ch))
}

fn leading_scan_origin(text: &[u16], line_starts: &[u32], offset: usize) -> usize {
    let mut line = line_index_of_position(line_starts, offset as u32);
    while line > 0 {
        let line_start = line_starts[line] as usize;
        let previous_start = line_starts[line - 1] as usize;
        let previous = String::from_utf16_lossy(&text[previous_start..line_start]);
        let previous = previous.trim();
        if previous.starts_with('@') {
            line -= 1;
            continue;
        }
        return line_start;
    }
    0
}

fn leading_ranges(comments: &[CommentRange], text: &[u16], line_starts: &[u32], position: usize) -> Vec<CommentRange> {
    let mut result = Vec::new();
    let mut cursor = position;
    for comment in comments.iter().rev() {
        if comment.end > cursor {
            continue;
        }
        if !only_whitespace(text, comment.end, cursor) {
            break;
        }
        cursor = comment.start;
        let line = line_index_of_position(line_starts, comment.start as u32);
        let line_start = line_starts.get(line).copied().unwrap_or(0) as usize;
        if !only_inline_whitespace(text, line_start, comment.start) {
            continue;
        }
        result.push(*comment);
    }
    result.reverse();
    result
}

fn trailing_ranges(comments: &[CommentRange], text: &[u16], position: usize) -> Vec<CommentRange> {
    let mut result = Vec::new();
    let mut cursor = position;
    for comment in comments {
        if comment.start < cursor {
            continue;
        }
        if !only_inline_whitespace(text, cursor, comment.start) {
            break;
        }
        result.push(*comment);
        cursor = comment.end;
    }
    result
}

fn comment_items(text: &[u16], line_starts: &[u32], ranges: &[CommentRange]) -> Vec<CommentItem> {
    ranges
        .iter()
        .map(|range| {
            let slice: Vec<u16> = text[range.start..range.end].to_vec();
            let content = String::from_utf16_lossy(&slice).replace("\r\n", "\n");
            let position = FullPosition::build_from_offsets(line_starts, range.start as u32, range.end as u32);
            CommentItem { content, position }
        })
        .collect()
}

fn offset_of(position: &FullPosition, line_starts: &[u32]) -> Option<usize> {
    if position.get_first_line() <= 0 {
        return None;
    }
    let line = (position.get_first_line() - 1) as usize;
    let start = *line_starts.get(line)? as usize;
    Some(start + (position.get_first_col().max(1) - 1) as usize)
}

fn end_offset_of(position: &FullPosition, line_starts: &[u32]) -> Option<usize> {
    if position.get_last_line() <= 0 {
        return offset_of(position, line_starts);
    }
    let line = (position.get_last_line() - 1) as usize;
    let start = *line_starts.get(line)? as usize;
    Some(start + position.get_last_col().max(1) as usize)
}

fn split_tag(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('@')?;
    let split = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (tag, tail) = rest.split_at(split);
    Some((tag, tail.trim()))
}

fn take_braced(text: &str) -> (Option<String>, &str) {
    let trimmed = text.trim_start();
    if !trimmed.starts_with('{') {
        return (None, trimmed);
    }
    let Some(end) = trimmed.find('}') else {
        return (None, trimmed);
    };
    let type_ = trimmed[1..end].trim();
    (if type_.is_empty() { None } else { Some(type_.to_string()) }, trimmed[end + 1..].trim())
}

fn parse_jsdoc(content: &str) -> JsDocBlock {
    let mut block = JsDocBlock::default();
    let mut description_lines: Vec<String> = Vec::new();
    for raw in content.lines() {
        let line = raw.trim_start();
        let line = line.strip_prefix("/**").unwrap_or(line);
        let line = line.strip_prefix("/*").unwrap_or(line);
        let line = line.strip_suffix("*/").unwrap_or(line);
        let line = line.trim_start_matches('*').trim();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with('@') {
            description_lines.push(line.to_string());
            continue;
        }
        let Some((tag, tail)) = split_tag(line) else {
            continue;
        };
        match tag {
            "param" => {
                let (type_, rest) = take_braced(tail);
                let mut parts = rest.splitn(2, char::is_whitespace);
                let name = parts.next().unwrap_or("").to_string();
                let description = parts.next().unwrap_or("").trim().trim_start_matches('-').trim().to_string();
                if !name.is_empty() {
                    block.params.push(JsDocParamItem { name, type_, description });
                    continue;
                }
            }
            "returns" | "return" => {
                let (type_, rest) = take_braced(tail);
                block.returns.push(JsDocReturnItem {
                    type_,
                    description: rest.trim().to_string(),
                });
                continue;
            }
            "throws" | "throw" => {
                let (type_, rest) = take_braced(tail);
                block.throws.push(JsDocThrowItem {
                    type_,
                    description: rest.trim().to_string(),
                });
                continue;
            }
            _ => {
                block.tags.push(JsDocTagItem {
                    name: tag.to_string(),
                    description: tail.trim().to_string(),
                });
                continue;
            }
        }
        block.tags.push(JsDocTagItem {
            name: tag.to_string(),
            description: tail.trim().to_string(),
        });
    }
    block.description = description_lines.join("\n").trim().to_string();
    block
}

fn attach(base: &mut BaseModel, position: &FullPosition, text: &[u16], comments: &[CommentRange], line_starts: &[u32], options: &SceneOptions) {
    let Some(start) = offset_of(position, line_starts) else {
        return;
    };
    if options.enable_leading_comments || options.enable_jsdoc {
        let ranges = leading_ranges(comments, text, line_starts, leading_scan_origin(text, line_starts, start));
        let items = comment_items(text, line_starts, &ranges);
        if options.enable_leading_comments && !items.is_empty() {
            base.set_metadata(ArkMetadataKind::LeadingComments, ArkMetadataType::Comments(items.clone()));
        }
        if options.enable_jsdoc {
            let blocks: Vec<JsDocBlock> = items.iter().filter(|item| item.content.starts_with("/**")).map(|item| parse_jsdoc(&item.content)).collect();
            if !blocks.is_empty() {
                base.set_metadata(ArkMetadataKind::JsDoc, ArkMetadataType::JsDoc(blocks));
            }
        }
    }
    if options.enable_trailing_comments {
        if let Some(end) = end_offset_of(position, line_starts) {
            let items = comment_items(text, line_starts, &trailing_ranges(comments, text, end));
            if !items.is_empty() {
                base.set_metadata(ArkMetadataKind::TrailingComments, ArkMetadataType::Comments(items));
            }
        }
    }
}

fn leading_items(text: &[u16], comments: &[CommentRange], line_starts: &[u32], position: &FullPosition, options: &SceneOptions) -> Vec<CommentItem> {
    if !options.enable_leading_comments {
        return Vec::new();
    }
    let Some(start) = offset_of(position, line_starts) else {
        return Vec::new();
    };
    let ranges = leading_ranges(comments, text, line_starts, leading_scan_origin(text, line_starts, start));
    comment_items(text, line_starts, &ranges)
}

fn attach_statements(
    arena: &crate::base::ir::IrArena,
    cfgs: &[crate::graph::cfg::Cfg],
    method: &ArkMethod,
    metadata: MetadataText<'_>,
    options: &SceneOptions,
    stmt_comments: &mut std::collections::HashMap<u32, Vec<CommentItem>>,
) {
    let MetadataText { text, comments, line_starts } = metadata;
    if !options.enable_leading_comments {
        return;
    }
    let Some(body) = method.get_body() else {
        return;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return;
    };
    let Some(cfg) = cfgs.get(cfg_id as usize) else {
        return;
    };
    let mut anchors: std::collections::BTreeMap<i32, (u32, FullPosition)> = std::collections::BTreeMap::new();
    for stmt_id in cfg.iter_stmts() {
        let Some(position) = arena.stmt(stmt_id).get_origin_full_position() else {
            continue;
        };
        let first_line = position.get_first_line();
        if first_line <= 0 {
            continue;
        }
        anchors
            .entry(first_line)
            .and_modify(|anchor| {
                if stmt_id.get() < anchor.0 {
                    anchor.0 = stmt_id.get();
                    anchor.1 = position;
                }
            })
            .or_insert((stmt_id.get(), position));
    }
    for (_, (stmt_id, position)) in anchors {
        let items = leading_items(text, comments, line_starts, &position, options);
        if !items.is_empty() {
            stmt_comments.insert(stmt_id, items);
        }
    }
}

/// Populates comment and JSDoc metadata for every model declared by `file`.
pub fn attach_file_metadata(
    reg: &mut Registry,
    file: &mut ArkFile,
    source_text: &str,
    options: &SceneOptions,
    arena: &crate::base::ir::IrArena,
    cfgs: &[crate::graph::cfg::Cfg],
) -> std::collections::HashMap<u32, Vec<CommentItem>> {
    let mut stmt_comments = std::collections::HashMap::new();
    if !options.enable_leading_comments && !options.enable_trailing_comments && !options.enable_jsdoc {
        return stmt_comments;
    }
    let text: Vec<u16> = source_text.encode_utf16().collect();
    let line_starts = file.get_line_starts().map(|starts| starts.to_vec()).unwrap_or_else(|| build_line_starts(&text));
    let comments = scan_comments(&text);

    let mut class_ids: Vec<u32> = file.get_top_class_sig_ids().iter().copied().collect();
    let mut namespace_ids: Vec<u32> = file.get_top_namespace_sig_ids().to_vec();
    while let Some(namespace_id) = namespace_ids.pop() {
        let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(namespace_id as usize) else {
            continue;
        };
        class_ids.extend(namespace.get_top_class_sig_ids().iter().copied());
        namespace_ids.extend(namespace.get_top_namespace_sig_ids().iter().copied());
        let Some(mut model) = reg.namespace_sig_canonicalizer.get_model(namespace_id as usize).cloned() else {
            continue;
        };
        let Some(position) = model.origin_full_positions.first().copied() else {
            continue;
        };
        attach(&mut model.base, &position, &text, &comments, &line_starts, options);
        reg.namespace_sig_canonicalizer.set_model(namespace_id as usize, model);
    }

    for class_id in class_ids {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id as usize).cloned() else {
            continue;
        };
        if let Some(position) = class.origin_full_position {
            let mut updated = class.clone();
            attach(&mut updated.base, &position, &text, &comments, &line_starts, options);
            reg.class_sig_canonicalizer.set_model(class_id as usize, updated.clone());
        }
        attach_class_members(
            reg,
            &class,
            MetadataText {
                text: &text,
                comments: &comments,
                line_starts: &line_starts,
            },
            options,
            arena,
            cfgs,
            &mut stmt_comments,
        );
    }

    for info in std::sync::Arc::make_mut(&mut file.import_infos).values_mut() {
        let position = info.origin_full_position;
        attach(&mut info.base, &position, &text, &comments, &line_starts, options);
    }
    for info in std::sync::Arc::make_mut(&mut file.export_infos).values_mut() {
        let position = info.origin_full_position;
        attach(&mut info.base, &position, &text, &comments, &line_starts, options);
    }
    stmt_comments
}

fn attach_class_members(
    reg: &mut Registry,
    class: &ArkClass,
    metadata: MetadataText<'_>,
    options: &SceneOptions,
    arena: &crate::base::ir::IrArena,
    cfgs: &[crate::graph::cfg::Cfg],
    stmt_comments: &mut std::collections::HashMap<u32, Vec<CommentItem>>,
) {
    let MetadataText { text, comments, line_starts } = metadata;
    for &field_id in class.top_field_sig_ids.iter().chain(class.top_static_field_sig_ids.iter()) {
        let Some(field) = reg.field_sig_canonicalizer.get_model(field_id as usize).cloned() else {
            continue;
        };
        let position = field.get_origin_full_position();
        let mut updated = field.clone();
        attach(&mut updated.base, &position, text, comments, line_starts, options);
        reg.field_sig_canonicalizer.set_model(field_id as usize, updated);
    }
    for method in class.get_methods(reg, true) {
        let Some(method_id) = method.get_method_sig_id() else {
            continue;
        };
        let position = method
            .impl_origin_full_position
            .or_else(|| method.declare_origin_full_positions.as_ref().and_then(|positions| positions.first().copied()));
        if let Some(position) = position {
            let mut updated = method.clone();
            attach(&mut updated.base, &position, text, comments, line_starts, options);
            reg.method_sig_canonicalizer.set_model(method_id as usize, updated);
        }
        attach_statements(arena, cfgs, &method, MetadataText { text, comments, line_starts }, options, stmt_comments);
    }
}
