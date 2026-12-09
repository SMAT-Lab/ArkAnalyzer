use crate::base::ir::IrArena;
use crate::base::position::build_line_starts;
use crate::common::consts::{DEFAULT_ARK_CLASS_NAME, DEFAULT_ARK_METHOD_NAME};
use crate::common::registry::Registry;
use crate::graph::cfg::Cfg;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_class::{class_category, ArkClass};
use crate::model::ark_export::{export_type, ExportRef};
use crate::model::ark_file::{language, ArkFile};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature};
use crate::model::builder::ark_class_builder::build_normal_ark_class;
use crate::model::builder::ark_export_builder::{build_export_assignment, build_export_declaration, build_export_info, build_export_type_alias_declaration, build_export_variable_statement, is_exported};
use crate::model::builder::ark_import_builder::build_import_info;
use crate::model::builder::ark_method_builder::{build_ark_method_signature_from_class, build_deferred_method_body};
use crate::model::builder::ark_namespace_builder::{build_and_collect_namespace, NsParent};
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
    default_method.set_generated(true);
    cls.default_method_sig_id = default_method.get_method_sig_id();
    cls.add_method(reg, &default_method);
    ark_file.set_default_class_id(cls.get_class_sig_id());
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    ark_file.add_ark_class(&cls);
}

pub fn build_ark_file(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    root: NodeId,
    text: &[u16],
    ark_file: &mut ArkFile,
    this_type_id: u32,
) {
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
            build_normal_ark_class(reg, ir_arena, cfgs, ast, child, text, &mut cls, this_type_id);
            reg.register_class(cls.get_class_sig_id(), cls.clone());
            ark_file.add_ark_class(&cls);
            let mods = cls.get_modifiers();
            if mods & modifier_type::EXPORT != 0 {
                let origin = full_position_from_node(ast, child, text, &line_starts);
                let name = cls.get_name(reg);
                let is_default = mods & modifier_type::DEFAULT != 0;
                ark_file.add_export_info(build_export_info(&name, is_default, export_type::CLASS, mods, Some(ExportRef::Class(cls.get_class_sig_id() as u32)), origin, ark_file.get_file_sig_id()));
            }
        } else if matches!(kind, 174 | 263) {
            let mut default_cls = match ark_file.get_default_class(reg) {
                Some(c) => c,
                None => continue,
            };
            let mtd = build_ark_method_signature_from_class(reg, ast, child, text, &mut default_cls, None);
            reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
            deferred_functions.push((child, mtd));
        } else if kind == 270 {
            build_and_collect_namespace(reg, ir_arena, cfgs, ast, child, text, &line_starts, NsParent::File(ark_file), this_type_id);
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
                ark_file.add_export_info(info);
            }
        } else if kind == 244 && is_exported(ast, child) {
            for info in build_export_variable_statement(ast, child, text, &line_starts, ark_file.get_file_sig_id(), None) {
                ark_file.add_export_info(info);
            }
        } else if kind == 268 && is_exported(ast, child) {
            for info in build_export_type_alias_declaration(ast, child, text, &line_starts, ark_file.get_file_sig_id()) {
                ark_file.add_export_info(info);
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
            for (node, mut mtd) in deferred_functions {
                build_deferred_method_body(reg, ir_arena, cfgs, ast, node, text, &mut default_cls, this_type_id, &mut mtd);
            }
            reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
        }
    }
}
