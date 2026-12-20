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

use super::wiring::wire_nested_into_class;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::position::build_line_starts_shared;
use crate::frontend::arkts::builder::AstView;
use crate::frontend::arkts::builder::CallableOptions;
use crate::frontend::arkts::builder::ClassTarget;
use crate::frontend::arkts::builder::DeclaringMethod;
use crate::frontend::arkts::builder::body_builder::build_method_body;
use crate::frontend::arkts::builder::builder_utils::build_decorators;
use crate::frontend::arkts::builder::method_builder::MethodSignatureContext;
use crate::frontend::arkts::builder::method_builder::build_method_signature;
use crate::frontend::arkts::builder::method_builder::check_and_update_method;
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::graph::cfg::Cfg;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use indexmap::IndexMap;

pub(super) fn invoke_method_name(reg: &Registry, invoke: &InvokeExprData) -> Option<String> {
    if invoke.method_sig_id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            return Some(sig.method_sub_signature.method_name.to_string());
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return Some(sig.method_sub_signature.method_name.to_string());
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                return Some(sig.method_sub_signature.method_name.to_string());
            }
        }
    }
    None
}

#[doc(alias = "buildArkMethodFromClass")]
pub fn build_ark_method_from_class(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    cfgs: &mut Vec<Cfg>,
    ast_view: AstView<'_>,
    method_node: NodeId,
    target: ClassTarget<'_>,
    declaring_method_name: Option<&str>,
) -> ArkMethod {
    let AstView { ast, text } = ast_view;
    let ClassTarget { cls, this_type_id } = target;
    let class_generics: Vec<u32> = cls.get_generic_type_ids().unwrap_or(&[]).to_vec();
    let class_sig = cls.get_signature(reg).clone();
    let cid = cls.get_class_sig_id();
    let line_starts = build_line_starts_shared(text);
    let mut anonymous_counter = cls.anonymous_method_number;
    let build = build_method_signature(
        reg,
        ast_view,
        method_node,
        MethodSignatureContext {
            class_generics: &class_generics,
            declaring_class_sig_id: cid,
            declaring_class_temp_sig_id: None,
            declaring_class_sig: &class_sig,
            anonymous_counter: &mut anonymous_counter,
            declaring_method_name,
            line_starts: &line_starts,
        },
    );
    cls.anonymous_method_number = anonymous_counter;
    let mut mtd = ArkMethod::new(cid);
    mtd.return_type_annotated = ast.get(method_node).node_field("type").is_some();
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
        if let Some((cfg, locals, globals, nested, nested_classes)) = build_method_body(
            ir_arena,
            reg,
            ast_view,
            method_node,
            &parameters,
            this_type_id,
            DeclaringMethod {
                sig_id: Some(body_method_sig_id),
                class: Some(&*cls),
            },
        ) {
            let cfg_id = cfgs.len() as u32;
            cfgs.push(cfg);
            let mut body = ArkBody::from_owned_names(ir_arena, locals, cfg_id);
            body.apply_globals(ir_arena, &globals);
            mtd.captured_globals = body.used_globals.clone();
            mtd.set_body(body);
            wire_nested_into_class(reg, cfgs, cls, nested, nested_classes);
        }
    } else {
        mtd.set_declare_signatures(reg, vec![build.signature]);
        mtd.set_declare_origin_full_positions(vec![position]);
    }
    crate::frontend::arkts::builder::ark_class_builder::sync_class_methods_from_registry(reg, cls);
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

#[doc(alias = "buildArkMethodSignatureFromClass")]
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
    let ast_view = AstView { ast, text };
    let build = build_method_signature(
        reg,
        ast_view,
        method_node,
        MethodSignatureContext {
            class_generics: &class_generics,
            declaring_class_sig_id: cid,
            declaring_class_temp_sig_id: None,
            declaring_class_sig: &class_sig,
            anonymous_counter: &mut anonymous_counter,
            declaring_method_name,
            line_starts: &line_starts,
        },
    );
    crate::dfx::build_counters::add("build.sig_body", sig_started.elapsed().as_nanos() as u64);
    cls.anonymous_method_number = anonymous_counter;
    let sync_started = std::time::Instant::now();
    crate::frontend::arkts::builder::ark_class_builder::sync_class_methods_from_registry(reg, cls);
    crate::dfx::build_counters::add("build.sig_sync", sync_started.elapsed().as_nanos() as u64);
    let mut mtd = ArkMethod::new(cid);
    mtd.return_type_annotated = ast.get(method_node).node_field("type").is_some();
    mtd.set_modifiers(build.modifiers);
    let decorator_started = std::time::Instant::now();
    let decorators = build_decorators(ast, method_node, text);
    crate::dfx::build_counters::add("build.sig_decorators", decorator_started.elapsed().as_nanos() as u64);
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
    crate::dfx::build_counters::add("build.sig_check", check_started.elapsed().as_nanos() as u64);
    let register_started = std::time::Instant::now();
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    crate::dfx::build_counters::add("build.sig_register", register_started.elapsed().as_nanos() as u64);
    mtd
}

#[doc(alias = "buildDeferredMethodBody")]
pub fn build_deferred_method_body(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, method_node: NodeId, target: ClassTarget<'_>, mtd: &mut ArkMethod) {
    let ClassTarget { cls, this_type_id } = target;
    if mtd.implement_sig_id.is_none() {
        return;
    }
    let parameters: Vec<(String, u32)> = mtd.get_parameters(reg).iter().map(|p| (p.name.clone(), p.type_id)).collect();
    if let Some((cfg, locals, globals, nested, nested_classes)) = build_method_body(
        ir_arena,
        reg,
        ast_view,
        method_node,
        &parameters,
        this_type_id,
        DeclaringMethod {
            sig_id: mtd.get_method_sig_id(),
            class: Some(&*cls),
        },
    ) {
        let cfg_id = cfgs.len() as u32;
        cfgs.push(cfg);
        let mut body = ArkBody::from_owned_names(ir_arena, locals, cfg_id);
        body.apply_globals(ir_arena, &globals);
        mtd.captured_globals = body.used_globals.clone();
        mtd.set_body(body);
        wire_nested_into_class(reg, cfgs, cls, nested, nested_classes);
        crate::frontend::arkts::builder::ark_class_builder::sync_class_methods_from_registry(reg, cls);
        cls.add_method(reg, mtd);
        if let Some(reg_cls) = reg.class_sig_canonicalizer.get_model(cls.get_class_sig_id() as usize) {
            if reg_cls.anonymous_method_number > cls.anonymous_method_number {
                cls.anonymous_method_number = reg_cls.anonymous_method_number;
            }
        }
        reg.register_class(cls.get_class_sig_id(), cls.clone());
    }
}

#[doc(alias = "buildCallableMethod")]
pub fn build_callable_method(
    reg: &mut Registry,
    ir_arena: &mut IrArena,
    ast_view: AstView<'_>,
    method_node: NodeId,
    target: ClassTarget<'_>,
    options: CallableOptions<'_>,
) -> (ArkMethod, Option<Cfg>, IndexMap<String, u32>, Vec<(ArkMethod, Cfg)>, Vec<(ArkClass, Vec<Cfg>)>) {
    let AstView { ast, text } = ast_view;
    let ClassTarget { cls, this_type_id } = target;
    let CallableOptions {
        declaring_method_name,
        outer_method_sig_id,
        builder_flag,
    } = options;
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
        if let Some((cfg, locals, g, n, nc)) = build_method_body(
            ir_arena,
            reg,
            ast_view,
            method_node,
            &parameters,
            this_type_id,
            DeclaringMethod {
                sig_id: mtd.get_method_sig_id(),
                class: Some(&*cls),
            },
        ) {
            mtd.set_body(ArkBody::from_owned_names(ir_arena, locals, 0));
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
    mtd.captured_globals = (!globals.is_empty()).then(|| Box::new(crate::model::ark_body::share_global_names(ir_arena, &globals)));
    (mtd, body_cfg, globals, nested, nested_classes)
}
