#![allow(clippy::field_reassign_with_default)]

use crate::model::ark_base_model::modifier_type;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::{ImportInfo, import_type};
use crate::model::builder::method_builder::full_position_from_node;
use arkanalyzer_parser::ast::{Arena, NodeId};

pub fn build_import_info(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], ark_file: &ArkFile, temp_index: &mut u32) -> Vec<ImportInfo> {
    match ast.get(node).kind {
        275 => build_import_declaration_node(ast, node, text, line_starts, ark_file, temp_index),
        274 => build_import_equals_declaration_node(ast, node, text, line_starts, ark_file),
        _ => Vec::new(),
    }
}

fn build_import_equals_declaration_node(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], ark_file: &ArkFile) -> Vec<ImportInfo> {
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
    let import_from = ast.get(expr).str_field("text").unwrap_or("").to_string();
    let name = ast
        .get(node)
        .node_field("name")
        .map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())
        .unwrap_or_default();
    let mut info = ImportInfo::default();
    info.import_clause_name = name;
    info.set_import_type_tag(import_type::EQUALS_IMPORT);
    info.import_from = Some(import_from);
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

fn build_import_declaration_node(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], ark_file: &ArkFile, temp_index: &mut u32) -> Vec<ImportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let declaring_file_id = ark_file.get_file_sig_id();
    let import_from = ast
        .get(node)
        .node_field("moduleSpecifier")
        .map(|m| ast.get(m).str_field("text").unwrap_or("").to_string())
        .unwrap_or_default();
    let mut infos = Vec::new();
    let mut modifiers = 0u32;
    let clause = match ast.get(node).node_field("importClause") {
        Some(c) => c,
        None => {
            let mut info = ImportInfo::default();
            info.import_clause_name = empty_import_name(temp_index);
            info.set_import_type_tag(import_type::NONE_IMPORT);
            info.import_from = Some(import_from);
            info.origin_full_position = origin;
            info.base.set_modifiers(modifiers);
            info.declaring_file_id = declaring_file_id;
            infos.push(info);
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
            let mut info = ImportInfo::default();
            info.import_clause_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
            info.set_import_type_tag(import_type::IDENTIFIER_IMPORT);
            info.import_from = Some(import_from.clone());
            info.origin_full_position = origin;
            info.base.set_modifiers(modifiers);
            info.item_origin_full_position = Some(full_position_from_node(ast, name_node, text, line_starts));
            info.declaring_file_id = declaring_file_id;
            infos.push(info);
        }
    }
    let named_bindings = match ast.get(clause).node_field("namedBindings") {
        Some(b) => b,
        None => return infos,
    };
    match ast.get(named_bindings).kind {
        278 => {
            let elements = ast.get(named_bindings).nodes_field("elements");
            if elements.is_empty() {
                let mut info = ImportInfo::default();
                info.import_clause_name = empty_import_name(temp_index);
                info.set_import_type_tag(import_type::NONE_IMPORT);
                info.import_from = Some(import_from);
                info.origin_full_position = origin;
                info.base.set_modifiers(modifiers);
                info.declaring_file_id = declaring_file_id;
                infos.push(info);
                return infos;
            }
            for &el in &elements {
                let name_node = match ast.get(el).node_field("name") {
                    Some(n) => n,
                    None => continue,
                };
                if ast.get(name_node).kind != 79 {
                    continue;
                }
                let mut modifier = modifiers;
                if ast.get(el).bool_field("isTypeOnly") {
                    modifier |= modifier_type::TYPE;
                }
                let mut info = ImportInfo::default();
                info.import_clause_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
                info.set_import_type_tag(import_type::NAMED_IMPORTS_IMPORT);
                info.import_from = Some(import_from.clone());
                info.origin_full_position = origin;
                info.base.set_modifiers(modifier);
                info.item_origin_full_position = Some(full_position_from_node(ast, el, text, line_starts));
                info.declaring_file_id = declaring_file_id;
                if let Some(prop) = ast.get(el).node_field("propertyName") {
                    if ast.get(prop).kind == 79 {
                        info.name_before_as = Some(ast.get(prop).str_field("escapedText").unwrap_or("").to_string());
                    }
                }
                infos.push(info);
            }
        }
        277 => {
            if let Some(name_node) = ast.get(named_bindings).node_field("name") {
                if ast.get(name_node).kind == 79 {
                    let mut info = ImportInfo::default();
                    info.import_clause_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
                    info.set_import_type_tag(import_type::NAMESPACE_IMPORT);
                    info.import_from = Some(import_from);
                    info.origin_full_position = origin;
                    info.base.set_modifiers(modifiers);
                    info.name_before_as = Some("*".to_string());
                    info.item_origin_full_position = Some(full_position_from_node(ast, name_node, text, line_starts));
                    info.declaring_file_id = declaring_file_id;
                    infos.push(info);
                }
            }
        }
        _ => {}
    }
    infos
}
