#![allow(clippy::too_many_arguments)]

use crate::base::ir::IrArena;
use crate::base::position::build_line_starts;
use crate::common::consts::{DEFAULT_ARK_CLASS_NAME, DEFAULT_ARK_METHOD_NAME};
use crate::common::registry::Registry;
use crate::graph::cfg::Cfg;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_export::{ExportRef, export_type};
use crate::model::ark_file::{ArkFile, language};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature};
use crate::model::builder::ark_class_builder::build_normal_ark_class;
use crate::model::builder::ark_export_builder::{
    build_export_assignment, build_export_declaration, build_export_info, build_export_type_alias_declaration, build_export_variable_statement, is_exported,
};
use crate::model::builder::ark_import_builder::build_import_info;
use crate::model::builder::ark_method_builder::{build_ark_method_signature_from_class, build_deferred_method_body};
use crate::model::builder::ark_namespace_builder::{NsParent, build_and_collect_namespace};
use crate::model::builder::method_builder::full_position_from_node;
use arkanalyzer_parser::ast::{Arena, NodeId};

fn gen_default_ark_class(reg: &mut Registry, ark_file: &mut ArkFile) {
    let mut cls = ArkClass::new(ark_file.get_file_sig_id(), None);
    cls.set_signature(reg, &ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None));
    cls.set_category(class_category::CLASS);
    let sub = MethodSubSignature::new(DEFAULT_ARK_METHOD_NAME, Vec::new(), reg.unknown_type_id(), true);
    let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
    let mut default_method = ArkMethod::new(cls.get_class_sig_id());
    default_method.set_implementation_signature(reg, sig);
    cls.default_method_sig_id = default_method.get_method_sig_id();
    cls.add_method(reg, &default_method);
    ark_file.set_default_class_id(cls.get_class_sig_id());
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    ark_file.add_ark_class(&cls);
}

pub fn build_ark_file(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast: &Arena, root: NodeId, text: &[u16], ark_file: &mut ArkFile, this_type_id: u32) {
    gen_default_ark_class(reg, ark_file);
    let line_starts = build_line_starts(text);
    let mut import_temp = 0u32;
    let mut export_temp = 0u32;
    let statements = ast.get(root).nodes_field("statements");
    let mut deferred_functions: Vec<(NodeId, ArkMethod)> = Vec::new();
    for &child in &statements {
        let kind = ast.get(child).kind;
        if matches!(kind, 264 | 267 | 269 | 265) {
            let mut cls = ArkClass::new(ark_file.get_file_sig_id(), None);
            let class_started = std::time::Instant::now();
            build_normal_ark_class(reg, ir_arena, cfgs, ast, child, text, &mut cls, this_type_id);
            crate::common::build_counters::add("build.class", class_started.elapsed().as_nanos() as u64);
            reg.register_class(cls.get_class_sig_id(), cls.clone());
            ark_file.add_ark_class(&cls);
            let mods = cls.get_modifiers();
            if mods & modifier_type::EXPORT != 0 {
                let origin = full_position_from_node(ast, child, text, &line_starts);
                let name = cls.get_name(reg);
                let is_default = mods & modifier_type::DEFAULT != 0;
                ark_file.add_export_info(build_export_info(
                    &name,
                    is_default,
                    export_type::CLASS,
                    mods,
                    Some(ExportRef::Class(cls.get_class_sig_id() as u32)),
                    origin,
                    ark_file.get_file_sig_id(),
                ));
            }
        } else if matches!(kind, 174 | 263) {
            let mut default_cls = match ark_file.get_default_class(reg) {
                Some(c) => c,
                None => continue,
            };
            let signature_started = std::time::Instant::now();
            let mtd = build_ark_method_signature_from_class(reg, ast, child, text, &mut default_cls, None);
            crate::common::build_counters::add("build.fn_sig", signature_started.elapsed().as_nanos() as u64);
            reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
            deferred_functions.push((child, mtd));
        } else if kind == 270 {
            let namespace_started = std::time::Instant::now();
            build_and_collect_namespace(reg, ir_arena, cfgs, ast, child, text, &line_starts, NsParent::File(ark_file), this_type_id);
            crate::common::build_counters::add("build.namespace", namespace_started.elapsed().as_nanos() as u64);
        } else if kind == 275 || kind == 274 {
            for info in build_import_info(ast, child, text, &line_starts, ark_file, &mut import_temp) {
                ark_file.add_import_info(info);
            }
            if let Some(mut reg_file) = reg.file_sig_canonicalizer.get_model(ark_file.get_file_sig_id() as usize).cloned() {
                for info in ark_file.get_import_infos() {
                    reg_file.add_import_info(info);
                }
                reg.register_file(ark_file.get_file_sig_id(), reg_file);
            }
        } else if kind == 281 {
            for info in build_export_declaration(ast, child, text, &line_starts, ark_file.get_file_sig_id(), &mut export_temp) {
                ark_file.add_export_info(info);
            }
        } else if kind == 280 {
            for info in build_export_assignment(ast, child, text, &line_starts, ark_file.get_file_sig_id()) {
                let is_export_equals = ast.get(child).bool_field("isExportEquals");
                let plain_identifier = !is_export_equals && ast.get(child).node_field("expression").map(|expr| ast.get(expr).kind == 79).unwrap_or(false);
                if plain_identifier {
                    if let Some(origin) = info.name_before_as.as_deref() {
                        if !namespace_name_exists(reg, origin) {
                            continue;
                        }
                    }
                }
                ark_file.add_export_info(info);
            }
        } else if kind == 244 && is_exported(ast, child) {
            for info in build_export_variable_statement(ast, child, text, &line_starts, ark_file.get_file_sig_id(), None) {
                ark_file.add_export_info(info);
            }
        } else if kind == 268 {
            build_global_type_alias(reg, ast, child, text, ark_file.get_file_sig_id(), None);
            if is_exported(ast, child) {
                for info in build_export_type_alias_declaration(ast, child, text, &line_starts, ark_file.get_file_sig_id()) {
                    ark_file.add_export_info(info);
                }
            }
        } else if kind == 245 {
            if let Some(expr) = ast.get(child).node_field("expression") {
                if ast.get(expr).kind == 10 && ast.get(expr).str_field("text").unwrap_or("").trim() == crate::common::consts::ARKTS_STATIC_MARK {
                    ark_file.set_language(language::ARKTS1_2);
                }
            }
        }
    }
    if !deferred_functions.is_empty() {
        if reg.defer_function_bodies {
            reg.deferred_function_bodies.extend(deferred_functions);
        } else if let Some(mut default_cls) = ark_file.get_default_class(reg) {
            let bodies_started = std::time::Instant::now();
            for (node, mut mtd) in deferred_functions {
                build_deferred_method_body(reg, ir_arena, cfgs, ast, node, text, &mut default_cls, this_type_id, &mut mtd);
            }
            crate::common::build_counters::add("build.fn_body", bodies_started.elapsed().as_nanos() as u64);
            reg.register_class(default_class_sig_id(&default_cls), default_cls.clone());
        }
    }
    let exports_started = std::time::Instant::now();
    resolve_export_declaration_types(reg, ark_file);
    crate::common::build_counters::add("build.exports", exports_started.elapsed().as_nanos() as u64);
}

fn build_global_type_alias(reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], declaring_file_id: i32, declaring_namespace_sig_id: Option<i32>) -> Option<u32> {
    let name = ast.get(node).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())?;
    if name.is_empty() {
        return None;
    }
    let right_node = ast.get(node).node_field("type")?;
    if contains_type_literal(ast, right_node, 0) {
        return None;
    }
    let type_params = ast.get(node).nodes_field("typeParameters");
    for type_param in &type_params {
        for field in ["default", "constraint"] {
            if let Some(child) = ast.get(*type_param).node_field(field) {
                if contains_type_literal(ast, child, 0) {
                    return None;
                }
            }
        }
    }
    let base_ctx = crate::model::builder::ts_node2_type::TypeBuildContext::method(&[], &[]).with_declaring(declaring_file_id, declaring_namespace_sig_id);
    let generic_ids = crate::model::builder::ts_node2_type::build_type_parameters(reg, ast, &type_params, text, &base_ctx);
    let mut ctx = crate::model::builder::ts_node2_type::TypeBuildContext::method(&generic_ids, &[])
        .with_declaring(declaring_file_id, declaring_namespace_sig_id)
        .with_object_as_unknown(true);
    if ast.get(right_node).kind == 187 {
        ctx = ctx.with_type_literal_generics(&generic_ids);
    }
    let original_type_id = crate::model::builder::ts_node2_type::ts_node2_type(reg, ast, right_node, text, &ctx, None);
    let generic_opt = if generic_ids.is_empty() { None } else { Some(generic_ids) };
    let alias_id = reg.alias_type_id(0, &name, original_type_id, generic_opt, None);
    reg.type_alias_defs.entry(name).or_insert(crate::base::ids::TypeId::new(alias_id));
    Some(alias_id)
}

fn contains_type_literal(ast: &Arena, node: NodeId, depth: usize) -> bool {
    if depth > 8 {
        return true;
    }
    let current = ast.get(node);
    if current.kind == 187 {
        return true;
    }
    for (_, value) in &current.fields {
        match value {
            arkanalyzer_parser::ast::FieldValue::Node(Some(child)) => {
                if contains_type_literal(ast, *child, depth + 1) {
                    return true;
                }
            }
            arkanalyzer_parser::ast::FieldValue::Nodes(children) => {
                for child in children {
                    if contains_type_literal(ast, *child, depth + 1) {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn default_class_sig_id(cls: &crate::model::ark_class::ArkClass) -> i32 {
    cls.get_class_sig_id()
}

fn resolve_export_declaration_types(reg: &mut Registry, ark_file: &mut crate::model::ark_file::ArkFile) {
    let infos = ark_file.get_export_infos();
    for mut info in infos {
        if info.get_export_clause_type() != crate::model::ark_export::export_type::UNKNOWN {
            continue;
        }
        let Some(from) = info.get_from().map(|value| value.to_string()) else {
            let origin = info.get_origin_name();
            if let Some(target) = crate::model::builder::ark_method_builder::find_class_in_file(reg, ark_file, &origin) {
                let category = target.get_category();
                if category == crate::model::ark_class::class_category::INTERFACE || category == crate::model::ark_class::class_category::TYPE_LITERAL {
                    info.set_export_clause_type(crate::model::ark_export::export_type::TYPE);
                } else {
                    info.ark_export = Some(crate::model::ark_export::ExportRef::Class(target.get_class_sig_id() as u32));
                    info.set_export_clause_type(crate::model::ark_export::export_type::CLASS);
                }
                ark_file.add_export_info(info);
            } else if info.base.get_modifiers() & crate::model::ark_base_model::modifier_type::TYPE != 0 {
                info.set_export_clause_type(crate::model::ark_export::export_type::TYPE);
                ark_file.add_export_info(info);
            }
            continue;
        };
        let Some(target) = crate::model::builder::ark_method_builder::resolve_import_file(reg, ark_file, &from) else {
            continue;
        };
        let origin = info.get_origin_name();
        if let Some(class) = crate::model::builder::ark_method_builder::find_class_in_file(reg, &target, &origin) {
            info.ark_export = Some(crate::model::ark_export::ExportRef::Class(class.get_class_sig_id() as u32));
            info.set_export_clause_type(crate::model::ark_export::export_type::CLASS);
            ark_file.add_export_info(info);
        }
    }
}

fn namespace_name_exists(reg: &Registry, name: &str) -> bool {
    let count = reg.namespace_sig_canonicalizer.size();
    (0..count).any(|id| reg.namespace_sig_canonicalizer.get_model(id).map(|ns| ns.get_name(reg) == name).unwrap_or(false))
}
