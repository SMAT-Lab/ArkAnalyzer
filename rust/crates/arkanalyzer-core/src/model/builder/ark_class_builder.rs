#![allow(clippy::too_many_arguments)]

use crate::base::ir::{InvokeExprData, IrArena, StmtId, StmtKind, ValueData};
use crate::base::position::{FullPosition, build_line_starts_shared};
use crate::common::consts::{ANONYMOUS_CLASS_PREFIX, INSTANCE_INIT_METHOD_NAME, STATIC_INIT_METHOD_NAME};
use crate::common::registry::Registry;
use crate::common::value_transformer::{EnumFieldInfo, ValueTransformer};
use crate::graph::cfg::{BasicBlock, Cfg};
use crate::graph::cfg_builder::CfgBuilder;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_field::{ArkField, field_category};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use crate::model::builder::ark_field_builder::{build_index_signature_to_ark_field, build_property_to_ark_field};
use crate::model::builder::ark_method_builder::{build_ark_method_from_class, build_ark_method_signature_from_class, build_deferred_method_body, wire_nested_into_class};
use crate::model::builder::builder_utils::{build_decorators, build_modifiers, handle_property_access_expression};
use crate::model::builder::method_builder::{check_and_update_method, full_position_from_node};
use crate::model::builder::ts_node2_type::{TypeBuildContext, build_type_parameters, ts_node2_type};
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{get_text, is_identifier_kind, is_property_access_expression_kind};
use indexmap::IndexMap;

fn is_class_method(kind: u16) -> bool {
    matches!(kind, 173 | 174 | 176 | 177 | 178 | 179 | 180)
}

fn build_parameter_property_fields(reg: &mut Registry, ir_arena: &mut IrArena, ast: &Arena, constructor: NodeId, text: &[u16], cls: &mut ArkClass) {
    for parameter in ast.get(constructor).nodes_field("parameters") {
        let modifiers = build_modifiers(ast, parameter);
        if modifiers == 0 {
            continue;
        }
        let Some(name_node) = ast.get(parameter).node_field("name") else {
            continue;
        };
        let name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let type_id = if let Some(type_node) = ast.get(parameter).node_field("type") {
            let generics = cls.get_generic_type_ids().unwrap_or(&[]).to_vec();
            let ctx = TypeBuildContext::field(&generics)
                .with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id())
                .with_class_sig_id(cls.get_class_sig_id())
                .with_declaring_key(cls.get_signature(reg).hash_code);
            ts_node2_type(reg, ast, type_node, text, &ctx, None)
        } else {
            reg.unknown_type_id()
        };
        let mut field = ArkField::new(cls.get_class_sig_id());
        field.set_category(field_category::PARAMETER_PROPERTY);
        field.set_origin_full_position(full_position_from_node(ast, parameter, text, &build_line_starts_shared(text)));
        field.add_modifier(modifiers);
        if ast.get(parameter).node_field("questionToken").is_some() {
            field.set_question_token(true);
        }
        field.set_signature(reg, &FieldSignature::new_class(&name, cls.get_class_sig_id(), type_id, false, None));
        cls.add_field(&field);
        if let Some(initializer) = ast.get(parameter).node_field("initializer") {
            let kind = ast.get(initializer).kind;
            let raw = arkanalyzer_parser::utilities::get_text(ast, initializer, text);
            let constant = match kind {
                8 => Some(crate::base::constant::Constant::number(&raw, reg.number_type_id())),
                10 => Some(crate::base::constant::Constant::string(raw.trim_matches('\'').trim_matches('"'), reg.string_type_id())),
                9 | 14 => Some(crate::base::constant::Constant::boolean(kind == 14, reg.boolean_type_id())),
                _ => None,
            };
            if let Some(constant) = constant {
                let value = ir_arena.add_value(crate::base::ir::ValueData::Constant(constant));
                cls.parameter_property_defaults.insert(name, value);
            }
        }
    }
}

fn init_heritage(ast: &Arena, cls_node: NodeId, text: &[u16], cls: &mut ArkClass) {
    let mut map: IndexMap<String, u16> = IndexMap::new();
    for &clause in &ast.get(cls_node).nodes_field("heritageClauses") {
        let cn = ast.get(clause);
        let token = cn.int_field("token").unwrap_or(0) as u16;
        for &ty in &cn.nodes_field("types") {
            let tn = ast.get(ty);
            let name = if tn.field("typeArguments").is_some() {
                get_text(ast, ty, text)
            } else if let Some(expr) = tn.node_field("expression") {
                let en = ast.get(expr);
                if is_identifier_kind(en.kind) {
                    en.str_field("escapedText").unwrap_or("").to_string()
                } else if is_property_access_expression_kind(en.kind) {
                    handle_property_access_expression(ast, expr)
                } else {
                    get_text(ast, ty, text)
                }
            } else {
                get_text(ast, ty, text)
            };
            map.insert(name, token);
        }
    }
    let super_name = map.iter().find(|(_, t)| **t == 95).map(|(n, _)| n.clone()).unwrap_or_default();
    cls.heritage_classes.insert(super_name, None);
    for name in map.keys() {
        cls.heritage_classes.insert(name.clone(), None);
    }
}

fn init_instance_init_method(reg: &mut Registry, cls: &mut ArkClass) {
    let sub = MethodSubSignature::new(INSTANCE_INIT_METHOD_NAME, Vec::new(), reg.void_type_id(), false);
    let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
    let mut m = ArkMethod::new(cls.get_class_sig_id());
    m.set_implementation_signature(reg, sig);
    m.set_generated(true);
    m.set_impl_origin_full_position(FullPosition::new(0, 0, 0, 0));
    check_and_update_method(reg, &mut m, cls);
    cls.add_method(reg, &m);
    cls.instance_init_method_sig_id = m.get_method_sig_id();
}

fn init_static_init_method(reg: &mut Registry, cls: &mut ArkClass) {
    let sub = MethodSubSignature::new(STATIC_INIT_METHOD_NAME, Vec::new(), reg.void_type_id(), false);
    let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
    let mut m = ArkMethod::new(cls.get_class_sig_id());
    m.set_implementation_signature(reg, sig);
    m.set_generated(true);
    m.set_modifiers(modifier_type::STATIC);
    m.set_impl_origin_full_position(FullPosition::new(0, 0, 0, 0));
    check_and_update_method(reg, &mut m, cls);
    cls.add_method(reg, &m);
    cls.static_init_method_sig_id = m.get_method_sig_id();
}

pub fn build_normal_ark_class(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast: &Arena, cls_node: NodeId, text: &[u16], cls: &mut ArkClass, this_type_id: u32) {
    let kind = ast.get(cls_node).kind;
    let category = match kind {
        264 | 232 => class_category::CLASS,
        265 => class_category::STRUCT,
        267 => class_category::INTERFACE,
        269 => class_category::ENUM,
        _ => return,
    };
    if cls.get_class_sig_id() < 0 {
        let class_name = ast
            .get(cls_node)
            .node_field("name")
            .map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())
            .unwrap_or_default();
        let class_sig = ClassSignature::new(&class_name, cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
        cls.set_signature(reg, &class_sig);
    }
    if category == class_category::STRUCT {
        if let Some(props) = ast.get(cls_node).node_field("structPropsTypeLiteral") {
            let ctx = TypeBuildContext::class(&[]).with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
            let _ = crate::model::builder::ts_node2_type::ts_node2_type(reg, ast, props, text, &ctx, None);
        }
    }
    let type_params = ast.get(cls_node).nodes_field("typeParameters");
    if !type_params.is_empty() {
        let ctx = TypeBuildContext::class(&[]).with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
        let generics = build_type_parameters(reg, ast, &type_params, text, &ctx);
        cls.set_generic_type_ids(Some(generics));
    }
    init_heritage(ast, cls_node, text, cls);
    cls.set_modifiers(build_modifiers(ast, cls_node));
    cls.set_decorators(build_decorators(ast, cls_node, text));
    cls.set_category(category);
    if category == class_category::STRUCT && cls.get_super_class_name().is_empty() {
        cls.heritage_classes.insert("CustomComponent".to_string(), None);
    }
    if category == class_category::CLASS || category == class_category::STRUCT {
        reg.register_custom_component(cls);
    }
    let line_starts = crate::base::position::build_line_starts_shared(text);
    let mods = ast.get(cls_node).nodes_field("modifiers");
    let raw_start = if let Some(last) = mods.last() {
        ast.get(*last).end as usize
    } else {
        ast.get(cls_node).pos as usize
    };
    let start = arkanalyzer_parser::text::skip_trivia(text, raw_start, false, false, false) as u32;
    cls.set_origin_full_position(FullPosition::build_from_offsets(&line_starts, start, ast.get(cls_node).end));
    if category == class_category::CLASS || category == class_category::STRUCT {
        init_instance_init_method(reg, cls);
        init_static_init_method(reg, cls);
    } else if category == class_category::ENUM {
        init_static_init_method(reg, cls);
    }
    let members_started = std::time::Instant::now();
    build_ark_class_members(reg, ir_arena, cfgs, ast, cls_node, text, cls, this_type_id);
    crate::common::build_counters::add("build.members", members_started.elapsed().as_nanos() as u64);
}

pub(crate) fn sync_class_methods_from_registry(reg: &mut Registry, cls: &mut ArkClass) {
    let cid = cls.get_class_sig_id();
    if cid < 0 {
        return;
    }
    let class_total: usize = cls.method_name_index.values().map(Vec::len).sum::<usize>() + cls.static_method_name_index.values().map(Vec::len).sum::<usize>();
    let reg_total = {
        let reg_cls = match reg.class_sig_canonicalizer.get_model(cid as usize) {
            Some(c) => c,
            None => return,
        };
        let total = reg_cls.method_name_index.values().map(Vec::len).sum::<usize>() + reg_cls.static_method_name_index.values().map(Vec::len).sum::<usize>();
        if total == class_total {
            if reg_cls.anonymous_method_number > cls.anonymous_method_number {
                cls.anonymous_method_number = reg_cls.anonymous_method_number;
            }
            return;
        }
        total
    };
    let _ = reg_total;
    let (reg_anon, candidates) = {
        let reg_cls = match reg.class_sig_canonicalizer.get_model(cid as usize) {
            Some(c) => c,
            None => return,
        };
        let anon = reg_cls.anonymous_method_number;
        let mut ids: indexmap::IndexSet<crate::base::ids::MethodId> = indexmap::IndexSet::new();
        for entry in reg_cls.method_name_index.values() {
            for &id in entry {
                ids.insert(id);
            }
        }
        for entry in reg_cls.static_method_name_index.values() {
            for &id in entry {
                ids.insert(id);
            }
        }
        let mut cands = Vec::new();
        for id in ids {
            if let Some(m) = reg.method_sig_canonicalizer.get_model(id.get() as usize) {
                cands.push((id.get(), m.get_name(reg)));
            }
        }
        (anon, cands)
    };
    if reg_anon > cls.anonymous_method_number {
        cls.anonymous_method_number = reg_anon;
    }
    for (id, name) in candidates {
        let exists = match cls.method_name_index.get(&name) {
            Some(ids) => ids.iter().any(|&i| reg.method_sig_canonicalizer.get_model(i.get() as usize).is_some()),
            None => false,
        };
        if !exists {
            if let Some(m) = reg.method_sig_canonicalizer.get_model(id as usize).cloned() {
                cls.add_method(reg, &m);
            }
        }
    }
}

fn collect_field_nested(reg: &mut Registry, cfgs: &mut Vec<Cfg>, vt: &mut ValueTransformer, cls: &mut ArkClass) -> Vec<(NodeId, ArkMethod, u32)> {
    let nested = vt.drain_pending_nested();
    let nested_classes = vt.drain_pending_nested_classes();
    let deferred = vt.drain_deferred_bodies();
    if let Some(c) = vt.declaring_class.as_ref() {
        if c.anonymous_method_number > cls.anonymous_method_number {
            cls.anonymous_method_number = c.anonymous_method_number;
        }
    }
    wire_nested_into_class(reg, cfgs, cls, nested, nested_classes);
    for (_, mtd, _) in &deferred {
        cls.add_method(reg, mtd);
    }
    sync_class_methods_from_registry(reg, cls);
    deferred
}

pub fn build_ark_class_members(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast: &Arena, cls_node: NodeId, text: &[u16], cls: &mut ArkClass, this_type_id: u32) {
    let members = ast.get(cls_node).nodes_field("members");
    let node_kind = ast.get(cls_node).kind;
    let is_class_like = matches!(node_kind, 264 | 232 | 265);
    let is_enum = node_kind == 269;
    let class_sig = cls.get_signature(reg).clone();
    let class_type_id = reg.class_type_id(&class_sig, None);
    let _ = this_type_id;
    let mut instance_vt = if is_class_like { Some(ValueTransformer::new(ir_arena, class_type_id)) } else { None };
    let mut static_vt = if is_class_like || is_enum { Some(ValueTransformer::new(ir_arena, class_type_id)) } else { None };
    if let Some(vt) = instance_vt.as_mut() {
        vt.defer_callable_bodies = true;
    }
    if let Some(vt) = static_vt.as_mut() {
        vt.defer_callable_bodies = true;
    }
    let mut deferred_field_bodies: Vec<(NodeId, ArkMethod, u32)> = Vec::new();
    let mut instance_init_stmts: Vec<StmtId> = Vec::new();
    let mut static_init_stmts: Vec<StmtId> = Vec::new();
    let mut enum_field_info = EnumFieldInfo::default();
    let static_block_nodes: Vec<NodeId> = members.iter().copied().filter(|&m| ast.get(m).kind == 175).collect();
    let block_sig_ids = if is_class_like && !static_block_nodes.is_empty() {
        build_static_blocks_for_class(reg, ir_arena, cfgs, ast, &static_block_nodes, text, cls, class_type_id)
    } else {
        Vec::new()
    };
    let mut static_block_id = 0usize;
    let mut deferred_methods: Vec<(NodeId, ArkMethod)> = Vec::new();
    let mut pending_field_initializers: indexmap::IndexMap<i32, Vec<u32>> = indexmap::IndexMap::new();
    let signatures_started = std::time::Instant::now();
    for &member in &members {
        if is_class_method(ast.get(member).kind) {
            if ast.get(member).kind == 176 {
                build_parameter_property_fields(reg, ir_arena, ast, member, text, cls);
            }
            let mtd = build_ark_method_signature_from_class(reg, ast, member, text, cls, None);
            deferred_methods.push((member, mtd));
        }
    }
    crate::common::build_counters::add("build.method_sig", signatures_started.elapsed().as_nanos() as u64);
    let (instance_methods, static_methods): (Vec<_>, Vec<_>) = deferred_methods.into_iter().partition(|(_, m)| !m.is_static());
    let mut deferred_methods = instance_methods;
    deferred_methods.extend(static_methods);
    for &member in &members {
        let kind = ast.get(member).kind;
        if is_class_method(kind) {
            continue;
        }
        if kind == 308 {
            let field = build_property_to_ark_field(reg, ast, member, text, cls);
            let field_sig = field.get_signature(reg).clone();
            let field_name = field.get_name(reg);
            let field_origin_position = Some(field.get_origin_full_position());
            let init_node = ast.get(member).node_field("initializer");
            if let Some(vt) = static_vt.as_mut() {
                vt.set_model_context(cls.clone(), Some(STATIC_INIT_METHOD_NAME.to_string()));
                vt.enum_member_to_stmts(
                    ir_arena,
                    reg,
                    ast,
                    &field_sig,
                    &field_name,
                    init_node,
                    text,
                    &mut static_init_stmts,
                    field_origin_position,
                    &mut enum_field_info,
                );
                deferred_field_bodies.extend(collect_field_nested(reg, cfgs, vt, cls));
            }
        } else if kind == 171 || kind == 170 {
            reg.register_class(cls.get_class_sig_id(), cls.clone());
            let prop_started = std::time::Instant::now();
            let field = build_property_to_ark_field(reg, ast, member, text, cls);
            crate::common::build_counters::add("build.mem_prop", prop_started.elapsed().as_nanos() as u64);
            sync_class_methods_from_registry(reg, cls);
            if let Some(init_node) = ast.get(member).node_field("initializer") {
                let field_sig = field.get_signature(reg).clone();
                let field_origin_position = Some(field.get_origin_full_position());
                let mut field_initializer_stmts: Vec<u32> = Vec::new();
                if field.is_static() {
                    if let Some(vt) = static_vt.as_mut() {
                        vt.set_model_context(cls.clone(), Some(STATIC_INIT_METHOD_NAME.to_string()));
                        let before = static_init_stmts.len();
                        vt.field_initializer_to_stmts(ir_arena, reg, ast, &field_sig, init_node, text, &mut static_init_stmts, field_origin_position);
                        field_initializer_stmts.extend(static_init_stmts[before..].iter().copied());
                        deferred_field_bodies.extend(collect_field_nested(reg, cfgs, vt, cls));
                    }
                } else if is_class_like {
                    if let Some(vt) = instance_vt.as_mut() {
                        vt.set_model_context(cls.clone(), Some(INSTANCE_INIT_METHOD_NAME.to_string()));
                        let before = instance_init_stmts.len();
                        vt.field_initializer_to_stmts(ir_arena, reg, ast, &field_sig, init_node, text, &mut instance_init_stmts, field_origin_position);
                        field_initializer_stmts.extend(instance_init_stmts[before..].iter().copied());
                        deferred_field_bodies.extend(collect_field_nested(reg, cfgs, vt, cls));
                    }
                }
                field_initializer_stmts.retain(|&stmt| !matches!(ir_arena.stmt(stmt).kind, StmtKind::Dummy { .. }));
                if !field_initializer_stmts.is_empty() {
                    pending_field_initializers.insert(field.get_field_sig_id(), field_initializer_stmts);
                }
            }
        } else if kind == 181 {
            reg.register_class(cls.get_class_sig_id(), cls.clone());
            build_index_signature_to_ark_field(reg, ast, member, text, cls);
            sync_class_methods_from_registry(reg, cls);
        } else if kind == 175 {
            if let Some(&sig_id) = block_sig_ids.get(static_block_id) {
                if let Some(sig) = reg.method_sig_canonicalizer.get(sig_id as usize) {
                    let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&sig);
                    let invoke = ir_arena.add_value(ValueData::StaticInvokeExpr {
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
                    static_init_stmts.push(ir_arena.add_stmt(StmtKind::Invoke { invoke_expr: invoke }));
                }
            }
            static_block_id += 1;
        }
    }
    let post_started = std::time::Instant::now();
    for (field_sig_id, initializer) in std::mem::take(&mut pending_field_initializers) {
        if field_sig_id >= 0 {
            if let Some(mut field) = reg.field_sig_canonicalizer.get_model(field_sig_id as usize).cloned() {
                field.set_initializer(initializer);
                cls.add_field(&field);
                reg.field_sig_canonicalizer.set_model(field_sig_id as usize, field);
            }
        }
    }
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    crate::common::build_counters::add("build.mem_post", post_started.elapsed().as_nanos() as u64);
    if reg.defer_class_bodies {
        reg.deferred_class_bodies.push((cls.get_class_sig_id(), class_type_id, deferred_methods, deferred_field_bodies));
    } else {
        let deferred_started = std::time::Instant::now();
        for (member, mut mtd) in deferred_methods {
            build_deferred_method_body(reg, ir_arena, cfgs, ast, member, text, cls, class_type_id, &mut mtd);
        }
        crate::common::build_counters::add("build.mem_deferred", deferred_started.elapsed().as_nanos() as u64);
        for (node, mut mtd, ttid) in deferred_field_bodies {
            build_deferred_method_body(reg, ir_arena, cfgs, ast, node, text, cls, ttid, &mut mtd);
        }
    }
    if is_class_like {
        let defaults: Vec<(String, u32)> = cls.parameter_property_defaults.iter().map(|(name, value)| (name.clone(), *value)).collect();
        if !defaults.is_empty() {
            if let Some(vt) = instance_vt.as_ref() {
                for (name, value) in defaults {
                    let Some(field) = cls.get_field_with_name(reg, &name) else {
                        continue;
                    };
                    let field_sig_id = field.get_field_sig_id();
                    let field_type = field.get_type_id(reg);
                    let field_ref = ir_arena.add_value(crate::base::ir::ValueData::InstanceFieldRef {
                        base: vt.this_local,
                        field: crate::base::ir::FieldRefData {
                            field_sig_id,
                            temp_field_sig_id: None,
                            real_generic_type_ids: None,
                            instantiated_type_id: Some(field_type),
                        },
                        dynamic: false,
                    });
                    let assign = ir_arena.add_stmt(StmtKind::Assign { left: field_ref, right: value });
                    instance_init_stmts.push(assign);
                }
            }
        }
        if let Some(sig_id) = cls.instance_init_method_sig_id {
            if let Some(vt) = instance_vt {
                build_init_method(reg, ir_arena, cfgs, sig_id, instance_init_stmts, vt.locals, vt.this_local, class_type_id);
            }
        }
        if let Some(sig_id) = cls.static_init_method_sig_id {
            if let Some(vt) = static_vt {
                build_init_method(reg, ir_arena, cfgs, sig_id, static_init_stmts, vt.locals, vt.this_local, class_type_id);
            }
        }
    } else if is_enum {
        if let Some(sig_id) = cls.static_init_method_sig_id {
            if let Some(vt) = static_vt {
                build_init_method(reg, ir_arena, cfgs, sig_id, static_init_stmts, vt.locals, vt.this_local, class_type_id);
            }
        }
    }
}

pub fn build_deferred_class_bodies(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast: &Arena, text: &[u16]) {
    let deferred = std::mem::take(&mut reg.deferred_class_bodies);
    for (class_sig_id, class_type_id, methods, field_bodies) in deferred {
        let mut cls = match reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
            Some(c) => c,
            None => continue,
        };
        for (member, mut mtd) in methods {
            build_deferred_method_body(reg, ir_arena, cfgs, ast, member, text, &mut cls, class_type_id, &mut mtd);
        }
        for (node, mut mtd, ttid) in field_bodies {
            build_deferred_method_body(reg, ir_arena, cfgs, ast, node, text, &mut cls, ttid, &mut mtd);
        }
        reg.register_class(cls.get_class_sig_id(), cls.clone());
    }
}

fn build_static_blocks_for_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    static_block_nodes: &[NodeId],
    text: &[u16],
    cls: &mut ArkClass,
    class_type_id: u32,
) -> Vec<u32> {
    let line_starts = build_line_starts_shared(text);
    let mut sig_ids = Vec::new();
    for (block_id, &member) in static_block_nodes.iter().enumerate() {
        let method_name = format!("%statBlock{}", block_id);
        let sub = MethodSubSignature::new(&method_name, Vec::new(), reg.void_type_id(), true);
        let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
        let mut m = ArkMethod::new(cls.get_class_sig_id());
        m.set_implementation_signature(reg, sig);
        m.set_generated(true);
        m.set_impl_origin_full_position(full_position_from_node(ast, member, text, &line_starts));
        let mut nested = Vec::new();
        let mut nested_classes = Vec::new();
        if let Some(body_node) = ast.get(member).node_field("body") {
            let stmts = ast.get(body_node).nodes_field("statements");
            let mut cb = CfgBuilder::new();
            cb.declaring_method_sig_id = m.get_method_sig_id();
            cb.declaring_class = Some(cls.clone());
            cb.line_starts = std::rc::Rc::clone(&line_starts);
            cb.build_statement_graph(&stmts, ast, text);
            let (cfg, locals, _globals) = cb.build_cfg(ir_arena, reg, ast, text, &[], class_type_id);
            let cfg_id = cfgs.len() as u32;
            cfgs.push(cfg);
            m.set_body(ArkBody::new(locals, cfg_id));
            nested = std::mem::take(&mut cb.nested_methods);
            nested_classes = std::mem::take(&mut cb.nested_classes);
        }
        check_and_update_method(reg, &mut m, cls);
        cls.add_method(reg, &m);
        wire_nested_into_class(reg, cfgs, cls, nested, nested_classes);
        if let Some(id) = m.get_method_sig_id() {
            sig_ids.push(id);
        }
    }
    sig_ids
}

pub fn build_init_method(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    init_method_sig_id: u32,
    init_stmts: Vec<StmtId>,
    vt_locals: IndexMap<String, u32>,
    this_local: u32,
    class_type_id: u32,
) {
    let this_ref = ir_arena.add_value(ValueData::ThisRef { type_id: class_type_id });
    let assign_stmt = ir_arena.add_stmt(StmtKind::Assign { left: this_local, right: this_ref });
    let mut cfg = Cfg::new();
    let return_stmt = ir_arena.add_stmt(StmtKind::ReturnVoid);
    let mut block = BasicBlock::new();
    block.id = 0;
    block.add_stmt(assign_stmt);
    for &s in &init_stmts {
        if matches!(&ir_arena.stmt(s).kind, StmtKind::Dummy { .. }) {
            continue;
        }
        block.add_stmt(s);
    }
    block.add_stmt(return_stmt);
    cfg.add_block(block);
    cfg.set_starting_stmt(assign_stmt);
    let cfg_id = cfgs.len() as u32;
    cfgs.push(cfg);
    let body = ArkBody::new(vt_locals, cfg_id);
    if let Some(mut method) = reg.method_sig_canonicalizer.get_model(init_method_sig_id as usize).cloned() {
        method.set_body(body);
        reg.register_method(init_method_sig_id, method);
    }
}

pub fn build_type_literal_to_ark_class(reg: &mut Registry, ast: &Arena, cls_node: NodeId, text: &[u16], cls: &mut ArkClass, name: &str, generics: &[u32]) {
    let class_sig = ClassSignature::new(name, cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    cls.set_signature(reg, &class_sig);
    cls.set_category(class_category::TYPE_LITERAL);
    if !generics.is_empty() {
        cls.set_generic_type_ids(Some(generics.to_vec()));
    }
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_ark_class_members(reg, &mut ir_arena, &mut cfgs, ast, cls_node, text, cls, 0);
}

pub fn build_class_expression_to_ark_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    cls_node: NodeId,
    text: &[u16],
    cls: &mut ArkClass,
    this_type_id: u32,
    declaring_method_class_name: Option<&str>,
    declaring_method_name: Option<&str>,
) {
    let declared_name = ast
        .get(cls_node)
        .node_field("name")
        .map(|node| ast.get(node).str_field("escapedText").unwrap_or("").to_string())
        .unwrap_or_default();
    let num = reg.next_anonymous_class_number(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    let mut class_name = if declared_name.is_empty() {
        format!("{}{}", ANONYMOUS_CLASS_PREFIX, num)
    } else {
        declared_name.clone()
    };
    if declared_name.is_empty() {
        if let (Some(mc), Some(mn)) = (declaring_method_class_name, declaring_method_name) {
            class_name = format!(
                "{}{}{}{}{}",
                class_name,
                crate::common::consts::ANONYMOUS_CLASS_DELIMITER,
                mc,
                crate::common::consts::NESTED_CLASS_METHOD_DELIMITER,
                mn
            );
        }
    }
    let class_sig = ClassSignature::new(&class_name, cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    cls.set_signature(reg, &class_sig);
    cls.set_category(class_category::CLASS);
    cls.set_origin_full_position(full_position_from_node(ast, cls_node, text, &build_line_starts_shared(text)));
    let type_params = ast.get(cls_node).nodes_field("typeParameters");
    if !type_params.is_empty() {
        let ctx = TypeBuildContext::class(&[]).with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
        let generics = build_type_parameters(reg, ast, &type_params, text, &ctx);
        cls.set_generic_type_ids(Some(generics));
    }
    init_instance_init_method(reg, cls);
    init_static_init_method(reg, cls);
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    build_ark_class_members(reg, ir_arena, cfgs, ast, cls_node, text, cls, this_type_id);
}

pub fn build_object_literal_to_ark_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast: &Arena,
    cls_node: NodeId,
    text: &[u16],
    cls: &mut ArkClass,
    _this_type_id: u32,
    declaring_method_class_name: Option<&str>,
    declaring_method_name: Option<&str>,
) {
    let num = reg.next_anonymous_class_number(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    let mut class_name = format!("{}{}", ANONYMOUS_CLASS_PREFIX, num);
    if let (Some(mc), Some(mn)) = (declaring_method_class_name, declaring_method_name) {
        class_name = format!(
            "{}{}{}{}{}",
            class_name,
            crate::common::consts::ANONYMOUS_CLASS_DELIMITER,
            mc,
            crate::common::consts::NESTED_CLASS_METHOD_DELIMITER,
            mn
        );
    }
    let class_sig = ClassSignature::new(&class_name, cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    cls.set_signature(reg, &class_sig);
    cls.set_category(class_category::OBJECT);
    cls.set_origin_full_position(full_position_from_node(ast, cls_node, text, &build_line_starts_shared(text)));
    init_instance_init_method(reg, cls);
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    let anon_this_type_id = reg.class_type_id(&class_sig, None);
    let properties = ast.get(cls_node).nodes_field("properties");
    for &prop in &properties {
        let kind = ast.get(prop).kind;
        if matches!(kind, 305..=307) {
            build_property_to_ark_field(reg, ast, prop, text, cls);
        } else {
            build_ark_method_from_class(reg, ir_arena, cfgs, ast, prop, text, cls, anon_this_type_id, None);
        }
    }
}
