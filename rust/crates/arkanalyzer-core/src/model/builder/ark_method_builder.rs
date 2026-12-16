#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use crate::base::ir::{InvokeExprData, IrArena, LocalData, StmtKind, ValueData};
use crate::base::position::{FullPosition, build_line_starts_shared};
use crate::common::registry::Registry;
use crate::common::ts_const::CONSTRUCTOR_NAME;
use crate::graph::cfg::{BasicBlock, Cfg};
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{MethodSignature, MethodSubSignature};
use crate::model::builder::body_builder::build_method_body;
use crate::model::builder::builder_utils::build_decorators;
use crate::model::builder::method_builder::{build_method_signature, check_and_update_method, full_position_from_node};
use arkanalyzer_parser::ast::{Arena, NodeId};
use indexmap::IndexMap;

pub fn need_default_constructor(reg: &Registry, cls: &ArkClass, is_library: bool) -> bool {
    cls.get_method_with_name(reg, CONSTRUCTOR_NAME).is_none()
        && (cls.get_category() == class_category::CLASS || cls.get_category() == class_category::OBJECT)
        && !cls.is_default_ark_class(reg)
        && !is_library
        && !cls.is_declare()
}

pub fn add_init_in_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut [Cfg], ctor: &ArkMethod, cls: &ArkClass) {
    let body = match ctor.get_body() {
        Some(b) => b,
        None => return,
    };
    let this_local = match body.get_locals().get("this") {
        Some(&id) => id,
        None => return,
    };
    let cfg_id = match body.get_cfg() {
        Some(id) => id as usize,
        None => return,
    };
    let instance_init_sig_id = match cls.instance_init_method_sig_id {
        Some(id) => id,
        None => return,
    };
    let instance_init_sig = match reg.method_sig_canonicalizer.get(instance_init_sig_id as usize) {
        Some(s) => s,
        None => return,
    };
    let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&instance_init_sig);
    let invoke_expr = ir_arena.add_value(ValueData::InstanceInvokeExpr {
        base: this_local,
        invoke: InvokeExprData {
            signature: None,
            method_name: None,
            method_sig_id,
            temp_method_sig_id,
            args: Vec::new(),
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        },
    });
    let init_stmt = ir_arena.add_stmt(StmtKind::Invoke { invoke_expr });
    let cfg = &mut cfgs[cfg_id];
    let starting_block = match cfg.get_starting_block() {
        Some(b) => b,
        None => return,
    };
    let stmts = cfg.blocks[starting_block as usize].stmts.clone();
    let mut index = 0;
    for &s in &stmts {
        let skip = match &ir_arena.stmt(s).kind {
            StmtKind::Invoke { invoke_expr } => match ir_arena.value(*invoke_expr) {
                ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => {
                    invoke.method_sig_id >= 0
                        && reg
                            .method_sig_canonicalizer
                            .get(invoke.method_sig_id as usize)
                            .map(|sig| sig.method_sub_signature.method_name == CONSTRUCTOR_NAME)
                            .unwrap_or(false)
                }
                _ => false,
            },
            StmtKind::Assign { right, .. } => matches!(ir_arena.value(*right), ValueData::ParameterRef { .. } | ValueData::ThisRef { .. }),
            _ => false,
        };
        if skip {
            index += 1;
        } else {
            break;
        }
    }
    cfg.blocks[starting_block as usize].stmts.insert(index, init_stmt);
    cfg.stmt_to_block.insert(crate::base::ids::StmtId::new(init_stmt), crate::base::ids::BlockId::new(starting_block));
    let mut offset = 1usize;
    for field in cls.get_fields(reg) {
        if field.get_category() != crate::model::ark_field::field_category::PARAMETER_PROPERTY {
            continue;
        }
        let name = field.get_name(reg);
        let Some(&parameter) = body.get_locals().get(&name) else {
            continue;
        };
        let field_sig_id = field.get_field_sig_id();
        let field_type = field.get_type_id(reg);
        let field_ref = ir_arena.add_value(ValueData::InstanceFieldRef {
            base: this_local,
            field: crate::base::ir::FieldRefData {
                field_sig_id,
                temp_field_sig_id: None,
                real_generic_type_ids: None,
                instantiated_type_id: Some(field_type),
            },
            dynamic: false,
        });
        let assign = ir_arena.add_stmt(StmtKind::Assign { left: field_ref, right: parameter });
        if field.get_question_token() && cfg.blocks.len() > 1 {
            let last = cfg.blocks.len() - 1;
            cfg.blocks[last].stmts.insert(0, assign);
            cfg.stmt_to_block.insert(crate::base::ids::StmtId::new(assign), crate::base::ids::BlockId::new(last as u32));
        } else {
            cfg.blocks[starting_block as usize].stmts.insert(index + offset, assign);
            cfg.stmt_to_block.insert(crate::base::ids::StmtId::new(assign), crate::base::ids::BlockId::new(starting_block));
            offset += 1;
        }
    }
}

fn invoke_method_name(reg: &Registry, invoke: &InvokeExprData) -> Option<String> {
    if invoke.method_sig_id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            return Some(sig.method_sub_signature.method_name.clone());
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return Some(sig.method_sub_signature.method_name.clone());
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                return Some(sig.method_sub_signature.method_name.clone());
            }
        }
    }
    None
}

pub fn replace_super_2_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut [Cfg], ctor: &ArkMethod, cls: &ArkClass) {
    if ctor.get_name(reg) != CONSTRUCTOR_NAME {
        return;
    }
    let body = match ctor.get_body() {
        Some(b) => b,
        None => return,
    };
    let this_local = match body.get_locals().get("this") {
        Some(&id) => id,
        None => return,
    };
    let cfg_id = match body.get_cfg() {
        Some(id) => id as usize,
        None => return,
    };
    let starting_block = match cfgs[cfg_id].get_starting_block() {
        Some(b) => b as usize,
        None => return,
    };
    let stmts = cfgs[cfg_id].blocks[starting_block].stmts.clone();
    let mut super_stmt: Option<(crate::base::ir::StmtId, crate::base::ir::ValueId)> = None;
    for &s in &stmts {
        if let StmtKind::Invoke { invoke_expr } = &ir_arena.stmt(s).kind {
            let method_name = match ir_arena.value(*invoke_expr) {
                ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => invoke_method_name(reg, invoke),
                _ => None,
            };
            if method_name.as_deref() == Some(crate::common::ts_const::SUPER_NAME) {
                super_stmt = Some((s, *invoke_expr));
                break;
            }
        }
    }
    let (super_stmt_id, old_invoke) = match super_stmt {
        Some(x) => x,
        None => return,
    };
    let super_class = match resolve_super_class(reg, cls) {
        Some(c) => c,
        None => return,
    };
    let super_ctor = match super_class.get_method_with_name(reg, CONSTRUCTOR_NAME) {
        Some(m) => m,
        None => return,
    };
    let super_sig = match super_ctor.get_signature(reg) {
        Some(s) => s.clone(),
        None => return,
    };
    let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&super_sig);
    let args = match ir_arena.value(old_invoke) {
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => invoke.args.clone(),
        _ => Vec::new(),
    };
    let new_invoke = ir_arena.add_value(ValueData::InstanceInvokeExpr {
        base: this_local,
        invoke: InvokeExprData {
            signature: None,
            method_name: None,
            method_sig_id,
            temp_method_sig_id,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        },
    });
    ir_arena.stmt_mut(super_stmt_id).kind = StmtKind::Invoke { invoke_expr: new_invoke };
}

pub fn build_ark_method_from_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    method_node: NodeId,
    text: &[u16],
    cls: &mut ArkClass,
    this_type_id: u32,
    declaring_method_name: Option<&str>,
) -> ArkMethod {
    let class_generics: Vec<u32> = cls.get_generic_type_ids().unwrap_or(&[]).to_vec();
    let class_sig = cls.get_signature(reg).clone();
    let cid = cls.get_class_sig_id();
    let line_starts = build_line_starts_shared(text);
    let mut anonymous_counter = cls.anonymous_method_number;
    let build = build_method_signature(
        reg,
        ast,
        method_node,
        text,
        &class_generics,
        cid,
        None,
        &class_sig,
        &mut anonymous_counter,
        declaring_method_name,
        &line_starts,
    );
    cls.anonymous_method_number = anonymous_counter;
    let mut mtd = ArkMethod::new(cid);
    mtd.set_modifiers(build.modifiers);
    let decorators = build_decorators(ast, method_node, text);
    mtd.set_decorators(decorators);
    if !build.generic_type_ids.is_empty() {
        mtd.set_generic_type_ids(Some(build.generic_type_ids.clone()));
    }
    mtd.set_question_token(ast.get(method_node).node_field("questionToken").is_some());
    if ast.get(method_node).kind == 263 {
        mtd.set_asterisk_token(ast.get(method_node).node_field("asteriskToken").is_some());
    }
    let position = full_position_from_node(ast, method_node, text, &line_starts);
    if build.is_implementation {
        let parameters: Vec<(String, u32)> = build.signature.method_sub_signature.parameters.iter().map(|p| (p.name.clone(), p.type_id)).collect();
        let body_method_sig_id = reg.method_sig_canonicalizer.get_or_create_id(&build.signature) as u32;
        mtd.set_implementation_signature(reg, build.signature);
        mtd.set_impl_origin_full_position(position);
        if let Some((cfg, locals, globals, nested, nested_classes)) = build_method_body(ir_arena, reg, ast, method_node, text, &parameters, this_type_id, Some(body_method_sig_id), Some(cls)) {
            let cfg_id = cfgs.len() as u32;
            cfgs.push(cfg);
            let mut body = ArkBody::new(locals, cfg_id);
            body.apply_globals(&globals);
            mtd.set_body(body);
            mtd.captured_globals = globals;
            wire_nested_into_class(reg, cfgs, cls, nested, nested_classes);
        }
    } else {
        mtd.set_declare_signatures(reg, vec![build.signature]);
        mtd.set_declare_origin_full_positions(vec![position]);
    }
    crate::model::builder::ark_class_builder::sync_class_methods_from_registry(reg, cls);
    check_and_update_method(reg, &mut mtd, cls);
    cls.add_method(reg, &mtd);
    if let Some(reg_cls) = reg.class_sig_canonicalizer.get_model(cls.get_class_sig_id() as usize) {
        if reg_cls.anonymous_method_number > cls.anonymous_method_number {
            cls.anonymous_method_number = reg_cls.anonymous_method_number;
        }
    }
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    mtd
}

pub fn build_ark_method_signature_from_class(reg: &mut Registry, ast: &Arena, method_node: NodeId, text: &[u16], cls: &mut ArkClass, declaring_method_name: Option<&str>) -> ArkMethod {
    let class_generics: Vec<u32> = cls.get_generic_type_ids().unwrap_or(&[]).to_vec();
    let class_sig = cls.get_signature(reg).clone();
    let cid = cls.get_class_sig_id();
    let line_starts = build_line_starts_shared(text);
    if let Some(reg_cls) = reg.class_sig_canonicalizer.get_model(cid as usize) {
        if reg_cls.anonymous_method_number > cls.anonymous_method_number {
            cls.anonymous_method_number = reg_cls.anonymous_method_number;
        }
    }
    let mut anonymous_counter = cls.anonymous_method_number;
    let sig_started = std::time::Instant::now();
    let build = build_method_signature(
        reg,
        ast,
        method_node,
        text,
        &class_generics,
        cid,
        None,
        &class_sig,
        &mut anonymous_counter,
        declaring_method_name,
        &line_starts,
    );
    crate::common::build_counters::add("build.sig_body", sig_started.elapsed().as_nanos() as u64);
    cls.anonymous_method_number = anonymous_counter;
    let sync_started = std::time::Instant::now();
    crate::model::builder::ark_class_builder::sync_class_methods_from_registry(reg, cls);
    crate::common::build_counters::add("build.sig_sync", sync_started.elapsed().as_nanos() as u64);
    let mut mtd = ArkMethod::new(cid);
    mtd.set_modifiers(build.modifiers);
    let decorator_started = std::time::Instant::now();
    let decorators = build_decorators(ast, method_node, text);
    crate::common::build_counters::add("build.sig_decorators", decorator_started.elapsed().as_nanos() as u64);
    let is_extend = decorators.iter().any(|decorator| matches!(decorator.get_kind(), "Extend" | "AnimatableExtend"));
    mtd.set_decorators(decorators);
    if !build.generic_type_ids.is_empty() {
        mtd.set_generic_type_ids(Some(build.generic_type_ids.clone()));
    }
    mtd.set_question_token(ast.get(method_node).node_field("questionToken").is_some());
    if ast.get(method_node).kind == 263 {
        mtd.set_asterisk_token(ast.get(method_node).node_field("asteriskToken").is_some());
    }
    let position = full_position_from_node(ast, method_node, text, &line_starts);
    let mut signature = build.signature.clone();
    if is_extend {
        signature.method_sub_signature.return_type_id = reg.void_type_id();
    }
    if build.is_implementation {
        mtd.set_implementation_signature(reg, signature);
        mtd.set_impl_origin_full_position(position);
    } else {
        mtd.set_declare_signatures(reg, vec![signature]);
        mtd.set_declare_origin_full_positions(vec![position]);
    }
    let check_started = std::time::Instant::now();
    check_and_update_method(reg, &mut mtd, cls);
    cls.add_method(reg, &mtd);
    crate::common::build_counters::add("build.sig_check", check_started.elapsed().as_nanos() as u64);
    let register_started = std::time::Instant::now();
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    crate::common::build_counters::add("build.sig_register", register_started.elapsed().as_nanos() as u64);
    mtd
}

pub fn build_deferred_method_body(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    method_node: NodeId,
    text: &[u16],
    cls: &mut ArkClass,
    this_type_id: u32,
    mtd: &mut ArkMethod,
) {
    if mtd.implement_sig_id.is_none() {
        return;
    }
    let parameters: Vec<(String, u32)> = mtd.get_parameters(reg).iter().map(|p| (p.name.clone(), p.type_id)).collect();
    if let Some((cfg, locals, globals, nested, nested_classes)) = build_method_body(ir_arena, reg, ast, method_node, text, &parameters, this_type_id, mtd.get_method_sig_id(), Some(cls)) {
        let cfg_id = cfgs.len() as u32;
        cfgs.push(cfg);
        let mut body = ArkBody::new(locals, cfg_id);
        body.apply_globals(&globals);
        mtd.set_body(body);
        mtd.captured_globals = globals;
        wire_nested_into_class(reg, cfgs, cls, nested, nested_classes);
        crate::model::builder::ark_class_builder::sync_class_methods_from_registry(reg, cls);
        cls.add_method(reg, mtd);
        if let Some(reg_cls) = reg.class_sig_canonicalizer.get_model(cls.get_class_sig_id() as usize) {
            if reg_cls.anonymous_method_number > cls.anonymous_method_number {
                cls.anonymous_method_number = reg_cls.anonymous_method_number;
            }
        }
        reg.register_class(cls.get_class_sig_id(), cls.clone());
    }
}

pub fn build_callable_method(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    ast: &Arena,
    method_node: NodeId,
    text: &[u16],
    cls: &mut ArkClass,
    this_type_id: u32,
    declaring_method_name: Option<&str>,
    outer_method_sig_id: Option<u32>,
    builder_flag: bool,
) -> (ArkMethod, Option<Cfg>, IndexMap<String, u32>, Vec<(ArkMethod, Cfg)>, Vec<(ArkClass, Vec<Cfg>)>) {
    let mut mtd = build_ark_method_signature_from_class(reg, ast, method_node, text, cls, declaring_method_name);
    mtd.outer_method_sig_id = outer_method_sig_id;
    if builder_flag {
        if let Some(sig_id) = mtd.get_method_sig_id() {
            reg.implicit_builder_methods.insert(sig_id);
        }
    }
    let mut body_cfg = None;
    let mut globals = IndexMap::new();
    let mut nested = Vec::new();
    let mut nested_classes = Vec::new();
    if mtd.implement_sig_id.is_some() {
        let parameters: Vec<(String, u32)> = mtd.get_parameters(reg).iter().map(|p| (p.name.clone(), p.type_id)).collect();
        if let Some((cfg, locals, g, n, nc)) = build_method_body(ir_arena, reg, ast, method_node, text, &parameters, this_type_id, mtd.get_method_sig_id(), Some(cls)) {
            mtd.set_body(ArkBody::new(locals, 0));
            body_cfg = Some(cfg);
            globals = g;
            nested = n;
            nested_classes = nc;
        }
    }
    if let Some(reg_cls) = reg.class_sig_canonicalizer.get_model(cls.get_class_sig_id() as usize) {
        if reg_cls.anonymous_method_number > cls.anonymous_method_number {
            cls.anonymous_method_number = reg_cls.anonymous_method_number;
        }
    }
    mtd.captured_globals = globals.clone();
    (mtd, body_cfg, globals, nested, nested_classes)
}

pub fn wire_nested_into_class(reg: &mut Registry, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass, nested: Vec<(ArkMethod, Cfg)>, nested_classes: Vec<(ArkClass, Vec<Cfg>)>) {
    for (mut nm, ncfg) in nested {
        let ncfg_id = cfgs.len() as u32;
        cfgs.push(ncfg);
        if let Some(body) = nm.get_body() {
            let new_body = ArkBody::new(body.get_locals().clone(), ncfg_id);
            nm.set_body(new_body);
        }
        cls.add_method(reg, &nm);
    }
    for (anon, anon_cfgs) in nested_classes {
        let base = cfgs.len() as u32;
        for acfg in anon_cfgs {
            cfgs.push(acfg);
        }
        for mut am in anon.get_methods(reg, true) {
            if let Some(body) = am.get_body() {
                if let Some(old_cfg) = body.get_cfg() {
                    let mut new_body = body.clone();
                    new_body.set_cfg(base + old_cfg);
                    am.set_body(new_body);
                    if let Some(id) = am.get_method_sig_id() {
                        reg.method_sig_canonicalizer.set_model(id as usize, am.clone());
                    }
                }
            }
        }
        reg.register_class(anon.get_class_sig_id(), anon.clone());
        let mut wired = false;
        if let Some(ns_id) = anon.get_declaring_namespace_sig_id() {
            if ns_id >= 0 {
                if let Some(mut ns) = reg.namespace_sig_canonicalizer.get_model(ns_id as usize).cloned() {
                    ns.add_ark_class(&anon);
                    reg.register_namespace(ns_id, ns);
                } else if anon.get_class_sig_id() >= 0 {
                    reg.pending_ns_class_ids.entry(ns_id).or_default().push(anon.get_class_sig_id() as u32);
                }
                wired = true;
            }
        }
        if !wired {
            let file_id = anon.get_declaring_file_id();
            if file_id >= 0 {
                if let Some(mut file) = reg.file_sig_canonicalizer.get_model(file_id as usize).cloned() {
                    file.add_ark_class(&anon);
                    reg.register_file(file_id, file);
                }
            }
        }
    }
}

pub fn build_default_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass) -> bool {
    let mut visited = std::collections::HashSet::new();
    ensure_super_constructors(reg, ir_arena, cfgs, cls, &mut visited);
    build_default_constructor_body(reg, ir_arena, cfgs, cls)
}

fn class_is_library(reg: &Registry, cls: &ArkClass) -> bool {
    let file_id = cls.get_declaring_file_id();
    if file_id >= 0 {
        reg.file_sig_canonicalizer.get_model(file_id as usize).map(|f| !f.is_project_file()).unwrap_or(true)
    } else {
        true
    }
}

fn split_heritage_base_name(name: &str) -> String {
    if let Some(lt) = name.find('<') {
        if let Some(gt) = name.rfind('>') {
            if gt > lt {
                return format!("{}{}", &name[..lt], &name[gt + 1..]);
            }
        }
    }
    name.to_string()
}

pub(crate) fn find_class_in_file(reg: &Registry, file: &crate::model::ark_file::ArkFile, name: &str) -> Option<ArkClass> {
    for &id in file.get_top_class_sig_ids() {
        if let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) {
            if c.get_name(reg) == name {
                if c.get_category() == class_category::INTERFACE && file.is_project_file() {
                    return None;
                }
                return Some(c.clone());
            }
        }
    }
    None
}

pub(crate) fn resolve_import_file(reg: &Registry, declaring_file: &crate::model::ark_file::ArkFile, from: &str) -> Option<crate::model::ark_file::ArkFile> {
    let id = resolve_import_file_id(reg, declaring_file.get_absolute_file_path(), from)?;
    reg.file_sig_canonicalizer.get_model(id).cloned()
}

pub(crate) fn resolve_import_file_id(reg: &Registry, declaring_path: &str, from: &str) -> Option<usize> {
    if let Some(cached) = cached_import_file_id(reg, declaring_path, from) {
        return cached;
    }
    let resolved = resolve_import_file_id_uncached(reg, declaring_path, from);
    store_import_file_id(reg, declaring_path, from, resolved);
    resolved
}

fn resolve_import_file_id_uncached(reg: &Registry, declaring_path: &str, from: &str) -> Option<usize> {
    let mut module_main: Option<std::path::PathBuf> = None;
    if from.starts_with('@') {
        let candidate = format!("{from}.d.ts");
        for id in 0..reg.file_sig_canonicalizer.size() {
            if let Some(file) = reg.file_sig_canonicalizer.get_model(id) {
                if file.get_name(reg).ends_with(&candidate) {
                    return Some(id);
                }
            }
        }
    }
    let joined = if from.starts_with('.') {
        let parent = std::path::Path::new(declaring_path).parent()?;
        parent.join(from)
    } else {
        let mut best: Option<(usize, &String)> = None;
        for (name, path) in reg.module_name2path_map.iter() {
            if (from == name.as_str() || from.starts_with(&format!("{}/", name))) && best.map(|(len, _)| name.len() > len).unwrap_or(true) {
                best = Some((name.len(), path));
            }
        }
        let (len, dir) = best?;
        let rest = from[len..].strip_prefix('/').unwrap_or(&from[len..]);
        if rest.is_empty() {
            if let Some(main) = reg.module_name2main_map.get(&from[..len]) {
                module_main = Some(std::path::Path::new(dir).join(main));
            }
        }
        std::path::Path::new(dir).join(rest)
    };
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(m) = module_main {
        candidates.push(m);
    }
    candidates.extend([
        std::path::PathBuf::from(format!("{}.ts", joined.display())),
        std::path::PathBuf::from(format!("{}.ets", joined.display())),
        std::path::PathBuf::from(format!("{}.d.ts", joined.display())),
        joined.with_extension("ts"),
        joined.with_extension("ets"),
        joined.with_extension("d.ts"),
        joined.join("index.ts"),
        joined.join("index.ets"),
        joined.clone(),
    ]);
    remember_import_files(reg);
    for cand in &candidates {
        let Some(canon) = canonicalize_import(cand) else {
            continue;
        };
        let canon_str = canon.to_string_lossy();
        if let Some(id) = file_id_at_canonical_path(reg, canon_str.as_ref()) {
            return Some(id);
        }
    }
    None
}

struct ImportPathCache {
    token: u64,
    file_len: usize,
    missing: std::collections::HashSet<std::path::PathBuf>,
    canonical: std::collections::HashMap<std::path::PathBuf, std::path::PathBuf>,
    by_path: std::collections::HashMap<String, usize>,
    resolved: std::collections::HashMap<(String, String), Option<usize>>,
}

thread_local! {
    static IMPORT_PATH_CACHE: std::cell::RefCell<ImportPathCache> = std::cell::RefCell::new(ImportPathCache {
        token: 0,
        file_len: 0,
        missing: std::collections::HashSet::new(),
        canonical: std::collections::HashMap::new(),
        by_path: std::collections::HashMap::new(),
        resolved: std::collections::HashMap::new(),
    });
}

fn prepare_import_cache(reg: &Registry, cache: &mut ImportPathCache) {
    let token = reg.identity();
    let len = reg.file_sig_canonicalizer.size();
    if cache.token != token || len < cache.file_len {
        cache.by_path.clear();
        cache.missing.clear();
        cache.canonical.clear();
        cache.resolved.clear();
        cache.token = token;
        cache.file_len = 0;
        return;
    }
    if len > cache.file_len {
        cache.resolved.retain(|_, id| id.is_some());
    }
}

fn cached_import_file_id(reg: &Registry, declaring_path: &str, from: &str) -> Option<Option<usize>> {
    IMPORT_PATH_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_import_cache(reg, &mut cache);
        cache.resolved.get(&(declaring_path.to_string(), from.to_string())).copied()
    })
}

fn store_import_file_id(reg: &Registry, declaring_path: &str, from: &str, id: Option<usize>) {
    IMPORT_PATH_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_import_cache(reg, &mut cache);
        cache.resolved.insert((declaring_path.to_string(), from.to_string()), id);
    })
}

fn canonicalize_import(path: &std::path::Path) -> Option<std::path::PathBuf> {
    IMPORT_PATH_CACHE.with(|slot| {
        let cache = slot.borrow();
        if cache.missing.contains(path) {
            return None;
        }
        if let Some(canonical) = cache.canonical.get(path) {
            return Some(canonical.clone());
        }
        drop(cache);
        match std::fs::canonicalize(path) {
            Ok(canonical) => {
                slot.borrow_mut().canonical.insert(path.to_path_buf(), canonical.clone());
                Some(canonical)
            }
            Err(_) => {
                slot.borrow_mut().missing.insert(path.to_path_buf());
                None
            }
        }
    })
}

fn remember_import_files(reg: &Registry) {
    IMPORT_PATH_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_import_cache(reg, &mut cache);
        let len = reg.file_sig_canonicalizer.size();
        if cache.file_len == len {
            return;
        }
        for id in cache.file_len..len {
            if let Some(file) = reg.file_sig_canonicalizer.get_model(id) {
                let path = file.get_absolute_file_path().to_string();
                if let Ok(canonical) = std::fs::canonicalize(&path) {
                    cache.by_path.insert(canonical.to_string_lossy().into_owned(), id);
                }
                cache.by_path.insert(path, id);
            }
        }
        cache.file_len = len;
    });
}

fn file_id_at_canonical_path(reg: &Registry, path: &str) -> Option<usize> {
    let indexed = IMPORT_PATH_CACHE.with(|slot| slot.borrow().by_path.get(path).copied());
    if let Some(id) = indexed {
        if let Some(file) = reg.file_sig_canonicalizer.get_model(id) {
            if file.get_absolute_file_path() == path {
                return Some(id);
            }
        }
    }
    for id in 0..reg.file_sig_canonicalizer.size() {
        if let Some(file) = reg.file_sig_canonicalizer.get_model(id) {
            if file.get_absolute_file_path() == path {
                return Some(id);
            }
        }
    }
    None
}

fn resolve_sdk_module_file(reg: &Registry, from: &str) -> Option<crate::model::ark_file::ArkFile> {
    let dts = format!("{}.d.ts", from);
    let ts = format!("{}.ts", from);
    let ets = format!("{}.ets", from);
    let size = reg.file_sig_canonicalizer.size();
    for id in 0..size {
        if let Some(f) = reg.file_sig_canonicalizer.get_model(id) {
            if f.is_project_file() {
                continue;
            }
            let basename = std::path::Path::new(f.get_absolute_file_path())
                .file_name()
                .map(|b| b.to_string_lossy().to_string())
                .unwrap_or_default();
            if basename == dts || basename == ts || basename == ets {
                return Some(f.clone());
            }
        }
    }
    None
}

fn find_class_in_file_namespaces(reg: &Registry, file: &crate::model::ark_file::ArkFile, name: &str) -> Option<ArkClass> {
    for ns in file.get_namespaces(reg) {
        for &id in ns.get_top_class_sig_ids() {
            if let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) {
                if c.get_name(reg) == name {
                    return Some(c.clone());
                }
            }
        }
    }
    None
}

struct SuperClassCache {
    token: u64,
    file_len: usize,
    class_len: usize,
    by_class: std::collections::HashMap<i32, Option<i32>>,
}

thread_local! {
    static SUPER_CLASS_CACHE: std::cell::RefCell<SuperClassCache> = std::cell::RefCell::new(SuperClassCache {
        token: 0,
        file_len: 0,
        class_len: 0,
        by_class: std::collections::HashMap::new(),
    });
}

fn prepare_super_cache(reg: &Registry, cache: &mut SuperClassCache) {
    let token = reg.identity();
    let file_len = reg.file_sig_canonicalizer.size();
    let class_len = reg.class_sig_canonicalizer.size();
    if cache.token != token || file_len < cache.file_len || class_len < cache.class_len {
        cache.by_class.clear();
        cache.token = token;
        cache.file_len = file_len;
        cache.class_len = class_len;
        return;
    }
    if file_len > cache.file_len || class_len > cache.class_len {
        cache.by_class.retain(|_, id| id.is_some());
        cache.file_len = file_len;
        cache.class_len = class_len;
    }
}

fn cached_super_class(reg: &Registry, class_id: i32) -> Option<Option<i32>> {
    SUPER_CLASS_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_super_cache(reg, &mut cache);
        cache.by_class.get(&class_id).copied()
    })
}

fn store_super_class(reg: &Registry, class_id: i32, super_id: Option<i32>) {
    SUPER_CLASS_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        prepare_super_cache(reg, &mut cache);
        cache.by_class.insert(class_id, super_id);
    })
}

pub(crate) fn resolve_super_class(reg: &Registry, cls: &ArkClass) -> Option<ArkClass> {
    let class_id = cls.get_class_sig_id();
    if let Some(cached) = cached_super_class(reg, class_id) {
        return cached.and_then(|id| reg.class_sig_canonicalizer.get_model(id as usize).cloned());
    }
    let resolved = resolve_super_class_uncached(reg, cls);
    store_super_class(reg, class_id, resolved.as_ref().map(|class| class.get_class_sig_id()).filter(|id| *id >= 0));
    resolved
}

fn resolve_super_class_uncached(reg: &Registry, cls: &ArkClass) -> Option<ArkClass> {
    let super_name = cls.get_super_class_name();
    if super_name.is_empty() {
        return None;
    }
    let base_name = split_heritage_base_name(&super_name);
    let file_id = cls.get_declaring_file_id();
    if file_id < 0 {
        return None;
    }
    let file = reg.file_sig_canonicalizer.get_model(file_id as usize)?;
    if let Some(c) = find_class_in_file(reg, file, &base_name) {
        return Some(c);
    }
    if let Some(ns_id) = cls.get_declaring_namespace_sig_id() {
        if let Some(ns) = reg.namespace_sig_canonicalizer.get_model(ns_id as usize) {
            for &id in ns.get_top_class_sig_ids() {
                if let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) {
                    if c.get_name(reg) == base_name {
                        return Some(c.clone());
                    }
                }
            }
        }
    }
    let imports: Vec<(String, bool, String)> = file
        .import_infos
        .values()
        .filter(|info| info.get_import_clause_name() == base_name)
        .filter_map(|info| {
            let from = info.get_from()?.to_string();
            Some((from, info.is_default(), info.get_origin_name()))
        })
        .collect();
    for (from, is_default, origin_name) in imports {
        if let Some(target_file) = resolve_import_file(reg, file, &from) {
            if is_default {
                if let Some(c) = find_default_export_class(reg, &target_file) {
                    return Some(c);
                }
            }
            if let Some(c) = find_class_in_file(reg, &target_file, &origin_name) {
                return Some(c);
            }
        }
    }
    if base_name.contains('.') {
        let mut parts = base_name.splitn(2, '.');
        let prefix = parts.next().unwrap_or("");
        let suffix = parts.next().unwrap_or("");
        let imports: Vec<String> = file
            .import_infos
            .values()
            .filter(|info| info.get_import_clause_name() == prefix)
            .filter_map(|info| info.get_from().map(|from| from.to_string()))
            .collect();
        for from in imports {
            let target_file = resolve_import_file(reg, file, &from).or_else(|| resolve_sdk_module_file(reg, &from));
            if let Some(target_file) = target_file {
                if let Some(c) = find_class_in_file(reg, &target_file, suffix).or_else(|| find_class_in_file_namespaces(reg, &target_file, suffix)) {
                    return Some(c);
                }
            }
        }
    }
    None
}

pub(crate) fn find_default_export_class(reg: &Registry, file: &crate::model::ark_file::ArkFile) -> Option<ArkClass> {
    for info in file.get_export_infos() {
        if info.is_default() {
            if let Some(crate::model::ark_export::ExportRef::Class(cid)) = info.ark_export {
                if let Some(c) = reg.class_sig_canonicalizer.get_model(cid as usize) {
                    return Some(c.clone());
                }
            }
        }
    }
    None
}

pub(crate) fn ensure_super_constructors(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &ArkClass, visited: &mut std::collections::HashSet<i32>) {
    if visited.contains(&cls.get_class_sig_id()) {
        return;
    }
    visited.insert(cls.get_class_sig_id());
    let mut super_class = resolve_super_class(reg, cls);
    while let Some(sc) = super_class {
        if visited.contains(&sc.get_class_sig_id()) {
            break;
        }
        if sc.get_method_with_name(reg, CONSTRUCTOR_NAME).is_none() && need_default_constructor(reg, &sc, class_is_library(reg, &sc)) {
            let mut sc_mut = sc.clone();
            ensure_super_constructors(reg, ir_arena, cfgs, &sc_mut, visited);
            build_default_constructor_body(reg, ir_arena, cfgs, &mut sc_mut);
            reg.register_class(sc_mut.get_class_sig_id(), sc_mut);
        }
        super_class = resolve_super_class(reg, &sc);
    }
}

fn build_default_constructor_body(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass) -> bool {
    let class_sig = cls.get_signature(reg).clone();
    let class_type_id = reg.class_type_id(&class_sig, None);
    let cid = cls.get_class_sig_id();
    let super_ctor = resolve_super_class(reg, cls).and_then(|sc| sc.get_method_with_name(reg, CONSTRUCTOR_NAME));
    let parameters = super_ctor.as_ref().map(|sc| sc.get_parameters(reg)).unwrap_or_default();
    let this_local = ir_arena.add_value(ValueData::Local(LocalData {
        name: "this".to_string(),
        type_id: class_type_id,
        original_value: None,
        declaring_stmt: None,
        used_stmts: Vec::new(),
        const_flag: false,
    }));
    let this_ref = ir_arena.add_value(ValueData::ThisRef { type_id: class_type_id });
    let this_def = ir_arena.add_stmt(StmtKind::Assign { left: this_local, right: this_ref });
    let ret = ir_arena.add_stmt(StmtKind::Return { op: this_local });
    let mut block = BasicBlock::new();
    block.id = 0;
    let mut locals: IndexMap<String, u32> = IndexMap::new();
    let mut parameter_args = Vec::new();
    let mut first_stmt = this_def;
    for (index, p) in parameters.iter().enumerate() {
        let param_ref = ir_arena.add_value(ValueData::ParameterRef {
            index: index as u32,
            param_type_id: p.type_id,
        });
        let param_local = ir_arena.add_value(ValueData::Local(LocalData {
            name: p.name.clone(),
            type_id: p.type_id,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        let assign = ir_arena.add_stmt(StmtKind::Assign { left: param_local, right: param_ref });
        if index == 0 {
            first_stmt = assign;
        }
        block.add_stmt(assign);
        locals.insert(p.name.clone(), param_local);
        parameter_args.push(param_local);
    }
    block.add_stmt(this_def);
    if let Some(sc) = &super_ctor {
        if let Some(super_sig) = sc.get_signature(reg).cloned() {
            let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&super_sig);
            let super_invoke = ir_arena.add_value(ValueData::InstanceInvokeExpr {
                base: this_local,
                invoke: InvokeExprData {
                    signature: None,
                    method_name: None,
                    method_sig_id,
                    temp_method_sig_id,
                    args: parameter_args,
                    real_generic_type_ids: None,
                    instantiated_type_id: None,
                    spread_flags: None,
                },
            });
            block.add_stmt(ir_arena.add_stmt(StmtKind::Invoke { invoke_expr: super_invoke }));
        }
    }
    block.add_stmt(ret);
    let mut cfg = Cfg::new();
    cfg.add_block(block);
    cfg.set_starting_stmt(first_stmt);
    let cfg_id = cfgs.len() as u32;
    cfgs.push(cfg);
    let sub = MethodSubSignature::new(CONSTRUCTOR_NAME, parameters, class_type_id, false);
    let sig = MethodSignature::new(cid, sub, None);
    let mut ctor = ArkMethod::new(cid);
    ctor.set_implementation_signature(reg, sig);
    ctor.set_generated(true);
    ctor.set_impl_origin_full_position(FullPosition::DEFAULT);
    let mut body = ArkBody::new(locals, cfg_id);
    body.add_local("this", this_local);
    ctor.set_body(body);
    check_and_update_method(reg, &mut ctor, cls);
    cls.add_method(reg, &ctor);
    true
}

pub fn ensure_default_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass) -> bool {
    let category = cls.get_category();
    if cls.get_method_with_name(reg, CONSTRUCTOR_NAME).is_some() || (category != class_category::CLASS && category != class_category::OBJECT) || cls.is_default_ark_class(reg) || cls.is_declare() {
        return false;
    }
    build_default_constructor(reg, ir_arena, cfgs, cls)
}
