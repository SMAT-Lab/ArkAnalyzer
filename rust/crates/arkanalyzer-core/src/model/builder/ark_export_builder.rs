#![allow(clippy::field_reassign_with_default)]

use crate::base::position::FullPosition;
use crate::common::ts_const::{ALL, DEFAULT, TEMP_EXPORT_ALL_PREFIX};
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_export::{ExportInfo, ExportRef, export_type};
use crate::model::builder::builder_utils::build_modifiers;
use crate::model::builder::method_builder::full_position_from_node;
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::get_text;

fn opt_from(s: &str) -> Option<String> {
    if s.is_empty() { None } else { Some(s.to_string()) }
}

pub fn build_export_info(name: &str, is_default: bool, export_clause_type: u32, modifiers: u32, ark_export: Option<ExportRef>, origin: FullPosition, declaring_file_id: i32) -> ExportInfo {
    let mut info = ExportInfo::default();
    info.export_clause_name = if is_default { DEFAULT.to_string() } else { name.to_string() };
    info.set_export_clause_type(export_clause_type);
    info.base.set_modifiers(modifiers);
    info.ark_export = ark_export;
    info.origin_full_position = origin;
    info.declaring_file_id = declaring_file_id;
    info
}

pub fn build_export_declaration(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32, temp_index: &mut u32) -> Vec<ExportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let export_from = ast
        .get(node)
        .node_field("moduleSpecifier")
        .map(|m| ast.get(m).str_field("text").unwrap_or("").to_string())
        .unwrap_or_default();
    let mut modifiers = 0u32;
    if ast.get(node).bool_field("isTypeOnly") {
        modifiers |= modifier_type::TYPE;
    }
    let mut infos = Vec::new();
    let export_clause = ast.get(node).node_field("exportClause");
    if let Some(clause) = export_clause {
        if ast.get(clause).kind == 282 {
            for &el in &ast.get(clause).nodes_field("elements") {
                let mut modifier = modifiers;
                if ast.get(el).bool_field("isTypeOnly") {
                    modifier |= modifier_type::TYPE;
                }
                let name_node = match ast.get(el).node_field("name") {
                    Some(n) => n,
                    None => continue,
                };
                let mut info = ExportInfo::default();
                let is_type_only = ast.get(el).bool_field("isTypeOnly");
                info.set_export_clause_type(if is_type_only && export_from.is_empty() { export_type::TYPE } else { export_type::UNKNOWN });
                info.export_clause_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
                info.export_from = opt_from(&export_from);
                info.origin_full_position = origin;
                info.declaring_file_id = declaring_file_id;
                info.base.set_modifiers(modifier);
                if let Some(prop) = ast.get(el).node_field("propertyName") {
                    if ast.get(prop).kind == 79 {
                        info.name_before_as = Some(ast.get(prop).str_field("escapedText").unwrap_or("").to_string());
                    }
                }
                infos.push(info);
            }
            return infos;
        }
    }
    let mut builder1 = ExportInfo::default();
    builder1.set_export_clause_type(export_type::UNKNOWN);
    builder1.name_before_as = Some(ALL.to_string());
    builder1.base.set_modifiers(modifiers);
    builder1.export_from = opt_from(&export_from);
    builder1.declaring_file_id = declaring_file_id;
    builder1.origin_full_position = origin;
    if let Some(clause) = export_clause {
        if ast.get(clause).kind == 283 {
            if let Some(name_node) = ast.get(clause).node_field("name") {
                if ast.get(name_node).kind == 79 {
                    builder1.export_clause_name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
                    infos.push(builder1);
                }
            }
        }
    } else if ast.get(node).node_field("moduleSpecifier").is_some() {
        let temp_all = format!("{}{}", TEMP_EXPORT_ALL_PREFIX, temp_index);
        *temp_index += 1;
        builder1.name_before_as = Some(temp_all.clone());
        builder1.export_clause_name = temp_all;
        infos.push(builder1);
    }
    infos
}

pub fn build_export_assignment(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32) -> Vec<ExportInfo> {
    let expr = match ast.get(node).node_field("expression") {
        Some(e) => e,
        None => return Vec::new(),
    };
    if ast.get(expr).kind == 210 {
        return Vec::new();
    }
    let mut cursor = expr;
    for _ in 0..4 {
        let Some(inner) = ast.get(cursor).node_field("expression") else {
            break;
        };
        if ast.get(inner).kind == 232 {
            return Vec::new();
        }
        cursor = inner;
    }
    let origin = full_position_from_node(ast, node, text, line_starts);
    let mut modifiers = build_modifiers(ast, node) & !modifier_type::EXPORT;
    modifiers |= modifier_type::DEFAULT;
    let mut info = ExportInfo::default();
    info.set_export_clause_type(export_type::UNKNOWN);
    info.base.set_modifiers(modifiers);
    info.origin_full_position = origin;
    info.declaring_file_id = declaring_file_id;
    info.export_clause_name = DEFAULT.to_string();
    if ast.get(expr).kind == 79 {
        let name = ast.get(expr).str_field("escapedText").unwrap_or("").to_string();
        info.name_before_as = Some(name.clone());
        info.ark_export = Some(ExportRef::Local(name));
    } else if ast.get(expr).kind == 235 {
        if let Some(inner) = ast.get(expr).node_field("expression") {
            info.name_before_as = Some(get_text(ast, inner, text));
        }
    }
    vec![info]
}

pub fn build_export_variable_statement(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32, declaring_namespace_sig_id: Option<u32>) -> Vec<ExportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let modifiers = build_modifiers(ast, node);
    let mut infos = Vec::new();
    let decl_list = match ast.get(node).node_field("declarationList") {
        Some(d) => d,
        None => return infos,
    };
    for &dec in &ast.get(decl_list).nodes_field("declarations") {
        let name = match ast.get(dec).node_field("name") {
            Some(n) => get_text(ast, n, text),
            None => continue,
        };
        let mut info = ExportInfo::default();
        info.export_clause_name = name.clone();
        info.ark_export = Some(ExportRef::Local(name));
        info.set_export_clause_type(export_type::LOCAL);
        info.base.set_modifiers(modifiers);
        info.origin_full_position = origin;
        info.declaring_file_id = declaring_file_id;
        info.declaring_namespace_sig_id = declaring_namespace_sig_id;
        infos.push(info);
    }
    infos
}

pub fn build_export_type_alias_declaration(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32) -> Vec<ExportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let mut modifiers = build_modifiers(ast, node);
    modifiers |= modifier_type::TYPE;
    let name = ast
        .get(node)
        .node_field("name")
        .map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())
        .unwrap_or_default();
    let mut info = ExportInfo::default();
    info.export_clause_name = name;
    info.set_export_clause_type(export_type::TYPE);
    info.base.set_modifiers(modifiers);
    info.origin_full_position = origin;
    info.declaring_file_id = declaring_file_id;
    vec![info]
}

pub fn is_exported(ast: &Arena, node: NodeId) -> bool {
    build_modifiers(ast, node) & modifier_type::EXPORT != 0
}
