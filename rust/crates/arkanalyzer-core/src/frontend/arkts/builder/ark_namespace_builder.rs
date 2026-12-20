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

use crate::base::ir::IrArena;
use crate::base::names::synthetic::{DEFAULT_ARK_CLASS_NAME, DEFAULT_ARK_METHOD_NAME};
use crate::frontend::arkts::builder::ark_class_builder::build_normal_ark_class;
use crate::frontend::arkts::builder::ark_export_builder::{build_export_assignment, build_export_declaration, build_export_info, build_export_variable_statement, is_exported};
use crate::frontend::arkts::builder::ark_method_builder::{build_ark_method_signature_from_class, build_deferred_method_body};
use crate::frontend::arkts::builder::builder_utils::build_modifiers;
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::frontend::arkts::builder::ts_node2_type::{TypeBuildContext, ts_node2_type};
use crate::frontend::arkts::builder::{AstView, ClassTarget};
use crate::frontend::arkts::cfg_builder::CfgBuilder;
use crate::graph::cfg::Cfg;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_export::{ExportInfo, ExportRef, export_type};
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature, NamespaceSignature};
use crate::registry::Registry;
use arkanalyzer_parser::ast::{Arena, NodeId};

pub enum NsParent<'a> {
    File(&'a mut ArkFile),
    Namespace(&'a mut ArkNamespace),
}

#[derive(Clone, Copy)]
pub struct NamespaceSource<'a> {
    pub line_starts: &'a [u32],
    pub this_type_id: u32,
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

#[doc(alias = "buildNamespaceSignature")]
pub fn build_namespace_signature(ast: &Arena, node: NodeId, declaring_file_id: i32, declaring_ns_sig_id: Option<i32>) -> NamespaceSignature {
    let name = ast
        .get(node)
        .node_field("name")
        .map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())
        .unwrap_or_default();
    NamespaceSignature::new(&name, declaring_file_id, declaring_ns_sig_id)
}

#[doc(alias = "buildAndCollectNamespace")]
pub fn build_and_collect_namespace(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, node: NodeId, source: NamespaceSource<'_>, mut parent: NsParent<'_>) {
    let AstView { ast, text } = ast_view;
    let NamespaceSource { line_starts, .. } = source;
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
    let build_started = std::time::Instant::now();
    build_ark_namespace(reg, ir_arena, cfgs, ast_view, node, source, &mut ns);
    crate::dfx::build_counters::add("build.ns_build", build_started.elapsed().as_nanos() as u64);
    let finish_started = std::time::Instant::now();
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
        let info = build_export_info(
            &name,
            export_type::NAME_SPACE,
            ns.get_modifiers(),
            Some(ExportRef::Namespace(ns.namespace_sig_id as u32)),
            origin,
            declaring_file_id,
            ir_arena,
        );
        parent.add_export_info(info);
    }
    crate::dfx::build_counters::add("build.ns_finish", finish_started.elapsed().as_nanos() as u64);
}

#[doc(alias = "buildArkNamespace")]
pub fn build_ark_namespace(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, node: NodeId, source: NamespaceSource<'_>, ns: &mut ArkNamespace) {
    let AstView { ast, text } = ast_view;
    let NamespaceSource { line_starts, .. } = source;
    ns.set_modifiers(build_modifiers(ast, node));
    let origin = full_position_from_node(ast, node, text, line_starts);
    ns.origin_full_positions.push(origin);
    let default_started = std::time::Instant::now();
    gen_ns_default_class(reg, ns);
    crate::dfx::build_counters::add("build.ns_default", default_started.elapsed().as_nanos() as u64);
    let dflt_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ns.declaring_file_id, Some(ns.namespace_sig_id));
    let ns_this_type_id = reg.class_type_id(&dflt_sig, None);
    if let Some(body) = ast.get(node).node_field("body") {
        if ast.get(body).kind == 270 {
            build_and_collect_namespace(reg, ir_arena, cfgs, ast_view, body, source, NsParent::Namespace(ns));
        }
        if ast.get(body).kind == 271 {
            let members_started = std::time::Instant::now();
            build_namespace_members(
                reg,
                ir_arena,
                cfgs,
                ast_view,
                body,
                NamespaceSource {
                    line_starts,
                    this_type_id: ns_this_type_id,
                },
                ns,
            );
            crate::dfx::build_counters::add("build.ns_members", members_started.elapsed().as_nanos() as u64);
            let body_started = std::time::Instant::now();
            build_ns_default_method_body(reg, ir_arena, cfgs, ast_view, body, ns, ns_this_type_id);
            crate::dfx::build_counters::add("build.ns_body", body_started.elapsed().as_nanos() as u64);
        }
    }
    let needs_body = ns
        .get_default_class(reg)
        .and_then(|class| class.default_method_sig_id)
        .and_then(|id| reg.method_sig_canonicalizer.get_model(id as usize))
        .map(|method| method.get_body().is_none())
        .unwrap_or(false);
    if needs_body {
        build_ns_default_method_body(reg, ir_arena, cfgs, ast_view, node, ns, ns_this_type_id);
    }
}

fn shared_namespace_default_class(reg: &Registry, ns: &ArkNamespace) -> Option<i32> {
    // Only SDK/built-in namespaces share a default class across files; project files always
    // own one (their project_file flag is still false while the file is being built).
    if reg.building_project_file {
        return None;
    }
    let current = reg.namespace_sig_canonicalizer.get(ns.namespace_sig_id as usize)?;
    if reg
        .file_sig_canonicalizer
        .get_model(current.declaring_file_sig_id.max(0) as usize)
        .map(|file| file.is_project_file())
        .unwrap_or(true)
    {
        return None;
    }
    for id in 0..reg.namespace_sig_canonicalizer.size() {
        if id as i32 == ns.namespace_sig_id {
            continue;
        }
        let Some(candidate) = reg.namespace_sig_canonicalizer.get(id) else {
            continue;
        };
        if candidate.namespace_name != current.namespace_name || candidate.declaring_namespace_sig_id.is_some() {
            continue;
        }
        if candidate.declaring_file_sig_id >= current.declaring_file_sig_id {
            continue;
        }
        if reg
            .file_sig_canonicalizer
            .get_model(candidate.declaring_file_sig_id.max(0) as usize)
            .map(|file| file.is_project_file())
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(class) = reg.namespace_sig_canonicalizer.get_model(id) {
            if class.default_class_sig_id > 0 {
                return Some(class.default_class_sig_id);
            }
        }
    }
    None
}

fn gen_ns_default_class(reg: &mut Registry, ns: &mut ArkNamespace) {
    if let Some(existing) = shared_namespace_default_class(reg, ns) {
        ns.default_class_sig_id = existing;
        if let Some(class) = reg.class_sig_canonicalizer.get_model(existing as usize).cloned() {
            ns.add_ark_class(&class);
        }
        return;
    }
    let mut cls = ArkClass::new(ns.declaring_file_id, Some(ns.namespace_sig_id));
    cls.set_signature(reg, &ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ns.declaring_file_id, Some(ns.namespace_sig_id)));
    cls.set_category(class_category::CLASS);
    let sub = MethodSubSignature::new(DEFAULT_ARK_METHOD_NAME, Vec::new(), reg.void_type_id(), true);
    let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
    let mut default_method = ArkMethod::new(cls.get_class_sig_id());
    default_method.set_implementation_signature(reg, sig);
    default_method.set_impl_origin_full_position(crate::base::position::FullPosition::DEFAULT);
    cls.default_method_sig_id = default_method.get_method_sig_id();
    cls.add_method(reg, &default_method);
    ns.default_class_sig_id = cls.get_class_sig_id();
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    ns.add_ark_class(&cls);
}

fn build_namespace_members(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, body_node: NodeId, source: NamespaceSource<'_>, ns: &mut ArkNamespace) {
    let AstView { ast, text } = ast_view;
    let NamespaceSource { line_starts, this_type_id } = source;
    let statements = ast.get(body_node).nodes_field("statements");
    let mut export_temp = 0u32;
    let mut deferred_functions: Vec<(NodeId, ArkMethod)> = Vec::new();
    let loop_started = std::time::Instant::now();
    let mut cached_default: Option<ArkClass> = None;
    for &child in &statements {
        let kind = ast.get(child).kind;
        if kind == 270 {
            flush_namespace_default_class(reg, &mut cached_default);
            let nested_started = std::time::Instant::now();
            build_and_collect_namespace(reg, ir_arena, cfgs, ast_view, child, source, NsParent::Namespace(ns));
            crate::dfx::build_counters::add("build.ns_nested", nested_started.elapsed().as_nanos() as u64);
        } else if matches!(kind, 264 | 267 | 269 | 265) {
            let mut cls = ArkClass::new(ns.declaring_file_id, Some(ns.namespace_sig_id));
            let class_started = std::time::Instant::now();
            build_normal_ark_class(reg, ir_arena, cfgs, ast_view, child, ClassTarget { cls: &mut cls, this_type_id });
            crate::dfx::build_counters::add("build.ns_class", class_started.elapsed().as_nanos() as u64);
            let register_started = std::time::Instant::now();
            reg.register_class(cls.get_class_sig_id(), cls.clone());
            ns.add_ark_class(&cls);
            crate::dfx::build_counters::add("build.ns_register", register_started.elapsed().as_nanos() as u64);
            let mods = cls.get_modifiers();
            if mods & modifier_type::EXPORT != 0 {
                let export_started = std::time::Instant::now();
                let origin = full_position_from_node(ast, child, text, line_starts);
                let name = cls.get_name(reg);
                ns.add_export_info(build_export_info(
                    &name,
                    export_type::CLASS,
                    mods,
                    Some(ExportRef::Class(cls.get_class_sig_id() as u32)),
                    origin,
                    ns.declaring_file_id,
                    ir_arena,
                ));
                crate::dfx::build_counters::add("build.ns_class_export", export_started.elapsed().as_nanos() as u64);
            }
        } else if matches!(kind, 174 | 263) {
            let mut default_cls = match cached_default.take() {
                Some(class) => class,
                None => match ns.get_default_class(reg) {
                    Some(c) => c,
                    None => continue,
                },
            };
            let sig_started = std::time::Instant::now();
            let mtd = build_ark_method_signature_from_class(reg, ast, child, text, &mut default_cls, None);
            crate::dfx::build_counters::add("build.ns_fn_sig", sig_started.elapsed().as_nanos() as u64);
            cached_default = Some(default_cls);
            deferred_functions.push((child, mtd));
        } else if kind == 281 {
            let export_started = std::time::Instant::now();
            for info in build_export_declaration(ast, child, text, line_starts, ns.declaring_file_id, &mut export_temp, ir_arena) {
                ns.add_export_info(info);
            }
            crate::dfx::build_counters::add("build.ns_export", export_started.elapsed().as_nanos() as u64);
        } else if kind == 280 {
            let export_started = std::time::Instant::now();
            for info in build_export_assignment(ast, child, text, line_starts, ns.declaring_file_id, ir_arena) {
                ns.add_export_info(info);
            }
            crate::dfx::build_counters::add("build.ns_export", export_started.elapsed().as_nanos() as u64);
        } else if kind == 244 {
            flush_namespace_default_class(reg, &mut cached_default);
            let var_started = std::time::Instant::now();
            build_namespace_variable_fields(reg, ast, child, text, ns);
            crate::dfx::build_counters::add("build.ns_var", var_started.elapsed().as_nanos() as u64);
            add_namespace_variable_exports(ast, child, text, line_starts, ns, ir_arena);
        }
    }
    crate::dfx::build_counters::add("build.ns_loop", loop_started.elapsed().as_nanos() as u64);
    flush_namespace_default_class(reg, &mut cached_default);
    if !deferred_functions.is_empty() {
        if let Some(mut default_cls) = ns.get_default_class(reg) {
            let bodies_started = std::time::Instant::now();
            for (node, mut mtd) in deferred_functions {
                build_deferred_method_body(reg, ir_arena, cfgs, ast_view, node, ClassTarget { cls: &mut default_cls, this_type_id }, &mut mtd);
            }
            crate::dfx::build_counters::add("build.ns_fn_body", bodies_started.elapsed().as_nanos() as u64);
            reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
        }
    }
}

fn add_namespace_variable_exports(ast: &Arena, child: NodeId, text: &[u16], line_starts: &[u32], ns: &mut ArkNamespace, arena: &mut IrArena) {
    if !is_exported(ast, child) {
        return;
    }
    for info in build_export_variable_statement(ast, child, text, line_starts, ns.declaring_file_id, Some(ns.namespace_sig_id as u32), arena) {
        ns.add_export_info(info);
    }
}

fn flush_namespace_default_class(reg: &mut Registry, cached: &mut Option<ArkClass>) {
    if let Some(class) = cached.take() {
        reg.register_class(class.get_class_sig_id(), class);
    }
}

fn build_ns_default_method_body(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, body_node: NodeId, ns: &mut ArkNamespace, this_type_id: u32) {
    let AstView { ast, text } = ast_view;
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
    let shared_default_class = reg
        .class_sig_canonicalizer
        .get(default_cls.get_class_sig_id().max(0) as usize)
        .map(|signature| signature.declaring_file_sig_id != ns.declaring_file_id)
        .unwrap_or(false);
    let statements = ast.get(body_node).nodes_field("statements");
    let mut cb = CfgBuilder::new();
    cb.declaring_method_sig_id = Some(default_method_sig_id);
    cb.declaring_class = Some(default_cls.clone());
    if shared_default_class {
        // A shared namespace default class is declared by an earlier SDK file; aliases
        // declared here still need this file's declaring method signature.
        cb.alias_declaring_method_sig_id = Some(namespace_alias_declaring_method_sig(reg, ns));
    }
    cb.line_starts = crate::base::position::build_line_starts_shared(text);
    cb.build_statement_graph(&statements, ast, text);
    let (cfg, locals, globals) = cb.build_cfg(ir_arena, reg, ast, text, &[], this_type_id);
    let cfg_id = cfgs.len() as u32;
    cfgs.push(cfg);
    let nested = std::mem::take(&mut cb.nested_methods);
    let nested_classes = std::mem::take(&mut cb.nested_classes);
    crate::frontend::arkts::builder::ark_method_builder::wire_nested_into_class(reg, cfgs, &mut default_cls, nested, nested_classes);
    crate::frontend::arkts::builder::ark_class_builder::sync_class_methods_from_registry(reg, &mut default_cls);
    reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
    let mut body = ArkBody::from_owned_names(ir_arena, locals, cfg_id);
    // TS's BodyBuilder.handleGlobalAndClosure deletes the outer method's globals from
    // its locals; keep the captured list separately for later reference resolution.
    body.apply_globals(ir_arena, &globals);
    method.captured_globals = body.used_globals.clone();
    method.set_body(body);
    reg.register_method(default_method_sig_id, method);
}

fn namespace_alias_declaring_method_sig(reg: &mut Registry, ns: &ArkNamespace) -> u32 {
    let class_sig = ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ns.declaring_file_id, Some(ns.namespace_sig_id));
    let class_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
    let sub = MethodSubSignature::new(DEFAULT_ARK_METHOD_NAME, Vec::new(), reg.void_type_id(), true);
    let signature = MethodSignature::new(class_sig_id, sub, None);
    reg.method_sig_canonicalizer.get_or_create_id(&signature) as u32
}

fn build_namespace_variable_fields(reg: &mut Registry, ast: &Arena, statement: NodeId, text: &[u16], ns: &mut ArkNamespace) {
    let Some(mut default_cls) = ns.get_default_class(reg) else {
        return;
    };
    let Some(list) = ast.get(statement).node_field("declarationList") else {
        return;
    };
    let class_sig_id = default_cls.get_class_sig_id();
    for declaration in ast.get(list).nodes_field("declarations") {
        let Some(name_node) = ast.get(declaration).node_field("name") else {
            continue;
        };
        if ast.get(name_node).kind != 79 {
            continue;
        }
        let name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let ctx = TypeBuildContext::class(&[]).with_declaring(ns.declaring_file_id, Some(ns.namespace_sig_id));
        let type_id = match ast.get(declaration).node_field("type") {
            Some(type_node) => ts_node2_type(reg, ast, type_node, text, &ctx, None),
            None => match ast.get(declaration).node_field("initializer") {
                Some(initializer) => match ast.get(initializer).kind {
                    8 => reg.number_type_id(),
                    10 => reg.string_type_id(),
                    9 | 14 => reg.boolean_type_id(),
                    _ => ts_node2_type(reg, ast, initializer, text, &ctx, None),
                },
                None => reg.unknown_type_id(),
            },
        };
        let field_sig = FieldSignature::new_class(&name, class_sig_id, type_id, true, None);
        let (field_sig_id, _) = reg.route_field_signature(&field_sig);
        if reg.building_project_file {
            let namespace_name = ns.get_name(reg);
            reg.namespace_var_types.entry((namespace_name, name)).or_insert(type_id);
            let _ = field_sig_id;
        } else {
            let mut field = ArkField::new(class_sig_id);
            field.set_signature(reg, &field_sig);
            default_cls.add_field(&field);
        }
    }
    reg.register_class(class_sig_id, default_cls);
}
