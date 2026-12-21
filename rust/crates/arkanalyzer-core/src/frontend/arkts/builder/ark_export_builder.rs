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

use crate::base::ir::{IrArena, SharedStr};
use crate::base::names::source::{ALL, DEFAULT, TEMP_EXPORT_ALL_PREFIX};
use crate::base::position::FullPosition;
use crate::frontend::arkts::builder::builder_utils::build_modifiers;
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_export::{ExportInfo, ExportRef, export_type};
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::get_text;

fn opt_from(arena: &mut IrArena, s: &str) -> Option<SharedStr> {
    if s.is_empty() { None } else { Some(arena.intern_shared(s)) }
}

#[doc(alias = "buildExportInfo")]
pub fn build_export_info(name: &str, export_clause_type: u32, modifiers: u32, ark_export: Option<ExportRef>, origin: FullPosition, declaring_file_id: i32, arena: &mut IrArena) -> ExportInfo {
    let mut info = ExportInfo::default();
    let is_default = export_clause_type != export_type::NAME_SPACE && modifiers & modifier_type::DEFAULT != 0;
    info.export_clause_name = arena.intern_shared(if is_default { DEFAULT } else { name });
    info.set_export_clause_type(export_clause_type);
    info.base.set_modifiers(modifiers);
    info.ark_export = ark_export;
    info.origin_full_position = origin;
    info.declaring_file_id = declaring_file_id;
    info
}

#[doc(alias = "buildExportDeclaration")]
pub fn build_export_declaration(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32, temp_index: &mut u32, arena: &mut IrArena) -> Vec<ExportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let export_from = ast.get(node).node_field("moduleSpecifier").map(|m| ast.get(m).str_field("text").unwrap_or("")).unwrap_or_default();
    let mut modifiers = 0u32;
    if ast.get(node).bool_field("isTypeOnly") {
        modifiers |= modifier_type::TYPE;
    }
    let mut infos = Vec::new();
    let export_clause = ast.get(node).node_field("exportClause");
    if let Some(clause) = export_clause
        && ast.get(clause).kind == 282
    {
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
            info.export_clause_name = arena.intern_shared(ast.get(name_node).str_field("escapedText").unwrap_or(""));
            info.export_from = opt_from(arena, export_from);
            info.origin_full_position = origin;
            info.declaring_file_id = declaring_file_id;
            info.base.set_modifiers(modifier);
            if let Some(prop) = ast.get(el).node_field("propertyName")
                && ast.get(prop).kind == 79
            {
                info.name_before_as = Some(arena.intern_shared(ast.get(prop).str_field("escapedText").unwrap_or("")));
            }
            infos.push(info);
        }
        return infos;
    }
    let mut builder1 = ExportInfo::default();
    builder1.set_export_clause_type(export_type::UNKNOWN);
    builder1.name_before_as = Some(arena.intern_shared(ALL));
    builder1.base.set_modifiers(modifiers);
    builder1.export_from = opt_from(arena, export_from);
    builder1.declaring_file_id = declaring_file_id;
    builder1.origin_full_position = origin;
    if let Some(clause) = export_clause {
        if ast.get(clause).kind == 283
            && let Some(name_node) = ast.get(clause).node_field("name")
            && ast.get(name_node).kind == 79
        {
            builder1.export_clause_name = arena.intern_shared(ast.get(name_node).str_field("escapedText").unwrap_or(""));
            infos.push(builder1);
        }
    } else if ast.get(node).node_field("moduleSpecifier").is_some() {
        let temp_all = format!("{}{}", TEMP_EXPORT_ALL_PREFIX, temp_index);
        *temp_index += 1;
        let shared = arena.intern_shared(&temp_all);
        builder1.name_before_as = Some(shared.clone());
        builder1.export_clause_name = shared;
        infos.push(builder1);
    }
    infos
}

#[doc(alias = "buildExportAssignment")]
pub fn build_export_assignment(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32, arena: &mut IrArena) -> Vec<ExportInfo> {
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
    info.export_clause_name = arena.intern_shared(DEFAULT);
    if ast.get(expr).kind == 79 {
        let name = ast.get(expr).str_field("escapedText").unwrap_or("");
        let shared = arena.intern_shared(name);
        info.name_before_as = Some(shared.clone());
        info.ark_export = Some(ExportRef::Local(shared));
    } else if ast.get(expr).kind == 235 {
        if let Some(inner) = ast.get(expr).node_field("expression") {
            let name = get_text(ast, inner, text);
            info.name_before_as = Some(arena.intern_shared(&name));
        }
    }
    vec![info]
}

#[doc(alias = "buildExportVariableStatement")]
pub fn build_export_variable_statement(
    ast: &Arena,
    node: NodeId,
    text: &[u16],
    line_starts: &[u32],
    declaring_file_id: i32,
    declaring_namespace_sig_id: Option<u32>,
    arena: &mut IrArena,
) -> Vec<ExportInfo> {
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
        let shared = arena.intern_shared(&name);
        let mut info = ExportInfo::default();
        info.export_clause_name = shared.clone();
        info.ark_export = Some(ExportRef::Local(shared));
        info.set_export_clause_type(export_type::LOCAL);
        info.base.set_modifiers(modifiers);
        info.origin_full_position = origin;
        info.declaring_file_id = declaring_file_id;
        info.declaring_namespace_sig_id = declaring_namespace_sig_id;
        infos.push(info);
    }
    infos
}

#[doc(alias = "buildExportTypeAliasDeclaration")]
pub fn build_export_type_alias_declaration(ast: &Arena, node: NodeId, text: &[u16], line_starts: &[u32], declaring_file_id: i32, arena: &mut IrArena) -> Vec<ExportInfo> {
    let origin = full_position_from_node(ast, node, text, line_starts);
    let mut modifiers = build_modifiers(ast, node);
    modifiers |= modifier_type::TYPE;
    let name = ast.get(node).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("")).unwrap_or_default();
    let mut info = ExportInfo::default();
    info.export_clause_name = arena.intern_shared(name);
    info.set_export_clause_type(export_type::TYPE);
    info.base.set_modifiers(modifiers);
    info.origin_full_position = origin;
    info.declaring_file_id = declaring_file_id;
    vec![info]
}

#[doc(alias = "isExported")]
pub fn is_exported(ast: &Arena, node: NodeId) -> bool {
    build_modifiers(ast, node) & modifier_type::EXPORT != 0
}
