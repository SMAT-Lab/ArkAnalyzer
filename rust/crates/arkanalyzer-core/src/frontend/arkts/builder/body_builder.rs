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

#![allow(clippy::type_complexity)]

use crate::base::ir::{IrArena, StmtId, StmtKind};
use crate::frontend::arkts::builder::{AstView, BodyNodes, DeclaringMethod};
use crate::frontend::arkts::cfg_builder::CfgBuilder;
use crate::frontend::arkts::lowering::ir_transformer::IrTransformer;
use crate::frontend::arkts::lowering::value_transformer::more_than_one_address;
use crate::graph::cfg::{BasicBlock, Cfg};
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;
use arkanalyzer_parser::ast::{Arena, NodeId};
use indexmap::IndexMap;

pub fn extract_body_stmts(ast: &Arena, method_node: NodeId) -> Option<Vec<NodeId>> {
    let kind = ast.get(method_node).kind;
    match kind {
        263 | 174 | 176 | 177 | 178 | 218 => ast.get(method_node).node_field("body").map(|body| ast.get(body).nodes_field("statements")),
        219 => {
            let body = ast.get(method_node).node_field("body")?;
            if ast.get(body).kind == 242 { Some(ast.get(body).nodes_field("statements")) } else { None }
        }
        173 | 180 | 179 | 184 => None,
        _ => Some(ast.get(method_node).nodes_field("statements")),
    }
}

#[doc(alias = "isArkuiBuilderMethod")]
pub fn is_arkui_builder_method(reg: &Registry, method_sig_id: Option<u32>) -> bool {
    let sig_id = match method_sig_id {
        Some(id) => id,
        None => return false,
    };
    if reg.implicit_builder_methods.contains(&sig_id) {
        return true;
    }
    let sig = match reg.method_sig_canonicalizer.get(sig_id as usize) {
        Some(s) => s,
        None => return false,
    };
    if let Some(method) = reg.method_sig_canonicalizer.get_model(sig_id as usize) {
        for d in method.get_decorators() {
            if d.get_kind() == "Builder" || d.get_kind() == "LocalBuilder" {
                return true;
            }
        }
    }
    if sig.method_sub_signature.method_name != "build" || sig.method_sub_signature.static_flag {
        return false;
    }
    let Some(cls) = reg.class_sig_canonicalizer.get_model(sig.declaring_class_sig_id as usize) else {
        return false;
    };
    if !cls.has_component_decorator() {
        return false;
    }
    let file_id = cls.get_declaring_file_id();
    if file_id < 0 {
        return false;
    }
    let Some(file) = reg.file_sig_canonicalizer.get_model(file_id as usize) else {
        return false;
    };
    file.get_name(reg).ends_with(".ets")
}

fn build_simple_arrow_body(
    arena: &mut IrArena,
    reg: &mut Registry,
    ast_view: AstView<'_>,
    nodes: BodyNodes,
    parameters: &[(String, u32)],
    this_type_id: u32,
    declaring: DeclaringMethod<'_>,
) -> (Cfg, IndexMap<String, u32>, IndexMap<String, u32>, Vec<(ArkMethod, Cfg)>, Vec<(ArkClass, Vec<Cfg>)>) {
    let AstView { ast, text } = ast_view;
    let BodyNodes { method_node, body_node } = nodes;
    let DeclaringMethod {
        sig_id: declaring_method_sig_id,
        class: declaring_class,
    } = declaring;
    let mut it = IrTransformer::new(arena, this_type_id);
    let line_starts = crate::base::position::build_line_starts_shared(text);
    it.vt.set_line_starts(std::rc::Rc::clone(&line_starts));
    it.vt.declaring_method_sig_id = declaring_method_sig_id;
    it.vt.in_builder_method = is_arkui_builder_method(reg, declaring_method_sig_id);
    if let Some(cls) = declaring_class {
        it.vt.set_model_context(cls.clone(), None);
    } else {
        it.vt.restore_model_context(arena, reg);
    }
    if it.vt.declaring_method_name.is_none() {
        it.vt.declaring_method_name = declaring_method_sig_id
            .and_then(|sig_id| reg.method_sig_canonicalizer.get(sig_id as usize))
            .map(|sig| sig.method_sub_signature.method_name.to_string());
    }
    it.pre_register_local_classes(arena, reg, ast, body_node, text);
    let params_position = crate::frontend::arkts::builder::method_builder::params_positions_from_node(ast, method_node, text, &line_starts);
    let mut stmts: Vec<StmtId> = it.vt.prebuild_stmts(arena, parameters, &params_position);
    let result = it.vt.ts_node_to_value_and_stmts(arena, reg, ast, body_node, text);
    stmts.extend(result.stmts);
    let mut value = result.value;
    let mut positions = result.positions;
    if more_than_one_address(arena.value(value)) {
        let (v, p) = it.vt.generate_assign_stmt_for_value_into(arena, value, &positions, &mut stmts);
        value = v;
        positions = p;
    }
    let mut return_positions = vec![positions.first().copied().unwrap_or(crate::base::position::FullPosition::DEFAULT)];
    return_positions.extend(positions.iter().copied());
    let return_stmt = arena.add_stmt(StmtKind::Return { op: value });
    arena.set_stmt_operand_original_positions(return_stmt, &return_positions);
    stmts.push(return_stmt);
    let mut block = BasicBlock::new();
    block.id = 0;
    for &s in &stmts {
        block.add_stmt(s);
    }
    let mut cfg = Cfg::new();
    cfg.add_block(arena, block);
    if let Some(&first) = stmts.first() {
        cfg.set_starting_stmt(first);
    }
    let nested = it.vt.drain_pending_nested();
    let nested_classes = it.vt.drain_pending_nested_classes();
    let globals = it
        .vt
        .globals
        .as_ref()
        .map(|globals| globals.iter().map(|(name, id)| (name.clone(), id.get())).collect())
        .unwrap_or_default();
    let locals = it.vt.locals.iter().map(|(name, id)| (name.clone(), id.get())).collect();
    (cfg, locals, globals, nested, nested_classes)
}

#[allow(clippy::type_complexity)]
#[doc(alias = "buildMethodBody")]
pub fn build_method_body(
    arena: &mut IrArena,
    reg: &mut Registry,
    ast_view: AstView<'_>,
    method_node: NodeId,
    parameters: &[(String, u32)],
    this_type_id: u32,
    declaring: DeclaringMethod<'_>,
) -> Option<(
    Cfg,
    indexmap::IndexMap<String, u32>,
    indexmap::IndexMap<String, u32>,
    Vec<(crate::model::ark_method::ArkMethod, Cfg)>,
    Vec<(crate::model::ark_class::ArkClass, Vec<Cfg>)>,
)> {
    let AstView { ast, text } = ast_view;
    let DeclaringMethod {
        sig_id: declaring_method_sig_id,
        class: declaring_class,
    } = declaring;
    if ast.get(method_node).kind == 219 {
        if let Some(body) = ast.get(method_node).node_field("body") {
            if ast.get(body).kind != 242 {
                return Some(build_simple_arrow_body(
                    arena,
                    reg,
                    ast_view,
                    BodyNodes { method_node, body_node: body },
                    parameters,
                    this_type_id,
                    DeclaringMethod {
                        sig_id: declaring_method_sig_id,
                        class: declaring_class,
                    },
                ));
            }
        }
    }
    let extract_started = std::time::Instant::now();
    let body_stmts = extract_body_stmts(ast, method_node)?;
    crate::dfx::build_counters::add("body.extract", extract_started.elapsed().as_nanos() as u64);
    let mut cb = CfgBuilder::new();
    cb.declaring_method_sig_id = declaring_method_sig_id;
    cb.declaring_class = declaring_class.cloned();
    cb.ast_root = Some(method_node);
    cb.in_builder_method = is_arkui_builder_method(reg, declaring_method_sig_id);
    cb.line_starts = crate::base::position::build_line_starts_shared(text);
    let graph_started = std::time::Instant::now();
    cb.build_statement_graph(&body_stmts, ast, text);
    crate::dfx::build_counters::add("body.graph", graph_started.elapsed().as_nanos() as u64);
    let cfg_started = std::time::Instant::now();
    let (cfg, locals, globals) = cb.build_cfg(arena, reg, ast, text, parameters, this_type_id);
    crate::dfx::build_counters::add("body.cfg", cfg_started.elapsed().as_nanos() as u64);
    Some((cfg, locals, globals, std::mem::take(&mut cb.nested_methods), std::mem::take(&mut cb.nested_classes)))
}
