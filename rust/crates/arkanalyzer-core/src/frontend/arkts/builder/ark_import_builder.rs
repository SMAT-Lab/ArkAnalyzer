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

#![allow(clippy::field_reassign_with_default)]

use crate::base::ir::IrArena;
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::{ImportInfo, import_type};
use arkanalyzer_parser::ast::{Arena, NodeId};

#[doc(alias = "buildImportInfo")]
pub fn build_import_info(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], ark_file: &ArkFile, temp_index: &mut u32, arena: &mut IrArena) -> Vec<ImportInfo> {
    match ast.get(node).kind {
        275 => build_import_declaration_node(ast, node, text, line_starts, ark_file, temp_index, arena),
        274 => build_import_equals_declaration_node(ast, node, text, line_starts, ark_file, arena),
        _ => Vec::new(),
    }
}

fn build_import_equals_declaration_node(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], ark_file: &ArkFile, arena: &mut IrArena) -> Vec<ImportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let mut modifiers = 0u32;
    if ast.get(node).bool_field("isTypeOnly") {
        modifiers |= modifier_type::TYPE;
    }
    let module_ref = match ast.get(node).node_field("moduleReference") {
        Some(m) => m,
        None => return Vec::new(),
    };
    if ast.get(module_ref).kind != 286 {
        return Vec::new();
    }
    let expr = match ast.get(module_ref).node_field("expression") {
        Some(e) => e,
        None => return Vec::new(),
    };
    if ast.get(expr).kind != 10 {
        return Vec::new();
    }
    let import_from = ast.get(expr).str_field("text").unwrap_or("");
    let name = ast.get(node).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("")).unwrap_or_default();
    let mut info = ImportInfo::default();
    info.import_clause_name = arena.intern_shared(name);
    info.set_import_type_tag(import_type::EQUALS_IMPORT);
    info.import_from = Some(arena.intern_shared(import_from));
    info.origin_full_position = origin;
    info.base.set_modifiers(modifiers);
    info.declaring_file_id = ark_file.get_file_sig_id();
    vec![info]
}

fn empty_import_name(temp_index: &mut u32) -> String {
    let name = format!("%Empty{}", temp_index);
    *temp_index += 1;
    name
}

fn import_info_without_item(name: &str, tag: u32, import_from: &str, origin: crate::base::position::FullPosition, modifiers: u32, declaring_file_id: i32, arena: &mut IrArena) -> ImportInfo {
    let mut info = ImportInfo::default();
    info.import_clause_name = arena.intern_shared(name);
    info.set_import_type_tag(tag);
    info.import_from = Some(arena.intern_shared(import_from));
    info.origin_full_position = origin;
    info.base.set_modifiers(modifiers);
    info.declaring_file_id = declaring_file_id;
    info
}

struct ImportBuildContext<'a> {
    ast: &'a Arena,
    text: &'a [u16],
    line_starts: &'a [u32],
    import_from: &'a str,
    origin: crate::base::position::FullPosition,
    modifiers: u32,
    declaring_file_id: i32,
}

fn append_named_bindings(context: &ImportBuildContext<'_>, named_bindings: NodeId, infos: &mut Vec<ImportInfo>, temp_index: &mut u32, arena: &mut IrArena) -> bool {
    match context.ast.get(named_bindings).kind {
        278 => {
            let elements = context.ast.get(named_bindings).nodes_field("elements");
            if elements.is_empty() {
                infos.push(import_info_without_item(
                    &empty_import_name(temp_index),
                    import_type::NONE_IMPORT,
                    context.import_from,
                    context.origin,
                    context.modifiers,
                    context.declaring_file_id,
                    arena,
                ));
                return true;
            }
            for &el in &elements {
                let name_node = match context.ast.get(el).node_field("name") {
                    Some(n) => n,
                    None => continue,
                };
                if context.ast.get(name_node).kind != 79 {
                    continue;
                }
                let mut modifier = context.modifiers;
                if context.ast.get(el).bool_field("isTypeOnly") {
                    modifier |= modifier_type::TYPE;
                }
                let mut info = import_info_without_item(
                    context.ast.get(name_node).str_field("escapedText").unwrap_or(""),
                    import_type::NAMED_IMPORTS_IMPORT,
                    context.import_from,
                    context.origin,
                    modifier,
                    context.declaring_file_id,
                    arena,
                );
                info.item_origin_full_position = Some(full_position_from_node(context.ast, el, context.text, context.line_starts));
                if let Some(prop) = context.ast.get(el).node_field("propertyName")
                    && context.ast.get(prop).kind == 79
                {
                    info.name_before_as = Some(arena.intern_shared(context.ast.get(prop).str_field("escapedText").unwrap_or("")));
                }
                infos.push(info);
            }
        }
        277 => {
            if let Some(name_node) = context.ast.get(named_bindings).node_field("name") {
                if context.ast.get(name_node).kind == 79 {
                    let mut info = import_info_without_item(
                        context.ast.get(name_node).str_field("escapedText").unwrap_or(""),
                        import_type::NAMESPACE_IMPORT,
                        context.import_from,
                        context.origin,
                        context.modifiers,
                        context.declaring_file_id,
                        arena,
                    );
                    info.name_before_as = Some(arena.intern_shared("*"));
                    info.item_origin_full_position = Some(full_position_from_node(context.ast, name_node, context.text, context.line_starts));
                    infos.push(info);
                }
            }
        }
        _ => {}
    }
    false
}

fn build_import_declaration_node(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], ark_file: &ArkFile, temp_index: &mut u32, arena: &mut IrArena) -> Vec<ImportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let declaring_file_id = ark_file.get_file_sig_id();
    let import_from = ast.get(node).node_field("moduleSpecifier").map(|m| ast.get(m).str_field("text").unwrap_or("")).unwrap_or_default();
    let mut infos = Vec::new();
    let mut modifiers = 0u32;
    let clause = match ast.get(node).node_field("importClause") {
        Some(c) => c,
        None => {
            infos.push(import_info_without_item(
                &empty_import_name(temp_index),
                import_type::NONE_IMPORT,
                import_from,
                origin,
                modifiers,
                declaring_file_id,
                arena,
            ));
            return infos;
        }
    };
    if ast.get(clause).bool_field("isTypeOnly") {
        modifiers |= modifier_type::TYPE;
    }
    if ast.get(clause).bool_field("isLazy") {
        modifiers |= modifier_type::LAZY;
    }
    if let Some(name_node) = ast.get(clause).node_field("name") {
        if ast.get(name_node).kind == 79 {
            let mut info = import_info_without_item(
                ast.get(name_node).str_field("escapedText").unwrap_or(""),
                import_type::IDENTIFIER_IMPORT,
                import_from,
                origin,
                modifiers,
                declaring_file_id,
                arena,
            );
            info.item_origin_full_position = Some(full_position_from_node(ast, name_node, text, line_starts));
            infos.push(info);
        }
    }
    let named_bindings = match ast.get(clause).node_field("namedBindings") {
        Some(b) => b,
        None => return infos,
    };
    let context = ImportBuildContext {
        ast,
        text,
        line_starts,
        import_from,
        origin,
        modifiers,
        declaring_file_id,
    };
    if append_named_bindings(&context, named_bindings, &mut infos, temp_index, arena) {
        return infos;
    }
    infos
}
