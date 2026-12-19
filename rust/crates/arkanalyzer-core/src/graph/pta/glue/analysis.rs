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

use super::dispatch::SharedSelector;
use super::dispatch::build_selector;
use super::dispatch::callee_this_ref;
use super::dispatch::instance_base;
use super::dispatch::run_function_invoke_dispatch;
use super::external::GlueExternalResolver;
use super::functions::cfg_stmt_ids;
use super::functions::method_func_stmts;
use super::functions::method_param_values;
use super::functions::method_return_values;
use super::functions::method_return_values_with_stmts;
use super::resolver::build_closure_lookup;
use super::resolver::build_foreach_info;
use super::resolver::build_function_method_ids;
use super::resolver::build_local_aliases;
use super::resolver::build_sdk_info;
use super::resolver::container_class_map;
use super::resolver::setup_arrow_function_this;
use crate::base::ir::FieldRefData;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::r#type::TypeData;
use crate::graph::call_graph::CallGraph;
use crate::graph::pta::config::PointerAnalysisConfig;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::ir_adapter::IrAdapter;
use crate::graph::pta::pag::CallSiteKey;
use crate::graph::pta::pag::Pag;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag_builder::CSFuncID;
use crate::graph::pta::pag_builder::CallArg;
use crate::graph::pta::pag_builder::CallContext;
use crate::graph::pta::pag_builder::CalleeInfo;
use crate::graph::pta::pag_builder::ContextSelection;
use crate::graph::pta::pag_builder::ExternalScopeValue;
use crate::graph::pta::pag_builder::FuncQuery;
use crate::graph::pta::pag_builder::FuncStmt;
use crate::graph::pta::pag_builder::PagBuilder;
use crate::graph::pta::pag_builder::ReachabilityContext;
use crate::graph::pta::pag_builder::StaticCallSite;
use crate::graph::pta::pointer_analysis::PointerAnalysis;
use crate::graph::pta::utils::BuiltApiType;
use crate::scene::Scene;

pub struct WholeProjectAnalysis {
    pub analysis: PointerAnalysis,
    pub entries: Vec<u32>,
}

pub struct MethodAnalysis {
    pub analysis: PointerAnalysis,
    pub entry_func_id: u32,
}

pub fn pointer_analysis_for_method(scene: &Scene, cg: &CallGraph, method_sig_id: i32, config: &PointerAnalysisConfig) -> Option<MethodAnalysis> {
    if method_sig_id < 0 {
        return None;
    }
    let func_id = method_sig_id as u32;
    scene.get_method(func_id)?;
    let analysis = analyze_with_entries(scene, cg, &[func_id], config)?;
    Some(MethodAnalysis { analysis, entry_func_id: func_id })
}

pub fn pointer_analysis_for_whole_project(scene: &Scene, cg: &CallGraph, config: &PointerAnalysisConfig) -> Option<WholeProjectAnalysis> {
    let mut entry_ids: Vec<i32> = cg.entries().to_vec();
    entry_ids.extend(
        cg.get_nodes()
            .iter()
            .filter(|(id, node)| {
                node.kind != crate::graph::call_graph::CallGraphNodeKind::Virtual
                    && !node.is_sdk
                    && !cg
                        .get_callers(**id)
                        .iter()
                        .any(|site| site.caller >= 0 && scene.get_method(site.caller as u32).and_then(|method| method.body.as_ref().and_then(|body| body.get_cfg())).is_some())
            })
            .map(|(id, _)| *id),
    );
    for method in scene.get_all_methods() {
        if method.get_name(&scene.registry).contains("%dflt") {
            if let Some(sig_id) = method.get_method_sig_id() {
                entry_ids.push(sig_id as i32);
            }
        }
    }
    entry_ids.extend(crate::graph::rta::pick_entries(scene));
    entry_ids.sort_unstable();
    entry_ids.dedup();
    let entries: Vec<u32> = entry_ids.into_iter().filter(|id| *id >= 0).map(|id| id as u32).collect();
    if entries.is_empty() {
        return None;
    }
    let analysis = analyze_with_entries(scene, cg, &entries, config)?;
    Some(WholeProjectAnalysis { analysis, entries })
}

pub(super) fn resolve_method_id(scene: &Scene, sig_id: u32) -> Option<u32> {
    if scene.get_method(sig_id).is_some() {
        return Some(sig_id);
    }
    for method in scene.get_all_methods() {
        let declared = method.get_declare_sig_ids().map(|ids| ids.contains(&sig_id)).unwrap_or(false);
        if declared || method.get_implement_sig_id() == Some(sig_id) {
            return method.get_method_sig_id();
        }
    }
    None
}

fn analyze_with_entries(scene: &Scene, cg: &CallGraph, entries: &[u32], config: &PointerAnalysisConfig) -> Option<PointerAnalysis> {
    let registry = &scene.registry;
    let is_function_type = |type_id: u32| matches!(registry.type_canonicalizer.get(type_id), Some(TypeData::Function { .. } | TypeData::Closure { .. }));
    let field_name = |field: &FieldRefData| {
        registry
            .field_sig_canonicalizer
            .get(field.get_field_sig_id().max(0) as usize)
            .map(|signature| signature.field_name.clone())
            .unwrap_or_else(|| format!("field{}", field.get_field_sig_id()))
    };
    let is_collection_class = |class_name: &str| crate::graph::pta::utils::is_collection_class(class_name);
    let class_name_of_type = |type_id: u32| match registry.type_canonicalizer.get(type_id) {
        Some(TypeData::Class { class_sig_id, .. }) if class_sig_id >= 0 => registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name),
        _ => None,
    };
    let adapter = IrAdapter {
        arena: &scene.ir_arena,
        is_function_type: &is_function_type,
        field_name: &field_name,
        is_collection_class: &is_collection_class,
        class_name_of_type: &class_name_of_type,
        local_aliases: None,
    };
    let stmts_for = |func: u32| method_stmts_for(scene, &adapter, cg, func);
    let returns_for = |func: u32| method_return_values(scene, &adapter, func);
    let is_static = |func: u32| scene.get_method(func).map(|method| method.is_static()).unwrap_or(false);
    let calls_for = |site: &CallSiteKey| calls_for_site(scene, cg, &adapter, site);

    let mut builder = PagBuilder::new(Pag::new(config.pts_collection_type), config.analysis_scale);
    builder.set_container_classes(container_class_map(scene, &adapter));
    builder.set_function_method_ids(build_function_method_ids(scene));
    let selector = SharedSelector::new(build_selector(config));
    builder.set_plugin_selector(Box::new(selector.clone()));
    let closure_lookup = build_closure_lookup(scene);
    let closures = |value: &PagValue| -> Vec<u32> { value.value_id().and_then(|id| closure_lookup.get(&id).cloned()).unwrap_or_default() };
    let after_build = |builder: &mut PagBuilder, func_id: u32, cid: ContextId| setup_arrow_function_this(builder, scene, &adapter, func_id, cid);
    let mut reach_selector = selector.clone();
    let mut reach = ReachabilityContext {
        ctx: &mut reach_selector,
        queries: cg,
        calls_for: &calls_for,
        closures: Some(&closures),
        after_build: Some(&after_build),
    };
    builder.build_for_entries_with_calls(entries, &stmts_for, &is_static, &returns_for, &mut reach);

    let src_func_of = |value: &PagValue| source_function_of(scene, value);
    let mut external_ctx = selector.clone();

    handle_external_scope_values(scene, cg, &mut builder, &mut external_ctx, &stmts_for, &src_func_of);
    let mut reach_again = ReachabilityContext {
        ctx: &mut external_ctx,
        queries: cg,
        calls_for: &calls_for,
        closures: Some(&closures),
        after_build: Some(&after_build),
    };
    builder.handle_reachable_with(&mut reach_again);
    let inter_func_ids = builder.inter_func_pag_ids();
    for (cid, func_id) in builder.handled_funcs() {
        if inter_func_ids.contains(&func_id) {
            builder.add_edges_from_inter_func_pag(func_id, cid);
        }
    }

    let mut plugins = crate::graph::pta::plugins::default_plugin_manager();
    let mut dispatch_ctx = selector.clone();
    let mut analysis = PointerAnalysis::new(builder.take_pag());
    analysis.set_alias_groups(build_alias_groups(scene));
    analysis.set_export_variable_map(builder.export_variable_map_snapshot());
    for _ in 0..8 {
        analysis.solve_with_retrigger(&builder.take_retrigger_nodes());
        let pending = builder.take_pending_plugin_calls();
        let pag = analysis.take_pag();
        builder.set_pag(pag);
        let handled = process_pending_plugin_calls(scene, &mut builder, &mut plugins, pending);
        builder.attach_function_method_ids();
        build_waiting_function_pags(&mut builder, cg, &stmts_for);
        let dispatched = run_function_invoke_dispatch(&mut builder, &mut plugins, scene, &adapter, cg, &mut dispatch_ctx);
        build_waiting_function_pags(&mut builder, cg, &stmts_for);
        if handled || dispatched {
            let mut reach_dynamic = ReachabilityContext {
                ctx: &mut dispatch_ctx,
                queries: cg,
                calls_for: &calls_for,
                closures: Some(&closures),
                after_build: Some(&after_build),
            };
            builder.handle_reachable_with(&mut reach_dynamic);
        }
        if !handled && !dispatched {
            let pag = builder.take_pag();
            analysis.set_pag(pag);
            break;
        }
        analysis = PointerAnalysis::new(builder.take_pag());
        analysis.seed_from_existing_pts();
        analysis.set_export_variable_map(builder.export_variable_map_snapshot());
    }
    Some(analysis)
}

fn process_pending_plugin_calls(
    scene: &Scene,
    builder: &mut PagBuilder,
    plugins: &mut crate::graph::pta::plugins::PluginManager,
    pending: Vec<crate::graph::pta::pag_builder::PendingPluginCall>,
) -> bool {
    let mut handled = false;
    for pending_call in pending {
        let sdk_call = pending_call.callee_is_sdk && pending_call.method_type == BuiltApiType::NotBuiltIn;
        if sdk_call {
            if let Some(sdk) = build_sdk_info(scene, pending_call.callee_func_id) {
                let call_site = crate::graph::pta::plugins::PluginCallSite {
                    callee_func_id: pending_call.callee_func_id,
                    call_stmt: pending_call.call.call_stmt,
                    base: pending_call.base.clone(),
                    args: pending_call.call.args.iter().map(|arg| arg.value.clone()).collect(),
                    left: pending_call.call.call_stmt_left.clone(),
                    method_type: BuiltApiType::NotBuiltIn,
                    foreach: None,
                    sdk: Some(sdk),
                    storage: None,
                    function: None,
                    taskpool: None,
                    worker: None,
                };
                let callee = crate::graph::pta::plugins::PluginCallee {
                    func_id: pending_call.callee_func_id,
                    is_sdk: true,
                    is_static: false,
                    namespace: None,
                };
                let result = plugins.process_call_site(builder, &call_site, &callee, pending_call.caller_cid, 0);
                handled |= result.handled;
            }
            continue;
        }
        let Some(pending_base) = pending_call.base.clone() else {
            continue;
        };
        if std::env::var("PTA_DEBUG").is_ok() {
            let nodes = builder.pag().get_nodes_by_value(&pending_base);
            eprintln!(
                "pending {:?} base={:?} cid={} args={:?}",
                pending_call.method_type,
                pending_base,
                pending_call.caller_cid,
                pending_call.call.args.iter().map(|a| (a.is_expression, a.is_constant, a.value.value_id())).collect::<Vec<_>>()
            );
            eprintln!(
                "pending {:?} base={:?} cid={} nodes={:?}",
                pending_call.method_type,
                pending_base,
                pending_call.caller_cid,
                nodes.map(|m| m
                    .iter()
                    .map(|(cid, id)| (*cid, *id, builder.pag().get_node(*id).map(|n| n.get_point_to().iter_items()).unwrap_or_default()))
                    .collect::<Vec<_>>())
            );
        }
        let Some(by_cid) = builder.pag().get_nodes_by_value(&pending_base) else {
            continue;
        };
        let base_nodes: Vec<usize> = by_cid.values().copied().collect();
        for base_node in base_nodes {
            let points_to = builder.pag().get_node(base_node).map(|node| node.get_point_to().iter_items()).unwrap_or_default();
            let call_site = crate::graph::pta::plugins::PluginCallSite {
                callee_func_id: pending_call.callee_func_id,
                call_stmt: pending_call.call.call_stmt,
                base: Some(pending_base.clone()),
                args: pending_call.call.args.iter().map(|arg| arg.value.clone()).collect(),
                left: pending_call.call.call_stmt_left.clone(),
                method_type: pending_call.method_type,
                foreach: pending_call.call.foreach.clone(),
                sdk: None,
                storage: None,
                function: None,
                taskpool: None,
                worker: None,
            };
            let callee = crate::graph::pta::plugins::PluginCallee {
                func_id: pending_call.callee_func_id,
                is_sdk: pending_call.callee_is_sdk,
                is_static: false,
                namespace: None,
            };
            for target in points_to {
                let result = plugins.process_call_site(builder, &call_site, &callee, pending_call.caller_cid, target as usize);
                handled |= result.handled;
            }
        }
    }
    handled
}

fn build_waiting_function_pags<F>(builder: &mut PagBuilder, cg: &CallGraph, stmts_for: &F)
where
    F: Fn(u32) -> Vec<FuncStmt>,
{
    let waiting: Vec<CSFuncID> = builder.worklist().to_vec();
    for cs in waiting {
        if builder.func_pag(cs.func_id).is_none() {
            builder.build_func_pag(cs.func_id, &stmts_for(cs.func_id), cg);
        }
    }
}

fn external_scope_roots(scene: &Scene, stmt: u32) -> Vec<u32> {
    let mut roots: Vec<u32> = Vec::new();
    match scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) {
        Some(StmtKind::Assign { right, .. }) => match scene.ir_arena.values.get(right.get() as usize) {
            Some(ValueData::InstanceInvokeExpr { base, invoke }) => {
                roots.push(base.get());
                roots.extend(scene.ir_arena.invoke_args_of(invoke).iter().map(|id| id.get()));
            }
            Some(ValueData::Local(_)) => roots.push(right.get()),
            _ => {}
        },
        Some(StmtKind::Invoke { invoke_expr }) => {
            if let Some(ValueData::InstanceInvokeExpr { base, invoke }) = scene.ir_arena.values.get(invoke_expr.get() as usize) {
                roots.push(base.get());
                roots.extend(scene.ir_arena.invoke_args_of(invoke).iter().map(|id| id.get()));
            }
        }
        _ => {}
    }
    roots
}

fn handle_external_scope_values<F, G>(scene: &Scene, cg: &CallGraph, builder: &mut PagBuilder, external_ctx: &mut dyn ContextSelection, stmts_for: &F, src_func_of: &G)
where
    F: Fn(u32) -> Vec<FuncStmt>,
    G: Fn(&PagValue) -> Option<u32>,
{
    let resolver = GlueExternalResolver { scene };
    let mut method_stmts: Vec<(u32, u32)> = Vec::new();
    for method in scene.get_all_methods() {
        let Some(sig_id) = method.get_method_sig_id() else {
            continue;
        };
        let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        method_stmts.extend(cfg_stmt_ids(cfg).into_iter().map(|stmt| (sig_id, stmt)));
    }
    for (sig_id, stmt) in method_stmts {
        let roots = external_scope_roots(scene, stmt);
        let mut candidates = Vec::new();
        for root in roots {
            collect_external_values(scene, root, &mut candidates);
        }
        for value_id in candidates {
            let Some(ValueData::Local(local)) = scene.ir_arena.values.get(value_id as usize) else {
                continue;
            };
            let name = crate::base::ir::local_str(&scene.ir_arena.strings, local);
            if local.get_declaring_stmt().is_some() || name == "this" || name.starts_with('%') {
                continue;
            }
            let value = PagValue::Local { value_id, name: name.to_string() };
            let external = ExternalScopeValue::Local {
                value,
                has_declaring_stmt: false,
                is_this: false,
                has_type: true,
            };
            builder.handle_value_from_external_scope(
                &external,
                sig_id,
                None,
                &resolver,
                &FuncQuery {
                    src_func_of: &src_func_of,
                    stmts_for: &|func| stmts_for(func),
                },
                &mut CallContext { ctx: external_ctx, queries: cg },
            );
        }
    }
}

fn method_stmts_for(scene: &Scene, adapter: &IrAdapter<'_>, cg: &CallGraph, func: u32) -> Vec<FuncStmt> {
    let mut stmts = method_func_stmts(scene, adapter, func);
    if stmts.is_empty() {
        for call_site in cg.get_call_sites_of(func as i32) {
            stmts.push(FuncStmt::Invoke { stmt: call_site.stmt });
        }
    }
    stmts
}

fn calls_for_site(scene: &Scene, cg: &CallGraph, adapter: &IrAdapter<'_>, site: &CallSiteKey) -> Option<(StaticCallSite, CalleeInfo)> {
    if site.callee < 0 {
        return None;
    }
    let func_id = resolve_method_id(scene, site.callee as u32).unwrap_or(site.callee as u32);
    let node = cg.get_node(site.callee);
    let is_sdk = node.map(|node| node.is_sdk).unwrap_or(true);
    let has_cfg = !is_sdk && scene.get_method(func_id).is_some();
    let (params, returns, statements) = if has_cfg {
        (
            method_param_values(scene, adapter, func_id),
            method_return_values_with_stmts(scene, adapter, func_id),
            method_func_stmts(scene, adapter, func_id),
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    let args: Vec<CallArg> = adapter
        .invoke_args(site.stmt.into())
        .into_iter()
        .map(|id| {
            adapter.call_arg(id).unwrap_or(CallArg {
                value: PagValue::Constant {
                    value_id: id.into(),
                    text: String::new(),
                },
                kind: crate::graph::pta::pag::PagNodeKind::LocalVar,
                is_constant: false,
                is_expression: true,
            })
        })
        .collect();
    let left = adapter.assign_left(site.stmt.into());
    let signature = cg.signature_of(site.callee).unwrap_or_default();
    let method_type = crate::graph::pta::utils::get_built_in_api_type(signature);
    let foreach = if method_type == crate::graph::pta::utils::BuiltApiType::Foreach {
        build_foreach_info(scene, adapter, signature, &adapter.invoke_args(site.stmt.into()))
    } else {
        None
    };
    Some((
        StaticCallSite {
            args,
            base: instance_base(scene, site.stmt, adapter),
            this_ref: callee_this_ref(scene, adapter, func_id),
            foreach,
            call_stmt: site.stmt,
            call_stmt_left: left,
            bind: None,
        },
        CalleeInfo {
            func_id,
            has_cfg,
            is_sdk,
            params,
            returns,
            statements,
            return_is_class_type: false,
            is_static: scene.get_method(func_id).map(|method| method.is_static()).unwrap_or(false),
        },
    ))
}

fn source_function_of(scene: &Scene, value: &PagValue) -> Option<u32> {
    let value_id = value.value_id()?;
    scene
        .get_all_methods()
        .into_iter()
        .find(|method| method.body.as_ref().map(|body| body.get_locals().values().any(|id| *id == value_id)).unwrap_or(false))
        .and_then(|method| method.get_method_sig_id())
}

fn collect_external_values(scene: &Scene, value_id: u32, out: &mut Vec<u32>) {
    match scene.ir_arena.values.get(value_id as usize) {
        Some(ValueData::Local(_)) => out.push(value_id),
        Some(ValueData::InstanceFieldRef { base, .. }) => collect_external_values(scene, base.get(), out),
        _ => {}
    }
}

#[doc(alias = "buildAliasGroups")]
pub fn build_alias_groups(scene: &Scene) -> Vec<Vec<u32>> {
    let aliases = build_local_aliases(scene);
    let mut by_target: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for (source, target) in aliases {
        by_target.entry(target).or_default().push(source);
    }
    by_target
        .into_iter()
        .map(|(target, mut members)| {
            members.push(target);
            members.sort_unstable();
            members.dedup();
            members
        })
        .collect()
}
