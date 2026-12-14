//! Entry points for the pointer analysis on a real `Scene`.
//!
//! Mirrors `PointerAnalysis.pointerAnalysisForMethod`: build the call graph inputs from the
//! scene IR, hand them to `PagBuilder`, then solve. The whole-project entry additionally needs
//! the dummy main and dynamic-call reanalysis wiring, which are not ported yet.

use crate::base::ir::{FieldRefData, StmtKind, ValueData};
use crate::base::r#type::TypeData;
use crate::graph::call_graph::CallGraph;
use crate::scene::Scene;

use super::config::{ContextType, PointerAnalysisConfig};
use super::context::{KCallSiteContextSelector, KFuncContextSelector, KObjContextSelector};
use super::ir_adapter::IrAdapter;
use super::pag::{CallSiteKey, Pag, PagValue};
use super::pag_builder::ContextSelection;
use super::pag_builder::{CallArg, CalleeInfo, CalleeResolver, FuncStmt, PagBuilder, ReachabilityContext, ReturnValue, StaticCallSite, StaticCalleeProvider};
use super::pag_builder::{ExternalScopeResolver, ExternalScopeValue};
use super::pointer_analysis::PointerAnalysis;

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

    let registry = &scene.registry;
    let is_function_type = |type_id: u32| matches!(registry.type_canonicalizer.get(type_id), Some(TypeData::Function { .. } | TypeData::Closure { .. }));
    let field_name = |field: &FieldRefData| {
        registry
            .field_sig_canonicalizer
            .get(field.field_sig_id.max(0) as usize)
            .map(|signature| signature.field_name.clone())
            .unwrap_or_else(|| format!("field{}", field.field_sig_id))
    };
    let is_collection_class = |class_name: &str| super::utils::is_collection_class(class_name);
    let class_name_of_type = |type_id: u32| match registry.type_canonicalizer.get(type_id) {
        Some(TypeData::Class { class_sig_id, .. }) if class_sig_id >= 0 => registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name),
        _ => None,
    };
    let local_aliases = build_local_aliases(scene);
    let adapter = IrAdapter {
        arena: &scene.ir_arena,
        is_function_type: &is_function_type,
        field_name: &field_name,
        is_collection_class: &is_collection_class,
        class_name_of_type: &class_name_of_type,
        local_aliases: Some(&local_aliases),
    };

    let stmts_for = |func: u32| {
        let mut stmts = method_func_stmts(scene, &adapter, func);
        if stmts.is_empty() {
            for call_site in cg.get_call_sites_of(func as i32) {
                stmts.push(FuncStmt::Invoke { stmt: call_site.stmt });
            }
        }
        stmts
    };
    let returns_for = |func: u32| method_return_values(scene, &adapter, func);
    let is_static = |func: u32| scene.get_method(func).map(|method| method.is_static()).unwrap_or(false);
    let params_for = |func: u32| method_param_values(scene, &adapter, func);

    let mut builder = PagBuilder::new(Pag::new(config.pts_collection_type), config.analysis_scale);
    builder.set_container_classes(container_class_map(scene, &adapter));
    builder.set_function_method_ids(build_function_method_ids(scene));
    let mut selector = build_selector(config);
    builder.set_plugin_selector(build_selector(config));
    builder.build_for_entries(&[func_id], &stmts_for, cg, selector.as_mut(), &is_static, &returns_for);

    let _ = params_for;
    let pag = builder.take_pag();
    let mut analysis = PointerAnalysis::new(pag);
    analysis.set_export_variable_map(builder.export_variable_map_snapshot());
    analysis.solve_with_retrigger(&builder.take_retrigger_nodes());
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
    let registry = &scene.registry;
    let is_function_type = |type_id: u32| matches!(registry.type_canonicalizer.get(type_id), Some(TypeData::Function { .. } | TypeData::Closure { .. }));
    let field_name = |field: &FieldRefData| {
        registry
            .field_sig_canonicalizer
            .get(field.field_sig_id.max(0) as usize)
            .map(|signature| signature.field_name.clone())
            .unwrap_or_else(|| format!("field{}", field.field_sig_id))
    };
    let is_collection_class = |class_name: &str| super::utils::is_collection_class(class_name);
    let class_name_of_type = |type_id: u32| match registry.type_canonicalizer.get(type_id) {
        Some(TypeData::Class { class_sig_id, .. }) if class_sig_id >= 0 => registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name),
        _ => None,
    };
    let local_aliases = build_local_aliases(scene);
    let adapter = IrAdapter {
        arena: &scene.ir_arena,
        is_function_type: &is_function_type,
        field_name: &field_name,
        is_collection_class: &is_collection_class,
        class_name_of_type: &class_name_of_type,
        local_aliases: Some(&local_aliases),
    };
    let stmts_for = |func: u32| {
        let mut stmts = method_func_stmts(scene, &adapter, func);
        if stmts.is_empty() {
            for call_site in cg.get_call_sites_of(func as i32) {
                stmts.push(FuncStmt::Invoke { stmt: call_site.stmt });
            }
        }
        stmts
    };
    let returns_for = |func: u32| method_return_values(scene, &adapter, func);
    let is_static = |func: u32| scene.get_method(func).map(|method| method.is_static()).unwrap_or(false);
    let calls_for = |site: &CallSiteKey| -> Option<(StaticCallSite, CalleeInfo)> {
        if site.callee < 0 {
            return None;
        }
        let func_id = site.callee as u32;
        let node = cg.get_node(site.callee);
        let is_sdk = node.map(|node| node.is_sdk).unwrap_or(true);
        let has_cfg = !is_sdk && scene.get_method(func_id).is_some();
        let (params, returns, statements) = if has_cfg {
            (
                method_param_values(scene, &adapter, func_id),
                method_return_values_with_stmts(scene, &adapter, func_id),
                method_func_stmts(scene, &adapter, func_id),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        let args: Vec<CallArg> = adapter
            .invoke_args(site.stmt)
            .into_iter()
            .map(|id| {
                adapter.call_arg(id).unwrap_or(CallArg {
                    value: PagValue::Constant { value_id: id, text: String::new() },
                    kind: crate::graph::pta::pag::PagNodeKind::LocalVar,
                    is_constant: false,
                    is_expression: true,
                })
            })
            .collect();
        let left = adapter.assign_left(site.stmt);
        let signature = cg.signature_of(site.callee).unwrap_or_default();
        let method_type = super::utils::get_built_in_api_type(signature);
        let foreach = if method_type == super::utils::BuiltApiType::Foreach {
            build_foreach_info(scene, &adapter, signature, &adapter.invoke_args(site.stmt))
        } else {
            None
        };
        Some((
            StaticCallSite {
                args,
                base: instance_base(scene, site.stmt, &adapter),
                this_ref: callee_this_ref(scene, &adapter, func_id),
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
                is_static: is_static(func_id),
            },
        ))
    };

    let mut builder = PagBuilder::new(Pag::new(config.pts_collection_type), config.analysis_scale);
    builder.set_container_classes(container_class_map(scene, &adapter));
    builder.set_function_method_ids(build_function_method_ids(scene));
    let mut selector = build_selector(config);
    builder.set_plugin_selector(build_selector(config));
    let closure_lookup = build_closure_lookup(scene);
    let closures = |value: &PagValue| -> Vec<u32> { value.value_id().and_then(|id| closure_lookup.get(&id).cloned()).unwrap_or_default() };
    let mut reach = ReachabilityContext {
        ctx: selector.as_mut(),
        queries: cg,
        calls_for: &calls_for,
        closures: Some(&closures),
    };
    builder.build_for_entries_with_calls(&entries, &stmts_for, &is_static, &returns_for, &mut reach);

    let resolver = GlueExternalResolver { scene };
    let src_func_of = |value: &PagValue| -> Option<u32> {
        let value_id = value.value_id()?;
        scene
            .get_all_methods()
            .into_iter()
            .find(|method| method.body.as_ref().map(|body| body.get_locals().values().any(|id| *id == value_id)).unwrap_or(false))
            .and_then(|method| method.get_method_sig_id())
    };
    let mut external_ctx = build_selector(config);
    for method in scene.get_all_methods() {
        let Some(sig_id) = method.get_method_sig_id() else {
            continue;
        };
        let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
            continue;
        };
        for stmt in scene.cfgs.get(cfg_id as usize).map(|cfg| cfg.get_stmts()).unwrap_or_default() {
            let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
                continue;
            };
            let Some(ValueData::Local(local)) = scene.ir_arena.values.get(*right as usize) else {
                continue;
            };
            if local.declaring_stmt.is_some() || local.name == "this" {
                continue;
            }
            let value = PagValue::Local {
                value_id: *right,
                name: local.name.clone(),
            };
            let external = ExternalScopeValue::Local {
                value,
                has_declaring_stmt: false,
                is_this: false,
                has_type: true,
            };
            builder.handle_value_from_external_scope(&external, sig_id, None, &resolver, &src_func_of, &|func| stmts_for(func), external_ctx.as_mut(), cg);
        }
    }
    let mut reach_again = ReachabilityContext {
        ctx: external_ctx.as_mut(),
        queries: cg,
        calls_for: &calls_for,
        closures: Some(&closures),
    };
    builder.handle_reachable_with(&mut reach_again);
    for func_id in builder.inter_func_pag_ids() {
        builder.add_edges_from_inter_func_pag(func_id, 0);
    }

    let mut plugins = super::plugins::default_plugin_manager();
    let mut dispatch_ctx = build_selector(config);
    let mut analysis = PointerAnalysis::new(builder.take_pag());
    analysis.set_alias_groups(build_alias_groups(scene));
    analysis.set_export_variable_map(builder.export_variable_map_snapshot());
    for _ in 0..8 {
        analysis.solve_with_retrigger(&builder.take_retrigger_nodes());
        let pending = builder.take_pending_plugin_calls();
        if pending.is_empty() {
            break;
        }
        let pag = analysis.take_pag();
        builder.set_pag(pag);
        let mut handled = false;
        for pending_call in pending {
            if std::env::var("PTA_DEBUG").is_ok() {
                let nodes = builder.pag().get_nodes_by_value(&pending_call.base);
                eprintln!(
                    "pending {:?} base={:?} cid={} args={:?}",
                    pending_call.method_type,
                    pending_call.base,
                    pending_call.caller_cid,
                    pending_call.call.args.iter().map(|a| (a.is_expression, a.is_constant, a.value.value_id())).collect::<Vec<_>>()
                );
                eprintln!(
                    "pending {:?} base={:?} cid={} nodes={:?}",
                    pending_call.method_type,
                    pending_call.base,
                    pending_call.caller_cid,
                    nodes.map(|m| m
                        .iter()
                        .map(|(cid, id)| (*cid, *id, builder.pag().get_node(*id).map(|n| n.get_point_to().iter_items()).unwrap_or_default()))
                        .collect::<Vec<_>>())
                );
            }
            let Some(by_cid) = builder.pag().get_nodes_by_value(&pending_call.base) else {
                continue;
            };
            let base_nodes: Vec<usize> = by_cid.values().copied().collect();
            for base_node in base_nodes {
                let points_to = builder.pag().get_node(base_node).map(|node| node.get_point_to().iter_items()).unwrap_or_default();
                let call_site = super::plugins::PluginCallSite {
                    callee_func_id: pending_call.callee_func_id,
                    call_stmt: pending_call.call.call_stmt,
                    base: Some(pending_call.base.clone()),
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
                let callee = super::plugins::PluginCallee {
                    func_id: pending_call.callee_func_id,
                    is_sdk: pending_call.callee_is_sdk,
                    is_static: false,
                    namespace: None,
                };
                for target in points_to {
                    let result = plugins.process_call_site(&mut builder, &call_site, &callee, pending_call.caller_cid, target as usize);
                    handled |= result.handled;
                }
            }
        }
        let dispatched = run_pointer_invoke_dispatch(&mut builder, scene, &adapter, cg, dispatch_ctx.as_mut(), cg);
        if handled || dispatched {
            let mut reach_dynamic = ReachabilityContext {
                ctx: dispatch_ctx.as_mut(),
                queries: cg,
                calls_for: &calls_for,
                closures: Some(&closures),
            };
            builder.handle_reachable_with(&mut reach_dynamic);
        }
        if !handled && !dispatched {
            analysis = PointerAnalysis::new(builder.take_pag());
            analysis.seed_from_existing_pts();
            analysis.set_export_variable_map(builder.export_variable_map_snapshot());
            break;
        }
        analysis = PointerAnalysis::new(builder.take_pag());
        analysis.seed_from_existing_pts();
        analysis.set_export_variable_map(builder.export_variable_map_snapshot());
    }
    Some(WholeProjectAnalysis { analysis, entries })
}

fn callee_this_ref(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Option<PagValue> {
    let method = scene.get_method(func_id)?;
    let cfg_id = method.body.as_ref().and_then(|body| body.get_cfg())?;
    for stmt in scene.cfgs.get(cfg_id as usize).map(|cfg| cfg.get_stmts()).unwrap_or_default() {
        let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        if matches!(scene.ir_arena.values.get(*right as usize), Some(ValueData::ThisRef { .. })) {
            return adapter.pag_value(*right);
        }
    }
    None
}

fn instance_base(scene: &Scene, stmt: u32, adapter: &IrAdapter<'_>) -> Option<PagValue> {
    let invoke = match scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind)? {
        StmtKind::Assign { right, .. } => *right,
        StmtKind::Invoke { invoke_expr } => *invoke_expr,
        _ => return None,
    };
    match scene.ir_arena.values.get(invoke as usize) {
        Some(ValueData::InstanceInvokeExpr { base, .. }) => adapter.pag_value(*base),
        _ => None,
    }
}

struct GlueExternalResolver<'a> {
    scene: &'a Scene,
}

fn local_name(value: &PagValue) -> Option<String> {
    match value {
        PagValue::Local { name, .. } if name != "this" => Some(name.clone()),
        _ => None,
    }
}

fn default_local_in(scene: &Scene, file_id: i32, name: &str) -> Option<PagValue> {
    let file = scene.get_file(file_id)?;
    let default_class = scene.get_class(file.default_class_id)?;
    for method in default_class.get_methods(&scene.registry, false) {
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        if !method.get_name(&scene.registry).contains("%dflt") {
            continue;
        }
        if let Some(local_id) = body.get_locals().get(name).copied() {
            return Some(PagValue::Local {
                value_id: local_id,
                name: name.to_string(),
            });
        }
    }
    None
}

fn single_default_local(scene: &Scene, file_id: i32) -> Option<PagValue> {
    let file = scene.get_file(file_id)?;
    let default_class = scene.get_class(file.default_class_id)?;
    for method in default_class.get_methods(&scene.registry, false) {
        if !method.get_name(&scene.registry).contains("%dflt") {
            continue;
        }
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let candidates: Vec<&String> = body.get_locals().keys().filter(|name| name.as_str() != "this" && !name.starts_with('%')).collect();
        if candidates.len() == 1 {
            let name = candidates[0].clone();
            let local_id = *body.get_locals().get(&name)?;
            return Some(PagValue::Local { value_id: local_id, name });
        }
    }
    None
}

fn resolve_import_file(scene: &Scene, from: &str) -> Option<crate::model::ark_file::ArkFile> {
    let stem = from.strip_prefix("./").unwrap_or(from);
    let stem = stem.trim_end_matches(".ts").trim_end_matches(".ets");
    let candidates = [format!("/{stem}.ts"), format!("/{stem}.ets"), format!("/{stem}/index.ts")];
    scene
        .get_files()
        .into_iter()
        .find(|file| candidates.iter().any(|candidate| file.absolute_file_path.ends_with(candidate)))
}

impl ExternalScopeResolver for GlueExternalResolver<'_> {
    fn default_method_source(&self, value: &PagValue, func_id: u32) -> Option<PagValue> {
        let name = local_name(value)?;
        let method = self.scene.get_method(func_id)?;
        let class = self.scene.get_class(method.get_declaring_class_id())?;
        let file = self.scene.get_file(class.get_declaring_file_id())?;
        default_local_in(self.scene, file.file_sig_id, &name)
    }

    fn export_source(&self, value: &PagValue, func_id: u32) -> Option<PagValue> {
        let name = local_name(value)?;
        let method = self.scene.get_method(func_id)?;
        let class = self.scene.get_class(method.get_declaring_class_id())?;
        let file = self.scene.get_file(class.get_declaring_file_id())?;
        let import = file.import_infos.get(&name)?;
        if let Some(export) = import.lazy_export_info.as_ref() {
            if let Some(crate::model::ark_export::ExportRef::Local(exported_name)) = export.ark_export.as_ref() {
                return default_local_in(self.scene, export.declaring_file_id, exported_name);
            }
        }
        let target = resolve_import_file(self.scene, import.import_from.as_deref()?)?;
        if let Some(local) = default_local_in(self.scene, target.file_sig_id, &import.get_origin_name()) {
            return Some(local);
        }
        for export in target.export_infos.values() {
            if export.export_clause_name == "default" || export.export_clause_name == import.get_origin_name() {
                if let Some(local) = default_local_in(self.scene, target.file_sig_id, &export.get_origin_name()) {
                    return Some(local);
                }
            }
        }
        if let Some(local) = single_default_local(self.scene, target.file_sig_id) {
            return Some(local);
        }
        default_local_in(self.scene, target.file_sig_id, &name)
    }
}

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

pub struct FunctionNodeResolver;

impl super::pag_builder::CalleeResolver for FunctionNodeResolver {
    fn method_of_function_node(&self, node: &super::pag::PagNode) -> Option<u32> {
        match &node.data {
            super::pag::PagNodeData::Func(func) => func.method_sig_id.filter(|id| *id >= 0).map(|id| id as u32),
            _ => None,
        }
    }

    fn class_of_new_value(&self, _value: &PagValue) -> Option<i32> {
        None
    }

    fn method_in_class_hierarchy(&self, _class_id: i32, _method_name: &str) -> Option<u32> {
        None
    }

    fn method_of_signature(&self, _signature: u32) -> Option<u32> {
        None
    }

    fn function_typed_arg_methods(&self, _call_site: &super::pag::DynCallSiteKey) -> Vec<u32> {
        Vec::new()
    }
}

struct GlueCalleeProvider<'a> {
    scene: &'a Scene,
    adapter: &'a IrAdapter<'a>,
}

impl super::pag_builder::StaticCalleeProvider for GlueCalleeProvider<'_> {
    fn callee_info(&self, func_id: u32) -> Option<CalleeInfo> {
        let method = self.scene.get_method(func_id)?;
        Some(CalleeInfo {
            func_id,
            has_cfg: method.body.as_ref().and_then(|body| body.get_cfg()).is_some(),
            is_sdk: false,
            params: method_param_values(self.scene, self.adapter, func_id),
            returns: method_return_values_with_stmts(self.scene, self.adapter, func_id),
            statements: method_func_stmts(self.scene, self.adapter, func_id),
            return_is_class_type: false,
            is_static: method.is_static(),
        })
    }
}

struct RecordingSink {
    edges: Vec<(i32, u32, u32)>,
}

impl super::pag_builder::DynamicCallSink for RecordingSink {
    fn add_call_edge(&mut self, caller_id: i32, callee_id: u32, stmt: u32) {
        self.edges.push((caller_id, callee_id, stmt));
    }

    fn detect_reachable(&self, _from: u32, _to: i32) -> bool {
        false
    }
}

fn run_pointer_invoke_dispatch(
    builder: &mut PagBuilder,
    scene: &Scene,
    adapter: &IrAdapter<'_>,
    cg: &CallGraph,
    selector: &mut dyn ContextSelection,
    queries: &dyn super::pag_builder::CallGraphQueries,
) -> bool {
    let resolver = FunctionNodeResolver;
    let provider = GlueCalleeProvider { scene, adapter };
    let mut sink = RecordingSink { edges: Vec::new() };
    let mut changed = false;
    for method in scene.get_all_methods() {
        let Some(func_id) = method.get_method_sig_id() else {
            continue;
        };
        let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
            continue;
        };
        for stmt in scene.cfgs.get(cfg_id as usize).map(|cfg| cfg.get_stmts()).unwrap_or_default() {
            let invoke_expr = match scene.ir_arena.stmts.get(stmt as usize).map(|s| &s.kind) {
                Some(StmtKind::Invoke { invoke_expr }) => *invoke_expr,
                Some(StmtKind::Assign { right, .. }) => *right,
                _ => continue,
            };
            let (ptr, invoke, function_meta) = match scene.ir_arena.values.get(invoke_expr as usize) {
                Some(ValueData::PtrInvokeExpr { ptr, invoke }) => (*ptr, invoke, None),
                Some(ValueData::InstanceInvokeExpr { base, invoke }) => {
                    let callee_sig = cg.signature_of(invoke.method_sig_id).unwrap_or_default();
                    let meta = match super::utils::get_built_in_api_type(callee_sig) {
                        super::utils::BuiltApiType::FunctionCall => Some((true, 1usize)),
                        super::utils::BuiltApiType::FunctionApply => Some((false, 0usize)),
                        super::utils::BuiltApiType::FunctionBind => Some((false, usize::MAX)),
                        _ => None,
                    };
                    match meta {
                        Some(meta) => (*base, invoke, Some(meta)),
                        None => continue,
                    }
                }
                _ => continue,
            };
            let Some(ptr_value) = adapter.pag_value(ptr) else {
                continue;
            };
            let Some(nodes) = builder.pag().get_nodes_by_value(&ptr_value) else {
                continue;
            };
            let base_nodes: Vec<usize> = nodes.values().copied().collect();
            for base_node in base_nodes {
                let points_to = builder.pag().get_node(base_node).map(|node| node.get_point_to().iter_items()).unwrap_or_default();
                for target in points_to {
                    if let Some((is_call, offset)) = function_meta {
                        let Some(callee_node) = builder.pag().get_node(target as usize) else {
                            continue;
                        };
                        let Some(callee_id) = FunctionNodeResolver.method_of_function_node(callee_node) else {
                            continue;
                        };
                        let Some(callee_info) = provider.callee_info(callee_id) else {
                            continue;
                        };
                        if let Some(callee_cid) = Some(0) {
                            let call = StaticCallSite {
                                args: invoke
                                    .args
                                    .iter()
                                    .map(|id| {
                                        adapter.call_arg(*id).unwrap_or(CallArg {
                                            value: PagValue::Constant { value_id: *id, text: String::new() },
                                            kind: crate::graph::pta::pag::PagNodeKind::LocalVar,
                                            is_constant: false,
                                            is_expression: true,
                                        })
                                    })
                                    .collect(),
                                base: Some(ptr_value.clone()),
                                this_ref: None,
                                foreach: None,
                                call_stmt: stmt,
                                call_stmt_left: adapter.assign_left(stmt),
                                bind: None,
                            };
                            let real_offset = if offset == usize::MAX { 0 } else { offset };
                            let before = builder.pag().node_count();
                            let created = builder.add_call_param_pag_edge(&callee_info.params, &call.args, 0, callee_cid, real_offset, stmt);
                            if builder.pag().node_count() != before || !created.is_empty() {
                                changed = true;
                            }
                            if offset == usize::MAX {
                                if let Some(node) = builder.pag_mut().get_or_clone_pag_func_node(target as usize) {
                                    if let Some((left, left_kind)) = &call.call_stmt_left {
                                        let dst = builder.node_for_value(0, *left_kind, left.clone(), Some(stmt));
                                        builder.pag_mut().add_edge(node, dst, super::pag::PagEdgeKind::Copy, Some(stmt));
                                    }
                                    if let Some(node_ref) = builder.pag_mut().get_node_mut(node) {
                                        if let super::pag::PagNodeData::Func(func) = &mut node_ref.data {
                                            func.args_offset = 1;
                                            func.origin_cid = Some(0);
                                        }
                                    }
                                    changed = true;
                                }
                            }
                        }
                        let _ = is_call;
                        continue;
                    }
                    let key = super::pag::DynCallSiteKey { caller: func_id as i32, stmt };
                    let input = super::pag_builder::DynamicCallInput {
                        key,
                        caller_func_id: func_id as i32,
                        caller_cid: 0,
                        base_pt: target as usize,
                        method_name: invoke.method_name.clone().unwrap_or_default(),
                        invoke_signature: invoke.method_sig_id.max(0) as u32,
                        call: StaticCallSite {
                            args: invoke
                                .args
                                .iter()
                                .map(|id| {
                                    adapter.call_arg(*id).unwrap_or(CallArg {
                                        value: PagValue::Constant { value_id: *id, text: String::new() },
                                        kind: crate::graph::pta::pag::PagNodeKind::LocalVar,
                                        is_constant: false,
                                        is_expression: true,
                                    })
                                })
                                .collect(),
                            base: Some(ptr_value.clone()),
                            this_ref: None,
                            foreach: None,
                            call_stmt: stmt,
                            call_stmt_left: adapter.assign_left(stmt),
                            bind: None,
                        },
                        this_base: None,
                        this_fallback: None,
                        this_ref: None,
                    };
                    let before = builder.pag().node_count();
                    let created = builder.add_dynamic_call_edge(&input, &resolver, &mut sink, &provider, selector, queries, None);
                    if builder.pag().node_count() != before || !created.is_empty() {
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

fn build_function_method_ids(scene: &Scene) -> std::collections::HashMap<u32, u32> {
    let mut ids = std::collections::HashMap::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::Local(local) = value else {
            continue;
        };
        let Some(type_data) = scene.registry.type_canonicalizer.get(local.type_id) else {
            continue;
        };
        let method_sig_id = match type_data {
            TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } => method_sig_id,
            _ => continue,
        };
        if method_sig_id >= 0 {
            ids.insert(index as u32, method_sig_id as u32);
        }
    }
    ids
}

fn build_foreach_info(scene: &Scene, adapter: &IrAdapter<'_>, signature: &str, arg_ids: &[u32]) -> Option<super::plugins::ForeachInfo> {
    let class_part = signature.split(": ").nth(1).unwrap_or(signature);
    let container_class = class_part.split(['.', ' ', '(']).next()?.trim().to_string();
    let callback_id = arg_ids.iter().copied().find(|id| {
        let Some(ValueData::Local(local)) = scene.ir_arena.values.get(*id as usize) else {
            return false;
        };
        matches!(scene.registry.type_canonicalizer.get(local.type_id), Some(TypeData::Function { .. } | TypeData::Closure { .. }))
    })?;
    let ValueData::Local(callback_local) = scene.ir_arena.values.get(callback_id as usize)? else {
        return None;
    };
    let callback_sig = match scene.registry.type_canonicalizer.get(callback_local.type_id)? {
        TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } => method_sig_id,
        _ => return None,
    };
    if callback_sig < 0 {
        return None;
    }
    let callback_func_id = callback_sig as u32;
    let params = method_param_values(scene, adapter, callback_func_id);
    let first_param_is_lexical_env = first_param_is_lexical_env(scene, callback_func_id);
    Some(super::plugins::ForeachInfo {
        callback_func_id,
        container_class,
        callback_params: params,
        first_param_is_lexical_env,
    })
}

fn first_param_is_lexical_env(scene: &Scene, func_id: u32) -> bool {
    let Some(method) = scene.get_method(func_id) else {
        return false;
    };
    let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
        return false;
    };
    for stmt in scene.cfgs.get(cfg_id as usize).map(|cfg| cfg.get_stmts()).unwrap_or_default() {
        let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        let Some(ValueData::ParameterRef { index, param_type_id }) = scene.ir_arena.values.get(*right as usize) else {
            continue;
        };
        if *index == 0 {
            return matches!(scene.registry.type_canonicalizer.get(*param_type_id), Some(TypeData::LexicalEnv { .. }));
        }
    }
    false
}

fn build_closure_lookup(scene: &Scene) -> std::collections::HashMap<u32, Vec<u32>> {
    let mut lookup: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let ValueData::ClosureFieldRef { base, field_name, .. } = value else {
            continue;
        };
        let Some(ValueData::Local(local)) = scene.ir_arena.values.get(*base as usize) else {
            continue;
        };
        let Some(TypeData::LexicalEnv { closures, .. }) = scene.registry.type_canonicalizer.get(local.type_id) else {
            continue;
        };
        for (name, captured) in closures {
            if name.as_str() == field_name.as_str() {
                lookup.entry(index as u32).or_default().push(captured);
            }
        }
    }
    lookup
}

fn build_local_aliases(scene: &Scene) -> std::collections::HashMap<u32, u32> {
    let mut aliases = std::collections::HashMap::new();
    for file in scene.get_files() {
        for (name, import) in file.import_infos.iter() {
            let Some(from) = import.import_from.as_deref() else {
                continue;
            };
            let Some(target_file) = resolve_import_file(scene, from) else {
                continue;
            };
            let target = single_default_local(scene, target_file.file_sig_id)
                .or_else(|| default_local_in(scene, target_file.file_sig_id, &import.get_origin_name()))
                .or_else(|| default_local_in(scene, target_file.file_sig_id, name));
            let Some(target) = target else {
                continue;
            };
            for method in scene.get_all_methods() {
                let Some(class) = scene.get_class(method.get_declaring_class_id()) else {
                    continue;
                };
                if class.get_declaring_file_id() != file.file_sig_id {
                    continue;
                }
                let Some(body) = method.body.as_ref() else {
                    continue;
                };
                let Some(cfg_id) = body.get_cfg() else {
                    continue;
                };
                for stmt in scene.cfgs.get(cfg_id as usize).map(|cfg| cfg.get_stmts()).unwrap_or_default() {
                    let ids: Vec<u32> = match &scene.ir_arena.stmts[stmt as usize].kind {
                        StmtKind::Assign { left, right } => vec![*left, *right],
                        StmtKind::Return { op } => vec![*op],
                        StmtKind::Throw { op } => vec![*op],
                        StmtKind::If { condition_expr } => vec![*condition_expr],
                        StmtKind::Invoke { invoke_expr } => vec![*invoke_expr],
                        _ => Vec::new(),
                    };
                    for id in ids {
                        if let Some(ValueData::Local(local)) = scene.ir_arena.values.get(id as usize) {
                            if local.name == *name {
                                aliases.insert(id, target.value_id().unwrap_or(id));
                            }
                        }
                    }
                }
            }
        }
    }
    aliases
}

fn container_class_map(scene: &Scene, adapter: &IrAdapter<'_>) -> std::collections::HashMap<u32, String> {
    let mut classes = std::collections::HashMap::new();
    for value_id in 0..scene.ir_arena.values.len() as u32 {
        if let Some(class_name) = adapter.container_class(value_id) {
            classes.insert(value_id, class_name);
        }
    }
    classes
}

fn build_selector(config: &PointerAnalysisConfig) -> Box<dyn ContextSelection> {
    match config.context_type {
        ContextType::CallSite => Box::new(KCallSiteContextSelector::new(config.k_limit)),
        ContextType::Obj => Box::new(KObjContextSelector::new(config.k_limit)),
        ContextType::Func => Box::new(KFuncContextSelector::new(config.k_limit)),
    }
}

fn method_cfg_stmts(scene: &Scene, func_id: u32) -> Vec<u32> {
    let Some(method) = scene.get_method(func_id) else {
        return Vec::new();
    };
    let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
        return Vec::new();
    };
    scene.cfgs.get(cfg_id as usize).map(|cfg| cfg.get_stmts()).unwrap_or_default()
}

pub fn method_func_stmts(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<FuncStmt> {
    let mut stmts = Vec::new();
    for stmt in method_cfg_stmts(scene, func_id) {
        match scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) {
            Some(StmtKind::Assign { right, .. }) => {
                if let Some(info) = adapter.assign_stmt_info(stmt) {
                    stmts.push(FuncStmt::Assign(info));
                } else if matches!(
                    scene.ir_arena.values.get(*right as usize),
                    Some(ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. })
                ) {
                    stmts.push(FuncStmt::Invoke { stmt });
                }
            }
            Some(StmtKind::Invoke { .. }) => stmts.push(FuncStmt::Invoke { stmt }),
            _ => {}
        }
    }
    stmts
}

pub fn method_param_values(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<PagValue> {
    let mut params: Vec<(u32, PagValue)> = Vec::new();
    for stmt in method_cfg_stmts(scene, func_id) {
        let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        if let Some(ValueData::ParameterRef { index, .. }) = scene.ir_arena.values.get(*right as usize) {
            if let Some(value) = adapter.pag_value(*right) {
                params.push((*index, value));
            }
        }
    }
    params.sort_by_key(|(index, _)| *index);
    params.into_iter().map(|(_, value)| value).collect()
}

pub fn method_return_values(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<PagValue> {
    method_return_values_with_stmts(scene, adapter, func_id).into_iter().map(|ret| ret.value).collect()
}

pub fn method_return_values_with_stmts(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Vec<ReturnValue> {
    let mut returns = Vec::new();
    for stmt in method_cfg_stmts(scene, func_id) {
        let Some(StmtKind::Return { op }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        let (Some(value), Some(kind)) = (adapter.pag_value(*op), adapter.node_kind(*op)) else {
            continue;
        };
        returns.push(ReturnValue {
            value,
            kind,
            stmt,
            is_constant: matches!(scene.ir_arena.values.get(*op as usize), Some(ValueData::Constant(_))),
            is_expression: false,
        });
    }
    returns
}
