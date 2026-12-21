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

use crate::base::ir::{InvokeExprData, IrArena, StmtId, StmtKind, ValueData};
use crate::base::names::synthetic::{ANONYMOUS_CLASS_PREFIX, INSTANCE_INIT_METHOD_NAME, STATIC_INIT_METHOD_NAME};
use crate::base::position::{FullPosition, build_line_starts_shared};
use crate::frontend::arkts::builder::ark_field_builder::{build_index_signature_to_ark_field, build_property_to_ark_field};
use crate::frontend::arkts::builder::ark_method_builder::{build_ark_method_from_class, build_ark_method_signature_from_class, build_deferred_method_body, wire_nested_into_class};
use crate::frontend::arkts::builder::builder_utils::{build_decorators, build_modifiers, handle_property_access_expression};
use crate::frontend::arkts::builder::method_builder::{check_and_update_method, full_position_from_node};
use crate::frontend::arkts::builder::ts_node2_type::{TypeBuildContext, build_type_parameters, ts_node2_type};
use crate::frontend::arkts::builder::{AstView, ClassTarget, MethodNames};
use crate::frontend::arkts::cfg_builder::CfgBuilder;
use crate::frontend::arkts::lowering::value_transformer::{EnumFieldInfo, EnumFieldSpec, LoweringEnv, ValueTransformer};
use crate::graph::cfg::{BasicBlock, Cfg};
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_field::{ArkField, field_category};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use crate::registry::Registry;
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{get_text, is_identifier_kind, is_property_access_expression_kind};
use indexmap::IndexMap;

fn is_class_method(kind: u16) -> bool {
    matches!(kind, 173 | 174 | 176 | 177 | 178 | 179 | 180)
}

fn build_parameter_property_fields(reg: &mut Registry, ir_arena: &mut IrArena, ast: &Arena, constructor: NodeId, text: &[u16], cls: &mut ArkClass) -> IndexMap<String, FullPosition> {
    let mut init_positions = IndexMap::new();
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
                8 => Some(crate::base::constant::Constant::number(&mut ir_arena.strings, &raw, reg.number_type_id())),
                10 => Some(crate::base::constant::Constant::string(
                    &mut ir_arena.strings,
                    raw.trim_matches('\'').trim_matches('"'),
                    reg.string_type_id(),
                )),
                9 | 14 => Some(crate::base::constant::Constant::boolean(&mut ir_arena.strings, kind == 14, reg.boolean_type_id())),
                _ => None,
            };
            if let Some(constant) = constant {
                let value = ir_arena.add_value(crate::base::ir::ValueData::Constant(constant));
                let position = full_position_from_node(ast, initializer, text, &build_line_starts_shared(text));
                init_positions.insert(name.clone(), position);
                cls.parameter_property_defaults.get_or_insert_with(|| Box::new(indexmap::IndexMap::new())).insert(name, value.into());
            }
        }
    }
    init_positions
}

fn init_heritage(ast: &Arena, cls_node: NodeId, text: &[u16], cls: &mut ArkClass) {
    let mut map: IndexMap<String, u16> = IndexMap::new();
    for &clause in &ast.get(cls_node).nodes_field("heritageClauses") {
        let cn = ast.get(clause);
        let token = cn.int_field("token").unwrap_or(0) as u16;
        for &ty in &cn.nodes_field("types") {
            let name = heritage_type_name(ast, ty, text);
            map.insert(name, token);
        }
    }
    let super_name = map.iter().find(|(_, t)| **t == 95).map(|(n, _)| n.clone()).unwrap_or_default();
    cls.heritage_classes.insert(super_name, None);
    for name in map.keys() {
        cls.heritage_classes.insert(name.clone(), None);
    }
}

fn heritage_type_name(ast: &Arena, ty: NodeId, text: &[u16]) -> String {
    let tn = ast.get(ty);
    if tn.field("typeArguments").is_some() {
        return get_text(ast, ty, text);
    }
    let Some(expr) = tn.node_field("expression") else {
        return get_text(ast, ty, text);
    };
    let en = ast.get(expr);
    if is_identifier_kind(en.kind) {
        en.str_field("escapedText").unwrap_or("").to_string()
    } else if is_property_access_expression_kind(en.kind) {
        handle_property_access_expression(ast, expr)
    } else {
        get_text(ast, ty, text)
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

#[doc(alias = "buildNormalArkClass")]
pub fn build_normal_ark_class(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, cls_node: NodeId, target: ClassTarget<'_>) {
    let AstView { ast, text } = ast_view;
    let ClassTarget { cls, this_type_id } = target;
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
            let _ = crate::frontend::arkts::builder::ts_node2_type::ts_node2_type(reg, ast, props, text, &ctx, None);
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
    build_ark_class_members(reg, ir_arena, cfgs, ast_view, cls_node, ClassTarget { cls, this_type_id });
    crate::dfx::build_counters::add("build.members", members_started.elapsed().as_nanos() as u64);
}

pub(crate) fn sync_class_methods_from_registry(reg: &mut Registry, cls: &mut ArkClass) {
    let cid = cls.get_class_sig_id();
    if cid < 0 {
        return;
    }
    let class_total: usize = cls.method_name_index.values().map(|ids| ids.len()).sum::<usize>() + cls.static_method_name_index.values().map(|ids| ids.len()).sum::<usize>();
    let reg_total = {
        let reg_cls = match reg.class_sig_canonicalizer.get_model(cid as usize) {
            Some(c) => c,
            None => return,
        };
        let total = reg_cls.method_name_index.values().map(|ids| ids.len()).sum::<usize>() + reg_cls.static_method_name_index.values().map(|ids| ids.len()).sum::<usize>();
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

#[doc(alias = "buildArkClassMembers")]
pub fn build_ark_class_members(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, cls_node: NodeId, target: ClassTarget<'_>) {
    let ast = ast_view.ast;
    let ClassTarget { cls, this_type_id } = target;
    let members = ast.get(cls_node).nodes_field("members");
    let node_kind = ast.get(cls_node).kind;
    let is_class_like = matches!(node_kind, 264 | 232 | 265);
    let is_enum = node_kind == 269;
    let class_sig = cls.get_signature(reg).clone();
    // TS interns a class's own ClassType while building members only for class-like and enum
    // declarations (the `this` locals of init methods / enum member fields). Interfaces and
    // type literals stay unresolved at build time, so their ids are assigned during inference.
    let class_type_id = if is_class_like || is_enum { reg.class_type_id(&class_sig, None) } else { 0 };
    if class_sig.class_name.starts_with(ANONYMOUS_CLASS_PREFIX) && this_type_id != 0 {
        if let Some(init_sig_id) = cls.instance_init_method_sig_id {
            // A class expression's `%instInit` this local keeps the enclosing class type.
            reg.anon_init_this_types.insert(init_sig_id, this_type_id);
        }
    }
    let mut instance_vt = if is_class_like { Some(ValueTransformer::new(ir_arena, class_type_id)) } else { None };
    let mut static_vt = if is_class_like || is_enum { Some(ValueTransformer::new(ir_arena, class_type_id)) } else { None };
    if let Some(vt) = instance_vt.as_mut() {
        vt.defer_callable_bodies = true;
    }
    if let Some(vt) = static_vt.as_mut() {
        vt.defer_callable_bodies = true;
    }
    let mut context = ClassMemberBuild {
        reg,
        ir_arena,
        cfgs,
        ast_view,
        cls,
        is_class_like,
        is_enum,
        class_type_id,
        instance_vt,
        static_vt,
        deferred_field_bodies: Vec::new(),
        instance_init_stmts: Vec::new(),
        static_init_stmts: Vec::new(),
        parameter_property_init_positions: IndexMap::new(),
        enum_field_info: EnumFieldInfo::default(),
        static_block_id: 0,
        deferred_methods: Vec::new(),
        pending_field_initializers: IndexMap::new(),
    };
    context.build_member_signatures(&members);
    let static_block_nodes: Vec<NodeId> = members.iter().copied().filter(|&m| ast.get(m).kind == 175).collect();
    let block_sig_ids = context.build_static_block_signatures(&static_block_nodes);
    context.sort_deferred_methods();
    context.build_non_method_members(&members, &block_sig_ids);
    if context.reg.abort_project_file {
        return;
    }
    context.apply_pending_field_initializers();
    if context.reg.defer_class_bodies {
        context.reg.deferred_class_bodies.push((
            context.cls.get_class_sig_id(),
            context.class_type_id,
            std::mem::take(&mut context.deferred_methods),
            std::mem::take(&mut context.deferred_field_bodies),
        ));
    } else {
        context.build_deferred_bodies();
    }
    context.build_init_methods();
}

struct ClassMemberBuild<'a> {
    reg: &'a mut Registry,
    ir_arena: &'a mut IrArena,
    cfgs: &'a mut Vec<Cfg>,
    ast_view: AstView<'a>,
    cls: &'a mut ArkClass,
    is_class_like: bool,
    is_enum: bool,
    class_type_id: u32,
    instance_vt: Option<ValueTransformer>,
    static_vt: Option<ValueTransformer>,
    deferred_field_bodies: Vec<(NodeId, ArkMethod, u32)>,
    instance_init_stmts: Vec<StmtId>,
    static_init_stmts: Vec<StmtId>,
    parameter_property_init_positions: IndexMap<String, FullPosition>,
    enum_field_info: EnumFieldInfo,
    static_block_id: usize,
    deferred_methods: Vec<(NodeId, ArkMethod)>,
    pending_field_initializers: IndexMap<i32, Vec<u32>>,
}

impl<'a> ClassMemberBuild<'a> {
    fn build_member_signatures(&mut self, members: &[NodeId]) {
        let signatures_started = std::time::Instant::now();
        for &member in members {
            if !is_class_method(self.ast_view.ast.get(member).kind) {
                continue;
            }
            if self.ast_view.ast.get(member).kind == 176 {
                self.parameter_property_init_positions
                    .extend(build_parameter_property_fields(self.reg, self.ir_arena, self.ast_view.ast, member, self.ast_view.text, self.cls));
            }
            let mtd = build_ark_method_signature_from_class(self.reg, self.ast_view.ast, member, self.ast_view.text, self.cls, None);
            self.deferred_methods.push((member, mtd));
        }
        crate::dfx::build_counters::add("build.method_sig", signatures_started.elapsed().as_nanos() as u64);
    }

    fn build_static_block_signatures(&mut self, static_block_nodes: &[NodeId]) -> Vec<u32> {
        if self.is_class_like && !static_block_nodes.is_empty() {
            build_static_blocks_for_class(
                self.reg,
                self.ir_arena,
                self.cfgs,
                self.ast_view,
                static_block_nodes,
                ClassTarget {
                    cls: &mut *self.cls,
                    this_type_id: self.class_type_id,
                },
            )
        } else {
            Vec::new()
        }
    }

    fn sort_deferred_methods(&mut self) {
        // TS buildArkClassMembers calls buildMethodsForClass (which inserts every regular method
        // into the name index in member order) before buildStaticBlocksForClass. Static-block
        // methods therefore land after the regular methods in getMethods() order.
        let (instance_methods, static_methods): (Vec<_>, Vec<_>) = std::mem::take(&mut self.deferred_methods).into_iter().partition(|(_, m)| !m.is_static());
        self.deferred_methods = instance_methods;
        self.deferred_methods.extend(static_methods);
    }

    fn build_non_method_members(&mut self, members: &[NodeId], block_sig_ids: &[u32]) {
        for &member in members {
            let kind = self.ast_view.ast.get(member).kind;
            if is_class_method(kind) {
                continue;
            }
            match kind {
                308 => self.build_enum_member(member),
                171 | 170 => self.build_property_member(member),
                181 => self.build_index_member(member),
                175 => self.build_static_block_member(block_sig_ids),
                _ => {}
            }
        }
    }

    fn build_index_member(&mut self, member: NodeId) {
        self.reg.register_class(self.cls.get_class_sig_id(), self.cls.clone());
        build_index_signature_to_ark_field(self.reg, self.ast_view.ast, member, self.ast_view.text, self.cls);
        sync_class_methods_from_registry(self.reg, self.cls);
    }

    fn build_enum_member(&mut self, member: NodeId) {
        let ast = self.ast_view.ast;
        let text = self.ast_view.text;
        let field = build_property_to_ark_field(self.reg, ast, member, text, self.cls);
        let field_sig = field.get_signature(self.reg).clone();
        let field_name = field.get_name(self.reg);
        let field_origin_position = Some(field.get_origin_full_position());
        let init_node = ast.get(member).node_field("initializer");
        if let Some(vt) = self.static_vt.as_mut() {
            vt.set_model_context(self.cls.clone(), Some(STATIC_INIT_METHOD_NAME.to_string()));
            vt.enum_member_to_stmts(
                LoweringEnv {
                    arena: self.ir_arena,
                    reg: self.reg,
                    ast,
                    text,
                },
                EnumFieldSpec {
                    field_sig: &field_sig,
                    field_name: &field_name,
                },
                init_node,
                &mut self.static_init_stmts,
                field_origin_position,
                &mut self.enum_field_info,
            );
            self.deferred_field_bodies.extend(collect_field_nested(self.reg, self.cfgs, vt, self.cls));
        }
    }

    fn build_property_member(&mut self, member: NodeId) {
        let ast = self.ast_view.ast;
        let text = self.ast_view.text;
        self.reg.register_class(self.cls.get_class_sig_id(), self.cls.clone());
        let prop_started = std::time::Instant::now();
        let field = build_property_to_ark_field(self.reg, ast, member, text, self.cls);
        crate::dfx::build_counters::add("build.mem_prop", prop_started.elapsed().as_nanos() as u64);
        sync_class_methods_from_registry(self.reg, self.cls);
        let Some(init_node) = ast.get(member).node_field("initializer") else {
            return;
        };
        let field_sig = field.get_signature(self.reg).clone();
        let field_origin_position = Some(field.get_origin_full_position());
        let mut field_initializer_stmts: Vec<u32> = Vec::new();
        if field.is_static() {
            self.build_static_field_initializer(&field_sig, init_node, field_origin_position, &mut field_initializer_stmts);
        } else if self.is_class_like {
            self.build_instance_field_initializer(&field_sig, init_node, field_origin_position, &mut field_initializer_stmts);
        }
        field_initializer_stmts.retain(|&stmt| !matches!(self.ir_arena.stmt(stmt.into()).kind, StmtKind::Dummy { .. }));
        if !field_initializer_stmts.is_empty() {
            self.pending_field_initializers.insert(field.get_field_sig_id(), field_initializer_stmts);
        }
    }

    fn build_static_field_initializer(&mut self, field_sig: &FieldSignature, init_node: NodeId, field_origin_position: Option<FullPosition>, out: &mut Vec<u32>) {
        let Some(vt) = self.static_vt.as_mut() else {
            return;
        };
        let ast = self.ast_view.ast;
        let text = self.ast_view.text;
        vt.set_model_context(self.cls.clone(), Some(STATIC_INIT_METHOD_NAME.to_string()));
        let before = self.static_init_stmts.len();
        vt.field_initializer_to_stmts(
            LoweringEnv {
                arena: self.ir_arena,
                reg: self.reg,
                ast,
                text,
            },
            field_sig,
            init_node,
            &mut self.static_init_stmts,
            field_origin_position,
        );
        out.extend(self.static_init_stmts[before..].iter().map(|stmt| stmt.get()));
        self.deferred_field_bodies.extend(collect_field_nested(self.reg, self.cfgs, vt, self.cls));
    }

    fn build_instance_field_initializer(&mut self, field_sig: &FieldSignature, init_node: NodeId, field_origin_position: Option<FullPosition>, out: &mut Vec<u32>) {
        let Some(vt) = self.instance_vt.as_mut() else {
            return;
        };
        let ast = self.ast_view.ast;
        let text = self.ast_view.text;
        vt.set_model_context(self.cls.clone(), Some(INSTANCE_INIT_METHOD_NAME.to_string()));
        let before = self.instance_init_stmts.len();
        vt.field_initializer_to_stmts(
            LoweringEnv {
                arena: self.ir_arena,
                reg: self.reg,
                ast,
                text,
            },
            field_sig,
            init_node,
            &mut self.instance_init_stmts,
            field_origin_position,
        );
        out.extend(self.instance_init_stmts[before..].iter().map(|stmt| stmt.get()));
        self.deferred_field_bodies.extend(collect_field_nested(self.reg, self.cfgs, vt, self.cls));
    }

    fn build_static_block_member(&mut self, block_sig_ids: &[u32]) {
        if let Some(&sig_id) = block_sig_ids.get(self.static_block_id) {
            if let Some(sig) = self.reg.method_sig_canonicalizer.get(sig_id as usize) {
                let (method_sig_id, temp_method_sig_id) = self.reg.route_method_signature(&sig);
                let args = self.ir_arena.intern_invoke_args(&[]);
                let invoke = self.ir_arena.add_value(ValueData::StaticInvokeExpr {
                    invoke: Box::new(InvokeExprData {
                        signature: None,
                        method_name: None,
                        method_sig_id,
                        temp_method_sig_id,
                        args,
                        real_generic_type_ids: None,
                        instantiated_type_id: None,
                        spread_flags: None,
                    }),
                });
                self.static_init_stmts.push(self.ir_arena.add_stmt(StmtKind::Invoke { invoke_expr: invoke }));
            }
        }
        self.static_block_id += 1;
    }

    fn apply_pending_field_initializers(&mut self) {
        let post_started = std::time::Instant::now();
        for (field_sig_id, initializer) in std::mem::take(&mut self.pending_field_initializers) {
            if field_sig_id < 0 {
                continue;
            }
            let Some(mut field) = self.reg.field_sig_canonicalizer.get_model(field_sig_id as usize).cloned() else {
                continue;
            };
            field.set_initializer(initializer);
            self.cls.add_field(&field);
            self.reg.field_sig_canonicalizer.set_model(field_sig_id as usize, field);
        }
        self.reg.register_class(self.cls.get_class_sig_id(), self.cls.clone());
        crate::dfx::build_counters::add("build.mem_post", post_started.elapsed().as_nanos() as u64);
    }

    fn build_deferred_bodies(&mut self) {
        let deferred_started = std::time::Instant::now();
        for (member, mut mtd) in std::mem::take(&mut self.deferred_methods) {
            build_deferred_method_body(
                self.reg,
                self.ir_arena,
                self.cfgs,
                self.ast_view,
                member,
                ClassTarget {
                    cls: &mut *self.cls,
                    this_type_id: self.class_type_id,
                },
                &mut mtd,
            );
        }
        crate::dfx::build_counters::add("build.mem_deferred", deferred_started.elapsed().as_nanos() as u64);
        for (node, mut mtd, ttid) in std::mem::take(&mut self.deferred_field_bodies) {
            build_deferred_method_body(
                self.reg,
                self.ir_arena,
                self.cfgs,
                self.ast_view,
                node,
                ClassTarget {
                    cls: &mut *self.cls,
                    this_type_id: ttid,
                },
                &mut mtd,
            );
        }
    }

    fn build_init_methods(&mut self) {
        if self.is_class_like {
            self.build_parameter_property_defaults();
            self.build_instance_init_method();
            self.build_static_init_method();
        } else if self.is_enum {
            self.build_static_init_method();
        }
    }

    fn build_parameter_property_defaults(&mut self) {
        let defaults: Vec<(String, u32)> = self
            .cls
            .parameter_property_defaults
            .iter()
            .flat_map(|defaults| defaults.iter())
            .map(|(name, value)| (name.clone(), *value))
            .collect();
        if defaults.is_empty() {
            return;
        }
        let Some(vt) = self.instance_vt.as_ref() else {
            return;
        };
        let this_local = vt.this_local;
        for (name, value) in defaults {
            let Some(field) = self.cls.get_field_with_name(self.reg, &name) else {
                continue;
            };
            let field_sig_id = field.get_field_sig_id();
            let field_type = field.get_type_id(self.reg);
            let field_ref = self.ir_arena.add_value(ValueData::InstanceFieldRef {
                base: this_local,
                field: crate::base::ir::FieldRefData::new(field_sig_id, None, Some(crate::base::ids::TypeId::from(field_type))),
            });
            let assign = self.ir_arena.add_stmt(StmtKind::Assign { left: field_ref, right: value.into() });
            let mut operand_positions = vec![FullPosition::DEFAULT, FullPosition::DEFAULT];
            if let Some(position) = self.parameter_property_init_positions.get(&name) {
                operand_positions.push(*position);
            }
            self.ir_arena.set_stmt_operand_original_positions(assign, &operand_positions);
            self.instance_init_stmts.push(assign);
        }
    }

    fn build_instance_init_method(&mut self) {
        let Some(sig_id) = self.cls.instance_init_method_sig_id else {
            return;
        };
        let Some(vt) = self.instance_vt.take() else {
            return;
        };
        build_init_method(
            self.reg,
            self.ir_arena,
            self.cfgs,
            sig_id,
            std::mem::take(&mut self.instance_init_stmts),
            vt.this_local.get(),
            self.class_type_id,
        );
    }

    fn build_static_init_method(&mut self) {
        let Some(sig_id) = self.cls.static_init_method_sig_id else {
            return;
        };
        let Some(vt) = self.static_vt.take() else {
            return;
        };
        build_init_method(
            self.reg,
            self.ir_arena,
            self.cfgs,
            sig_id,
            std::mem::take(&mut self.static_init_stmts),
            vt.this_local.get(),
            self.class_type_id,
        );
    }
}

#[doc(alias = "buildDeferredClassBodies")]
pub fn build_deferred_class_bodies(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast: &Arena, text: &[u16]) {
    let ast_view = AstView { ast, text };
    let deferred = std::mem::take(&mut reg.deferred_class_bodies);
    for (class_sig_id, class_type_id, methods, field_bodies) in deferred {
        let mut cls = match reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
            Some(c) => c,
            None => continue,
        };
        for (member, mut mtd) in methods {
            build_deferred_method_body(
                reg,
                ir_arena,
                cfgs,
                ast_view,
                member,
                ClassTarget {
                    cls: &mut cls,
                    this_type_id: class_type_id,
                },
                &mut mtd,
            );
        }
        for (node, mut mtd, ttid) in field_bodies {
            build_deferred_method_body(reg, ir_arena, cfgs, ast_view, node, ClassTarget { cls: &mut cls, this_type_id: ttid }, &mut mtd);
        }
        reg.register_class(cls.get_class_sig_id(), cls.clone());
    }
}

fn build_static_blocks_for_class(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, static_block_nodes: &[NodeId], target: ClassTarget<'_>) -> Vec<u32> {
    let AstView { ast, text } = ast_view;
    let ClassTarget { cls, this_type_id: class_type_id } = target;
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
            let (cfg, locals, globals) = cb.build_cfg(ir_arena, reg, ast, text, &[], class_type_id);
            let cfg_id = cfgs.len() as u32;
            cfgs.push(cfg);
            // A static block is an outermost method in TS (no outer method), so its
            // built body goes through handleGlobalAndClosure: globals leave the locals.
            let mut body = ArkBody::from_owned_names(ir_arena, locals, cfg_id);
            body.apply_globals(ir_arena, &globals);
            m.set_body(body);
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

#[doc(alias = "buildInitMethod")]
pub fn build_init_method(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, init_method_sig_id: u32, init_stmts: Vec<StmtId>, this_local: u32, class_type_id: u32) {
    let this_ref = ir_arena.add_value(ValueData::ThisRef { type_id: class_type_id });
    let assign_stmt = ir_arena.add_stmt(StmtKind::Assign {
        left: this_local.into(),
        right: this_ref,
    });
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
    cfg.add_block(ir_arena, block);
    cfg.set_starting_stmt(assign_stmt);
    let cfg_id = cfgs.len() as u32;
    cfgs.push(cfg);
    // TS's finalizeInitMethod rebuilds the locals set from `this` plus every local defined
    // by an init statement (a Set in statement order) — not the whole transformer table.
    let mut locals: IndexMap<String, u32> = IndexMap::new();
    if let ValueData::Local(local) = ir_arena.value(this_local.into()) {
        let name = crate::base::ir::local_str(&ir_arena.strings, local).to_string();
        locals.insert(name, this_local);
    }
    for &stmt_id in &init_stmts {
        if let StmtKind::Assign { left, .. } = &ir_arena.stmt(stmt_id).kind {
            let left_id: u32 = (*left).into();
            if let ValueData::Local(local) = ir_arena.value(*left) {
                let name = crate::base::ir::local_str(&ir_arena.strings, local).to_string();
                locals.entry(name).or_insert(left_id);
            }
        }
    }
    let body = ArkBody::from_owned_names(ir_arena, locals, cfg_id);
    if let Some(mut method) = reg.method_sig_canonicalizer.get_model(init_method_sig_id as usize).cloned() {
        method.set_body(body);
        reg.register_method(init_method_sig_id, method);
    }
}

#[doc(alias = "buildTypeLiteralToArkClass")]
pub fn build_type_literal_to_ark_class(reg: &mut Registry, ast: &Arena, cls_node: NodeId, text: &[u16], cls: &mut ArkClass, name: &str, generics: &[u32]) {
    let class_sig = ClassSignature::new(name, cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    cls.set_signature(reg, &class_sig);
    cls.set_category(class_category::TYPE_LITERAL);
    if !generics.is_empty() {
        cls.set_generic_type_ids(Some(generics.to_vec()));
    }
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_ark_class_members(reg, &mut ir_arena, &mut cfgs, AstView { ast, text }, cls_node, ClassTarget { cls, this_type_id: 0 });
}

#[doc(alias = "buildClassExpressionToArkClass")]
pub fn build_class_expression_to_ark_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast_view: AstView<'_>,
    cls_node: NodeId,
    target: ClassTarget<'_>,
    method_names: MethodNames<'_>,
) {
    let AstView { ast, text } = ast_view;
    let ClassTarget { cls, this_type_id } = target;
    let MethodNames {
        class_name: declaring_method_class_name,
        method_name: declaring_method_name,
    } = method_names;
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
                crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER,
                mc,
                crate::base::names::synthetic::NESTED_CLASS_METHOD_DELIMITER,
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
    build_ark_class_members(reg, ir_arena, cfgs, ast_view, cls_node, ClassTarget { cls, this_type_id });
}

#[doc(alias = "buildObjectLiteralToArkClass")]
pub fn build_object_literal_to_ark_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast_view: AstView<'_>,
    cls_node: NodeId,
    target: ClassTarget<'_>,
    method_names: MethodNames<'_>,
) {
    let AstView { ast, text } = ast_view;
    let ClassTarget { cls, this_type_id: _ } = target;
    let MethodNames {
        class_name: declaring_method_class_name,
        method_name: declaring_method_name,
    } = method_names;
    let num = reg.next_anonymous_class_number(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
    let mut class_name = format!("{}{}", ANONYMOUS_CLASS_PREFIX, num);
    if let (Some(mc), Some(mn)) = (declaring_method_class_name, declaring_method_name) {
        class_name = format!(
            "{}{}{}{}{}",
            class_name,
            crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER,
            mc,
            crate::base::names::synthetic::NESTED_CLASS_METHOD_DELIMITER,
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
            build_ark_method_from_class(
                reg,
                ir_arena,
                cfgs,
                ast_view,
                prop,
                ClassTarget {
                    cls: &mut *cls,
                    this_type_id: anon_this_type_id,
                },
                None,
            );
        }
    }
}
