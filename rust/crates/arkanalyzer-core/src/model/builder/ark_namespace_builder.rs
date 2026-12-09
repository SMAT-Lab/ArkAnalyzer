use crate::base::ir::IrArena;
use crate::common::consts::{DEFAULT_ARK_CLASS_NAME, DEFAULT_ARK_METHOD_NAME};
use crate::common::registry::Registry;
use crate::graph::cfg::Cfg;
use crate::graph::cfg_builder::CfgBuilder;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::{class_category, ArkClass};
use crate::model::ark_export::{export_type, ExportInfo, ExportRef};
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature, NamespaceSignature};
use crate::model::builder::ark_class_builder::build_normal_ark_class;
use crate::model::builder::ark_export_builder::{build_export_assignment, build_export_declaration, build_export_info, build_export_variable_statement, is_exported};
use crate::model::builder::ark_method_builder::{build_ark_method_signature_from_class, build_deferred_method_body};
use crate::model::builder::builder_utils::build_modifiers;
use crate::model::builder::method_builder::full_position_from_node;
use arkanalyzer_parser::ast::{Arena, NodeId};

pub enum NsParent<'a> {
    File(&'a mut ArkFile),
    Namespace(&'a mut ArkNamespace),
}

impl<'a> NsParent<'a> {
    fn declaring_file_id(&self) -> i32 {
        match self {
            NsParent::File(f) => f.get_file_sig_id(),
            NsParent::Namespace(n) => n.declaring_file_id,
        }
    }
    fn parent_ns_sig_id(&self) -> Option<i32> {
        match self {
            NsParent::File(_) => None,
            NsParent::Namespace(n) => Some(n.namespace_sig_id),
        }
    }
    fn add_namespace(&mut self, id: i32) {
        match self {
            NsParent::File(f) => f.add_namespace(id),
            NsParent::Namespace(n) => n.add_namespace(id),
        }
    }
    fn add_export_info(&mut self, info: ExportInfo) {
        match self {
            NsParent::File(f) => f.add_export_info(info),
            NsParent::Namespace(n) => n.add_export_info(info),
        }
    }
}

pub fn build_namespace_signature(ast: &Arena, node: NodeId, declaring_file_id: i32, declaring_ns_sig_id: Option<i32>) -> NamespaceSignature {
    let name = ast.get(node).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string()).unwrap_or_default();
    NamespaceSignature::new(&name, declaring_file_id, declaring_ns_sig_id)
}

pub fn build_and_collect_namespace(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    node: NodeId,
    text: &[u16],
    line_starts: &[u32],
    mut parent: NsParent<'_>,
    this_type_id: u32,
) {
    let declaring_file_id = parent.declaring_file_id();
    let parent_ns_sig_id = parent.parent_ns_sig_id();
    let ns_sig = build_namespace_signature(ast, node, declaring_file_id, parent_ns_sig_id);
    let existing = reg.namespace_sig_canonicalizer.get_existing_id(&ns_sig) as i32;
    let mut ns = if existing >= 0 {
        match reg.namespace_sig_canonicalizer.get_model(existing as usize) {
            Some(n) => n.clone(),
            None => {
                let mut n = ArkNamespace::new(declaring_file_id, parent_ns_sig_id);
                n.namespace_sig_id = existing;
                n
            }
        }
    } else {
        let id = reg.namespace_sig_canonicalizer.get_or_create_id(&ns_sig) as i32;
        let mut n = ArkNamespace::new(declaring_file_id, parent_ns_sig_id);
        n.namespace_sig_id = id;
        n
    };
    parent.add_namespace(ns.namespace_sig_id);
    build_ark_namespace(reg, ir_arena, cfgs, ast, node, text, line_starts, &mut ns, this_type_id);
    if let Some(reg_ns) = reg.namespace_sig_canonicalizer.get_model(ns.namespace_sig_id as usize) {
        if reg_ns.anonymous_class_number > ns.anonymous_class_number {
            ns.anonymous_class_number = reg_ns.anonymous_class_number;
        }
    }
    if let Some(pending_num) = reg.pending_ns_anon_numbers.shift_remove(&ns.namespace_sig_id) {
        if pending_num > ns.anonymous_class_number {
            ns.anonymous_class_number = pending_num;
        }
    }
    if let Some(pending) = reg.pending_ns_class_ids.shift_remove(&ns.namespace_sig_id) {
        for cid in pending {
            if let Some(c) = reg.class_sig_canonicalizer.get_model(cid as usize).cloned() {
                ns.add_ark_class(&c);
            }
        }
    }
    reg.register_namespace(ns.namespace_sig_id, ns.clone());
    if ns.is_exported() {
        let origin = full_position_from_node(ast, node, text, line_starts);
        let name = ns.get_name(reg);
        let info = build_export_info(&name, false, export_type::NAME_SPACE, ns.get_modifiers(), Some(ExportRef::Namespace(ns.namespace_sig_id as u32)), origin, declaring_file_id);
        parent.add_export_info(info);
    }
}

pub fn build_ark_namespace(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    node: NodeId,
    text: &[u16],
    line_starts: &[u32],
    ns: &mut ArkNamespace,
    _this_type_id: u32,
) {
    ns.set_modifiers(build_modifiers(ast, node));
    let origin = full_position_from_node(ast, node, text, line_starts);
    ns.origin_full_positions.push(origin);
    gen_ns_default_class(reg, ns);
    let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ns.declaring_file_id, Some(ns.namespace_sig_id));
    let ns_this_type_id = reg.class_type_id(&dflt_sig, None);
    if let Some(body) = ast.get(node).node_field("body") {
        if ast.get(body).kind == 271 {
            build_namespace_members(reg, ir_arena, cfgs, ast, body, text, line_starts, ns, ns_this_type_id);
            build_ns_default_method_body(reg, ir_arena, cfgs, ast, body, text, ns, ns_this_type_id);
        }
    }
}

fn gen_ns_default_class(reg: &mut Registry, ns: &mut ArkNamespace) {
    let mut cls = ArkClass::new(ns.declaring_file_id, Some(ns.namespace_sig_id));
    cls.set_signature(reg, &ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ns.declaring_file_id, Some(ns.namespace_sig_id)));
    cls.set_category(class_category::CLASS);
    let sub = MethodSubSignature::new(DEFAULT_ARK_METHOD_NAME, Vec::new(), reg.unknown_type_id(), true);
    let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
    let mut default_method = ArkMethod::new(cls.get_class_sig_id());
    default_method.set_implementation_signature(reg, sig);
    default_method.set_generated(true);
    cls.default_method_sig_id = default_method.get_method_sig_id();
    cls.add_method(reg, &default_method);
    ns.default_class_sig_id = cls.get_class_sig_id();
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    ns.add_ark_class(&cls);
}

fn build_namespace_members(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    body_node: NodeId,
    text: &[u16],
    line_starts: &[u32],
    ns: &mut ArkNamespace,
    this_type_id: u32,
) {
    let statements = ast.get(body_node).nodes_field("statements");
    let mut export_temp = 0u32;
    let mut deferred_functions: Vec<(NodeId, ArkMethod)> = Vec::new();
    for &child in &statements {
        let kind = ast.get(child).kind;
        if kind == 270 {
            build_and_collect_namespace(reg, ir_arena, cfgs, ast, child, text, line_starts, NsParent::Namespace(ns), this_type_id);
        } else if matches!(kind, 264 | 267 | 269 | 265) {
            let mut cls = ArkClass::new(ns.declaring_file_id, Some(ns.namespace_sig_id));
            build_normal_ark_class(reg, ir_arena, cfgs, ast, child, text, &mut cls, this_type_id);
            reg.register_class(cls.get_class_sig_id(), cls.clone());
            ns.add_ark_class(&cls);
            let mods = cls.get_modifiers();
            if mods & modifier_type::EXPORT != 0 {
                let origin = full_position_from_node(ast, child, text, line_starts);
                let name = cls.get_name(reg);
                let is_default = mods & modifier_type::DEFAULT != 0;
                ns.add_export_info(build_export_info(&name, is_default, export_type::CLASS, mods, Some(ExportRef::Class(cls.get_class_sig_id() as u32)), origin, ns.declaring_file_id));
            }
        } else if matches!(kind, 174 | 263) {
            let mut default_cls = match ns.get_default_class(reg) {
                Some(c) => c,
                None => continue,
            };
            let mtd = build_ark_method_signature_from_class(reg, ast, child, text, &mut default_cls, None);
            reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
            deferred_functions.push((child, mtd));
        } else if kind == 281 {
            for info in build_export_declaration(ast, child, text, line_starts, ns.declaring_file_id, &mut export_temp) {
                ns.add_export_info(info);
            }
        } else if kind == 280 {
            for info in build_export_assignment(ast, child, text, line_starts, ns.declaring_file_id) {
                ns.add_export_info(info);
            }
        } else if kind == 244 && is_exported(ast, child) {
            for info in build_export_variable_statement(ast, child, text, line_starts, ns.declaring_file_id, Some(ns.namespace_sig_id as u32)) {
                ns.add_export_info(info);
            }
        }
    }
    if !deferred_functions.is_empty() {
        if let Some(mut default_cls) = ns.get_default_class(reg) {
            for (node, mut mtd) in deferred_functions {
                build_deferred_method_body(reg, ir_arena, cfgs, ast, node, text, &mut default_cls, this_type_id, &mut mtd);
            }
            reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
        }
    }
}

fn build_ns_default_method_body(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast: &Arena, body_node: NodeId, text: &[u16], ns: &mut ArkNamespace, this_type_id: u32) {
    let default_cls = match ns.get_default_class(reg) {
        Some(c) => c,
        None => return,
    };
    let mut default_cls = default_cls;
    let default_method_sig_id = match default_cls.default_method_sig_id {
        Some(id) => id,
        None => return,
    };
    let mut method = match reg.method_sig_canonicalizer.get_model(default_method_sig_id as usize) {
        Some(m) => m.clone(),
        None => return,
    };
    let statements = ast.get(body_node).nodes_field("statements");
    let mut cb = CfgBuilder::new();
    cb.declaring_method_sig_id = Some(default_method_sig_id);
    cb.line_starts = crate::base::position::build_line_starts(text);
    cb.build_statement_graph(&statements, ast, text);
    let (cfg, locals, globals) = cb.build_cfg(ir_arena, reg, ast, text, &[], this_type_id);
    let cfg_id = cfgs.len() as u32;
    cfgs.push(cfg);
    let nested = std::mem::take(&mut cb.nested_methods);
    let nested_classes = std::mem::take(&mut cb.nested_classes);
    crate::model::builder::ark_method_builder::wire_nested_into_class(reg, cfgs, &mut default_cls, nested, nested_classes);
    crate::model::builder::ark_class_builder::sync_class_methods_from_registry(reg, &mut default_cls);
    reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
    let body = ArkBody::new(locals, cfg_id);
    method.set_body(body);
    method.captured_globals = globals;
    reg.register_method(default_method_sig_id, method);
}
