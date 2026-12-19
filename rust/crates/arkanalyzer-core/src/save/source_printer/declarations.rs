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

use super::INDENT;
use super::SourceItem;
use super::comment_text;
use super::render_items;
use super::types::generic_name;
use super::types::modifiers_to_string;
use super::types::type_to_source;
use super::values::field_name_source;
use super::values::render_method_body_full_with_depth;
use super::values::render_value_source_at;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::registry::Registry;
use crate::scene::Scene;

pub(super) fn render_imports(file: &ArkFile) -> Vec<(i32, String)> {
    let mut result: Vec<(i32, String)> = Vec::new();
    let mut grouped: indexmap::IndexMap<(i32, String), Vec<ImportInfo>> = indexmap::IndexMap::new();
    for info in file.get_import_infos() {
        let from = info.get_from().unwrap_or("").to_string();
        let line = info.get_origin_full_position().get_first_line();
        grouped.entry((line, from)).or_default().push(info);
    }
    for ((line, from), infos) in grouped {
        if from.is_empty() {
            continue;
        }
        let mut out = String::new();
        if let Some(first) = infos.first() {
            out.push_str(&comment_text(&first.base.get_comments(), ""));
        }
        let mut clause_names: Vec<String> = Vec::new();
        let mut named: Vec<String> = Vec::new();
        let mut extra_lines: Vec<String> = Vec::new();
        for info in &infos {
            let origin = info.get_origin_name();
            let local = info.get_import_clause_name().to_string();
            match info.get_import_type_tag() {
                crate::model::ark_import::import_type::IDENTIFIER_IMPORT => clause_names.push(local),
                crate::model::ark_import::import_type::NAMED_IMPORTS_IMPORT => {
                    push_named_import(&mut named, &origin, local, info.get_name_before_as().is_some());
                }
                crate::model::ark_import::import_type::NAMESPACE_IMPORT => clause_names.push(format!("* as {local}")),
                crate::model::ark_import::import_type::EQUALS_IMPORT => {
                    extra_lines.push(format!("import {local} =  require('{from}');"));
                }
                crate::model::ark_import::import_type::TYPE_ALIAS_IMPORT => {
                    named.push(local);
                }
                _ => extra_lines.push(format!("import '{from}';")),
            }
        }
        for extra_line in extra_lines {
            out.push_str(&extra_line);
            out.push('\n');
        }
        if !named.is_empty() {
            clause_names.push(format!("{{{}}}", named.join(", ")));
        }
        if clause_names.is_empty() {
            if !out.is_empty() {
                result.push((line, out));
            }
            continue;
        }
        out.push_str(&format!("import {} from '{from}';\n", clause_names.join(", ")));
        result.push((line, out));
    }
    result
}

fn push_named_import(named: &mut Vec<String>, origin: &str, local: String, has_alias: bool) {
    if has_alias {
        named.push(format!("{origin} as {local}"));
    } else {
        named.push(local);
    }
}

pub(super) fn render_export_lines(scene: &Scene, file: &ArkFile) -> Vec<(i32, String)> {
    let mut lines: Vec<(i32, String)> = Vec::new();
    let line_count = file.get_line_starts().map(|starts| starts.len()).unwrap_or(0);
    for info in file.get_export_infos() {
        let clause = info.get_export_clause_name();
        let origin_line = info.get_origin_full_position().get_first_line();
        if clause.starts_with(crate::base::names::source::TEMP_EXPORT_ALL_PREFIX) {
            if scene.types_inferred {
                continue;
            }
            let mut text = comment_text(&info.base.get_comments(), "");
            match info.get_from() {
                Some(from) => text.push_str(&format!("export * from '{from}';\n")),
                None => text.push_str("export *;\n"),
            }
            lines.push((origin_line, text));
            continue;
        }
        if info.base.is_export() {
            continue;
        }
        if info.get_from().is_none()
            && matches!(
                info.get_export_clause_type(),
                crate::model::ark_export::export_type::LOCAL | crate::model::ark_export::export_type::TYPE
            )
        {
            continue;
        }
        if !scene.types_inferred && line_count > 0 && origin_line as usize > line_count {
            continue;
        }
        let before = info.get_name_before_as();
        let body = match before {
            Some("*") => format!("export * as {clause}"),
            Some(name) => format!("export {{{name} as {clause}}}"),
            None => format!("export {{{clause}}}"),
        };
        let mut text = comment_text(&info.base.get_comments(), "");
        match info.get_from() {
            Some(from) => text.push_str(&format!("{body} from '{from}';\n")),
            None => text.push_str(&format!("{body};\n")),
        }
        lines.push((origin_line, text));
    }
    lines
}

fn class_header(reg: &Registry, class: &ArkClass) -> String {
    let mut header = String::new();
    let modifiers = modifiers_to_string(class.get_modifiers());
    if !modifiers.is_empty() {
        header.push_str(&modifiers);
        header.push(' ');
    }
    let keyword = match class.get_category() {
        crate::model::ark_class::class_category::INTERFACE => "interface",
        crate::model::ark_class::class_category::ENUM => "enum",
        crate::model::ark_class::class_category::STRUCT => "struct",
        _ => "class",
    };
    header.push_str(keyword);
    header.push(' ');
    let class_name = class.get_name(reg);
    if !class_name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
        header.push_str(&class_name);
    }
    if let Some(generics) = class.get_generic_type_ids() {
        if !generics.is_empty() {
            let names: Vec<String> = generics.iter().map(|&id| generic_name(reg, id)).collect();
            header.push_str(&format!("<{}>", names.join(", ")));
        }
    }
    let super_name = class.get_super_class_name();
    if !super_name.is_empty() {
        header.push_str(&format!(" extends {super_name}"));
    }
    let interfaces = class.get_implemented_interface_names();
    if !interfaces.is_empty() {
        header.push_str(&format!(" implements {}", interfaces.join(", ")));
    }
    header
}

fn initializer_value(scene: &Scene, field: &ArkField, field_name: &str, depth: usize) -> Option<String> {
    let initializer = field.get_initializer();
    if initializer.len() != 1 {
        return None;
    }
    let stmt = scene.ir_arena.stmt(initializer[0].into());
    let crate::base::ir::StmtKind::Assign { left, right } = &stmt.kind else {
        return None;
    };
    let is_same_field = match scene.ir_arena.value(*left) {
        crate::base::ir::ValueData::InstanceFieldRef { field: reference, .. } | crate::base::ir::ValueData::StaticFieldRef { field: reference } => field_name_source(scene, reference) == field_name,
        _ => false,
    };
    if !is_same_field {
        return None;
    }
    let text = render_value_source_at(scene, (*right).into(), &std::collections::HashMap::new(), depth);
    if text.is_empty() || text.contains('%') { None } else { Some(text) }
}

fn render_field(scene: &Scene, field: &ArkField, extra_initializer: Option<&str>, depth: usize) -> String {
    let reg = &scene.registry;
    let is_enum_member = field.get_category() == crate::model::ark_field::field_category::ENUM_MEMBER;
    let mut line = if is_enum_member { String::new() } else { modifiers_to_string(field.get_modifiers()) };
    if !line.is_empty() {
        line.push(' ');
    }
    line.push_str(&field.get_name(reg));
    if field.get_question_token() {
        line.push('?');
    }
    if field.get_exclamation_token() {
        line.push('!');
    }
    if !is_enum_member {
        let type_text = type_to_source(reg, field.get_type_id(reg));
        if !type_text.is_empty() && type_text != "unknown" {
            line.push_str(&format!(": {type_text}"));
        }
    }
    if let Some(initializer) = initializer_value(scene, field, &field.get_name(reg), depth).or_else(|| extra_initializer.map(str::to_string)) {
        line.push_str(&format!(" = {initializer}"));
    }
    line.push(if is_enum_member { ',' } else { ';' });
    line
}

fn pre_inference_return_from_invoke(scene: &Scene, method: &ArkMethod) -> bool {
    let Some(body) = method.get_body() else {
        return false;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return false;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return false;
    };
    let mut saw_return = false;
    for stmt_id in cfg.iter_stmts() {
        let crate::base::ir::StmtKind::Return { op } = &scene.ir_arena.stmt(stmt_id).kind else {
            continue;
        };
        saw_return = true;
        if !returns_invoke_value(scene, *op) {
            return false;
        }
    }
    saw_return
}

fn returns_invoke_value(scene: &Scene, op: crate::base::ir::ValueId) -> bool {
    let crate::base::ir::ValueData::Local(local) = scene.ir_arena.value(op) else {
        return false;
    };
    let Some(decl) = local.get_declaring_stmt() else {
        return false;
    };
    let crate::base::ir::StmtKind::Assign { right, .. } = &scene.ir_arena.stmt(decl).kind else {
        return false;
    };
    matches!(
        scene.ir_arena.value(*right),
        crate::base::ir::ValueData::InstanceInvokeExpr { .. } | crate::base::ir::ValueData::StaticInvokeExpr { .. }
    )
}

fn render_method_signature(reg: &Registry, method: &ArkMethod, is_free_function: bool, scene: &Scene) -> Option<String> {
    let signature = method.get_signature(reg)?;
    let mut line = modifiers_to_string(method.get_modifiers());
    if !line.is_empty() {
        line.push(' ');
    }
    if is_free_function {
        line.push_str("function ");
    }
    if method.get_asterisk_token() {
        line.push_str("* ");
    }
    let raw_name = &signature.method_sub_signature.method_name;
    if let Some(rest) = raw_name.strip_prefix("Get-") {
        line.push_str(&format!("get {rest}"));
    } else if let Some(rest) = raw_name.strip_prefix("Set-") {
        line.push_str(&format!("set {rest}"));
    } else {
        line.push_str(raw_name);
    }
    if let Some(generics) = method.get_generic_type_ids() {
        if !generics.is_empty() {
            let names: Vec<String> = generics.iter().map(|&id| generic_name(reg, id)).collect();
            line.push_str(&format!("<{}>", names.join(", ")));
        }
    }
    let params: Vec<String> = method
        .get_parameters(reg)
        .iter()
        .filter(|parameter| !parameter.name.starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX))
        .map(|parameter| {
            let mut text = parameter.name.clone();
            if parameter.rest_flag {
                text = format!("...{text}");
            }
            if parameter.optional {
                text.push('?');
            }
            let type_text = type_to_source(reg, parameter.type_id);
            if !type_text.is_empty() {
                text.push_str(&format!(": {type_text}"));
            }
            text
        })
        .collect();
    line.push_str(&format!("({})", params.join(", ")));
    let return_type_id = signature.method_sub_signature.return_type_id;
    let return_text = type_to_source(reg, return_type_id);
    let is_constructor = signature.method_sub_signature.method_name == crate::base::names::source::CONSTRUCTOR_NAME;
    let is_unknown = matches!(reg.type_canonicalizer.get(return_type_id), None | Some(crate::base::r#type::TypeData::Unknown));
    let mut before_inference_omitted = !scene.types_inferred && !method.return_type_annotated && return_text != "void";
    if before_inference_omitted && return_text == "boolean" && !pre_inference_return_from_invoke(scene, method) {
        before_inference_omitted = false;
    }
    if !is_constructor && !is_unknown && !return_text.is_empty() && !before_inference_omitted {
        line.push_str(&format!(": {return_text}"));
    }
    Some(line)
}

fn render_body_block(scene: &Scene, method: &ArkMethod, depth: usize) -> String {
    let lines = render_method_body_full_with_depth(scene, method, depth).0;
    let mut out = String::new();
    for (_, line) in lines {
        out.push_str(&format!("{line}\n"));
    }
    out
}

fn method_source_line(scene: &Scene, method: &ArkMethod) -> i32 {
    let mut line = method.get_impl_origin_full_position().map(|position| position.get_first_line()).unwrap_or(0);
    if line == 0 {
        if let Some(positions) = method.get_declare_origin_full_positions() {
            line = positions.first().map(|position| position.get_first_line()).unwrap_or(0);
        }
    }
    if line > 0 {
        return line;
    }
    let Some(body) = method.get_body() else {
        return 0;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return 0;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return 0;
    };
    for stmt_id in cfg.iter_stmts().rev() {
        let Some(position) = scene.ir_arena.stmt(stmt_id).get_origin_full_position() else {
            continue;
        };
        let candidate = position.get_first_line();
        if candidate > 0 {
            return candidate;
        }
    }
    0
}

fn push_method_body_items(items: &mut Vec<SourceItem>, lines: Vec<(i32, String)>) {
    let mut last = 0.0f64;
    for (line, text) in lines {
        let raw = line as f64;
        let effective = if raw < last { last + 0.1 } else { raw };
        last = effective;
        let order = items.len();
        items.push(SourceItem {
            line: effective,
            order,
            text: format!("{text}\n"),
        });
    }
}

pub(super) fn push_default_class_items(scene: &Scene, class: &ArkClass, item_depth: usize, items: &mut Vec<SourceItem>) {
    let reg = &scene.registry;
    let indent = INDENT.repeat(item_depth);
    for method in class.get_methods(reg, false) {
        let name = method.get_name(reg);
        if method.is_generated() {
            continue;
        }
        if name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
            let lines = render_method_body_full_with_depth(scene, &method, item_depth).0;
            push_method_body_items(items, lines);
            continue;
        }
        if name.starts_with('%') {
            continue;
        }
        let Some(signature) = render_method_signature(reg, &method, true, scene) else {
            continue;
        };
        let order = items.len();
        let mut text = comment_text(&method.get_comments(), &indent);
        if method.get_body().is_some() {
            text.push_str(&format!("{indent}{signature} {{\n"));
            text.push_str(&render_body_block(scene, &method, item_depth + 1));
            text.push_str(&format!("{indent}}}\n"));
        } else {
            text.push_str(&format!("{indent}{signature};\n"));
        }
        items.push(SourceItem {
            line: method_source_line(scene, &method) as f64,
            order,
            text,
        });
    }
}

pub(super) fn render_class(scene: &Scene, class: &ArkClass, depth: usize) -> String {
    render_class_inner(scene, class, depth, false)
}

pub(super) fn render_class_inner(scene: &Scene, class: &ArkClass, depth: usize, inline: bool) -> String {
    let reg = &scene.registry;
    let base = if inline { String::new() } else { INDENT.repeat(depth) };
    let member = INDENT.repeat(depth + 1);
    let mut out = String::new();
    if !inline {
        out.push_str(&comment_text(&class.get_comments(), &base));
    }
    out.push_str(&format!("{base}{} {{\n", class_header(reg, class)));
    let mut items: Vec<SourceItem> = Vec::new();
    let mut field_initializers: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let init_methods: Vec<ArkMethod> = class
        .get_methods(reg, true)
        .into_iter()
        .filter(|method| {
            matches!(
                method.get_name(reg).as_str(),
                crate::base::names::synthetic::INSTANCE_INIT_METHOD_NAME | crate::base::names::synthetic::STATIC_INIT_METHOD_NAME
            )
        })
        .collect();
    for method in init_methods {
        field_initializers.extend(render_method_body_full_with_depth(scene, &method, depth + 1).1);
    }
    for field in class.get_fields(reg) {
        let order = items.len();
        let extra_initializer = field_initializers.get(&field.get_name(reg)).map(String::as_str);
        let text = format!(
            "{}{member}{}\n",
            comment_text(&field.get_comments(), &member),
            render_field(scene, &field, extra_initializer, depth + 1)
        );
        items.push(SourceItem {
            line: field.get_origin_full_position().get_first_line() as f64,
            order,
            text,
        });
    }
    for method in class.get_methods(reg, false) {
        if method.is_generated() || method.get_name(reg).starts_with(crate::base::names::synthetic::ANONYMOUS_METHOD_PREFIX) {
            continue;
        }
        let Some(signature) = render_method_signature(reg, &method, false, scene) else {
            continue;
        };
        let order = items.len();
        let mut text = comment_text(&method.get_comments(), &member);
        if method.get_body().is_some() {
            text.push_str(&format!("{member}{signature} {{\n"));
            text.push_str(&render_body_block(scene, &method, depth + 2));
            text.push_str(&format!("{member}}}\n"));
        } else {
            text.push_str(&format!("{member}{signature};\n"));
        }
        items.push(SourceItem {
            line: method_source_line(scene, &method) as f64,
            order,
            text,
        });
    }
    out.push_str(&render_items(items));
    if inline {
        out.push_str(&format!("{}}}", INDENT.repeat(depth)));
    } else {
        out.push_str(&format!("{base}}}\n"));
    }
    out
}

pub(super) fn render_namespace(scene: &Scene, namespace: &ArkNamespace, depth: usize) -> String {
    let reg = &scene.registry;
    let base = INDENT.repeat(depth);
    let mut out = String::new();
    out.push_str(&comment_text(&namespace.get_comments(), &base));
    let modifiers = modifiers_to_string(namespace.get_modifiers());
    let mut header = String::new();
    if !modifiers.is_empty() {
        header.push_str(&modifiers);
        header.push(' ');
    }
    header.push_str(&format!("namespace {}", namespace.get_name(reg)));
    out.push_str(&format!("{base}{header} {{\n"));
    let mut items: Vec<SourceItem> = Vec::new();
    for class in namespace.get_classes(reg) {
        if class.get_name(reg).starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
            continue;
        }
        if class.is_default_ark_class(reg) {
            push_default_class_items(scene, &class, depth + 1, &mut items);
            continue;
        }
        let order = items.len();
        items.push(SourceItem {
            line: class.get_origin_full_position().map(|position| position.get_first_line()).unwrap_or(0) as f64,
            order,
            text: render_class(scene, &class, depth + 1),
        });
    }
    for child in namespace.get_namespaces(reg) {
        let order = items.len();
        items.push(SourceItem {
            line: child.origin_full_positions.first().map(|position| position.get_first_line()).unwrap_or(0) as f64,
            order,
            text: render_namespace(scene, &child, depth + 1),
        });
    }
    out.push_str(&render_items(items));
    out.push_str(&format!("{base}}}\n"));
    out
}
