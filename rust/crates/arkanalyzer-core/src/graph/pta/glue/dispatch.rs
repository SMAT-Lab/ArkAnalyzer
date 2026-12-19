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

use super::analysis::resolve_method_id;
use super::functions::cfg_stmt_ids;
use super::resolver::FunctionNodeResolver;
use super::resolver::GlueCalleeProvider;
use super::resolver::function_invoke_kind;
use super::resolver::invoke_call_args;
use super::resolver::transfer_apply_args;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::graph::call_graph::CallGraph;
use crate::graph::pta::config::ContextType;
use crate::graph::pta::config::PointerAnalysisConfig;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::context::KCallSiteContextSelector;
use crate::graph::pta::context::KFuncContextSelector;
use crate::graph::pta::context::KObjContextSelector;
use crate::graph::pta::ir_adapter::IrAdapter;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag_builder::CallArg;
use crate::graph::pta::pag_builder::CalleeResolver;
use crate::graph::pta::pag_builder::ContextSelection;
use crate::graph::pta::pag_builder::PagBuilder;
use crate::graph::pta::pag_builder::StaticCallSite;
use crate::graph::pta::pag_builder::StaticCalleeProvider;
use crate::graph::pta::plugins::FunctionInfo;
use crate::graph::pta::plugins::FunctionMethodKind;
use crate::graph::pta::plugins::PluginCallSite;
use crate::graph::pta::plugins::PluginCallee;
use crate::scene::Scene;

pub(super) fn callee_this_ref(scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32) -> Option<PagValue> {
    let method = scene.get_method(func_id)?;
    let cfg_id = method.body.as_ref().and_then(|body| body.get_cfg())?;
    for stmt in scene.cfgs.get(cfg_id as usize).map(cfg_stmt_ids).unwrap_or_default() {
        let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        if matches!(scene.ir_arena.values.get(right.get() as usize), Some(ValueData::ThisRef { .. })) {
            return adapter.pag_value(*right);
        }
    }
    None
}

pub(super) fn instance_base(scene: &Scene, stmt: u32, adapter: &IrAdapter<'_>) -> Option<PagValue> {
    let invoke = match scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind)? {
        StmtKind::Assign { right, .. } => *right,
        StmtKind::Invoke { invoke_expr } => *invoke_expr,
        _ => return None,
    };
    match scene.ir_arena.values.get(invoke.get() as usize) {
        Some(ValueData::InstanceInvokeExpr { base, .. }) => adapter.pag_value(*base),
        _ => None,
    }
}

pub(super) fn run_function_invoke_dispatch(
    builder: &mut PagBuilder,
    plugins: &mut crate::graph::pta::plugins::PluginManager,
    scene: &Scene,
    adapter: &IrAdapter<'_>,
    cg: &CallGraph,
    ctx: &mut dyn ContextSelection,
) -> bool {
    let methods = scene.get_all_methods();
    let mut context = FunctionDispatchContext {
        builder,
        plugins,
        scene,
        adapter,
        cg,
        ctx,
        changed: false,
    };
    for method in methods {
        let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
            continue;
        };
        for stmt in scene.cfgs.get(cfg_id as usize).map(cfg_stmt_ids).unwrap_or_default() {
            process_function_invoke_stmt(&mut context, stmt);
        }
    }
    context.changed
}

struct FunctionDispatchContext<'a, 'b> {
    builder: &'a mut PagBuilder,
    plugins: &'a mut crate::graph::pta::plugins::PluginManager,
    scene: &'a Scene,
    adapter: &'a IrAdapter<'b>,
    cg: &'a CallGraph,
    ctx: &'a mut dyn ContextSelection,
    changed: bool,
}

struct FunctionInvokeState<'a> {
    stmt: u32,
    invoke: &'a crate::base::ir::InvokeExprData,
    function_meta: Option<(FunctionMethodKind, crate::graph::pta::BuiltApiType)>,
    args: Vec<CallArg>,
    arg_values: Vec<PagValue>,
    call_left: Option<(PagValue, PagNodeKind)>,
    base_value: PagValue,
}

fn process_function_invoke_stmt(context: &mut FunctionDispatchContext<'_, '_>, stmt: u32) {
    let invoke_expr = match context.scene.ir_arena.stmts.get(stmt as usize).map(|s| &s.kind) {
        Some(StmtKind::Invoke { invoke_expr }) => *invoke_expr,
        Some(StmtKind::Assign { right, .. }) => *right,
        _ => return,
    };
    let (base, invoke, function_meta) = match context.scene.ir_arena.values.get(invoke_expr.get() as usize) {
        Some(ValueData::InstanceInvokeExpr { base, invoke }) => {
            let Some(callee_sig) = context.cg.signature_of(invoke.method_sig_id.max(0)) else {
                return;
            };
            let method_type = crate::graph::pta::utils::get_built_in_api_type(callee_sig);
            let Some(kind) = function_invoke_kind(method_type) else {
                return;
            };
            (*base, invoke, Some((kind, method_type)))
        }
        Some(ValueData::PtrInvokeExpr { ptr, invoke }) => (*ptr, invoke, None),
        _ => return,
    };
    let Some(base_value) = context.adapter.pag_value(base) else {
        return;
    };
    let Some(by_cid) = context.builder.pag().get_nodes_by_value(&base_value) else {
        return;
    };
    let base_nodes: Vec<(ContextId, usize)> = by_cid.iter().map(|(cid, node)| (*cid, *node)).collect();
    let args = invoke_call_args(context.adapter, invoke);
    let arg_values: Vec<PagValue> = args.iter().map(|arg| arg.value.clone()).collect();
    let call_left = context.adapter.assign_left(stmt.into());
    let state = FunctionInvokeState {
        stmt,
        invoke,
        function_meta,
        args,
        arg_values,
        call_left,
        base_value,
    };
    for (caller_cid, base_node) in base_nodes {
        let points_to = context.builder.pag().get_node(base_node).map(|node| node.get_point_to().iter_items()).unwrap_or_default();
        for target in points_to {
            process_function_invoke_target(context, &state, caller_cid, target);
        }
    }
}

fn process_function_invoke_target(context: &mut FunctionDispatchContext<'_, '_>, state: &FunctionInvokeState<'_>, caller_cid: ContextId, target: i32) {
    let Some(callee_node) = context.builder.pag().get_node(target as usize).cloned() else {
        return;
    };
    let Some(callee_id) = FunctionNodeResolver.method_of_function_node(&callee_node) else {
        return;
    };
    let callee_id = resolve_method_id(context.scene, callee_id).unwrap_or(callee_id);
    let provider = GlueCalleeProvider {
        scene: context.scene,
        adapter: context.adapter,
    };
    let Some(callee_info) = provider.callee_info(callee_id) else {
        return;
    };
    let Some((kind, _)) = state.function_meta else {
        process_origin_bound_function_target(context, state, caller_cid, &callee_info, &callee_node);
        return;
    };
    process_function_method_target(context, state, caller_cid, target, callee_id, &callee_info, kind);
}

fn process_origin_bound_function_target(
    context: &mut FunctionDispatchContext<'_, '_>,
    state: &FunctionInvokeState<'_>,
    caller_cid: ContextId,
    callee_info: &crate::graph::pta::CalleeInfo,
    callee_node: &crate::graph::pta::pag::PagNode,
) {
    let crate::graph::pta::pag::PagNodeData::Func(func) = &callee_node.data else {
        return;
    };
    let Some(origin_stmt) = func.origin_call_site else {
        return;
    };
    let offset = func.args_offset;
    if offset == 0 {
        return;
    }
    let origin_args: Vec<CallArg> = context
        .adapter
        .invoke_args((origin_stmt as u32).into())
        .into_iter()
        .filter_map(|id| context.adapter.call_arg(id))
        .collect();
    let call = StaticCallSite {
        args: origin_args.clone(),
        base: None,
        this_ref: None,
        foreach: None,
        call_stmt: state.stmt,
        call_stmt_left: state.call_left.clone(),
        bind: Some(crate::graph::pta::pag_builder::BindOverride {
            args: origin_args,
            offset,
            origin_cid: func.origin_cid.unwrap_or(caller_cid),
        }),
    };
    let before_nodes = context.builder.pag().node_count();
    let before_edges = context.builder.pag().edges().len();
    let before_worklist = context.builder.worklist().len();
    context.builder.add_static_pag_call_edge(callee_info, &call, caller_cid, None, context.ctx, context.cg);
    if context.builder.pag().node_count() != before_nodes || context.builder.pag().edges().len() != before_edges || context.builder.worklist().len() != before_worklist {
        context.changed = true;
    }
}

fn process_function_method_target(
    context: &mut FunctionDispatchContext<'_, '_>,
    state: &FunctionInvokeState<'_>,
    caller_cid: ContextId,
    target: i32,
    callee_id: u32,
    callee_info: &crate::graph::pta::CalleeInfo,
    kind: FunctionMethodKind,
) {
    let (_, method_type) = state.function_meta.expect("function method metadata");
    let apply_args = if kind == FunctionMethodKind::Apply {
        transfer_apply_args(context.scene, context.adapter, context.scene.ir_arena.invoke_args_of(state.invoke).get(1).copied())
    } else {
        Vec::new()
    };
    let first_arg = state.args.first();
    let this_arg = match first_arg {
        Some(CallArg {
            value: value @ PagValue::Local { .. },
            ..
        }) => Some(value.clone()),
        _ => None,
    };
    let this_is_null = matches!(first_arg.map(|arg| &arg.value), Some(PagValue::Constant { text, .. }) if text == "null");
    let bind_left = if kind == FunctionMethodKind::Bind { state.call_left.clone() } else { None };
    let bind_this_pt = if kind == FunctionMethodKind::Bind {
        match first_arg.map(|arg| &arg.value) {
            Some(value @ PagValue::Local { .. }) => {
                let node = context.builder.pag_mut().get_or_new_node(caller_cid, PagNodeKind::LocalVar, value.clone(), Some(state.stmt));
                context
                    .builder
                    .pag()
                    .get_node(node)
                    .and_then(|node| node.get_point_to().iter_items().last().copied())
                    .map(|pt| pt as usize)
            }
            _ => None,
        }
    } else {
        None
    };
    let info = FunctionInfo {
        kind,
        params: callee_info.params.clone(),
        args: state.args.clone(),
        apply_args,
        this_arg,
        this_is_null,
        bind_left,
        bind_this_pt,
        this_ref: callee_this_ref(context.scene, context.adapter, callee_id),
    };
    let call_site = PluginCallSite {
        callee_func_id: callee_id,
        call_stmt: state.stmt,
        base: Some(state.base_value.clone()),
        args: state.arg_values.clone(),
        left: state.call_left.clone(),
        method_type,
        foreach: None,
        sdk: None,
        function: Some(info),
        storage: None,
        taskpool: None,
        worker: None,
    };
    let callee = PluginCallee {
        func_id: callee_id,
        is_sdk: false,
        is_static: callee_info.is_static,
        namespace: None,
    };
    let before_nodes = context.builder.pag().node_count();
    let before_edges = context.builder.pag().edges().len();
    let before_worklist = context.builder.worklist().len();
    let _ = context.plugins.process_call_site(context.builder, &call_site, &callee, caller_cid, target as usize);
    if context.builder.pag().node_count() != before_nodes || context.builder.pag().edges().len() != before_edges || context.builder.worklist().len() != before_worklist {
        context.changed = true;
    }
}

pub(super) struct SharedSelector(std::rc::Rc<std::cell::RefCell<Box<dyn ContextSelection>>>);

pub(super) fn build_selector(config: &PointerAnalysisConfig) -> Box<dyn ContextSelection> {
    match config.context_type {
        ContextType::CallSite => Box::new(KCallSiteContextSelector::new(config.k_limit)),
        ContextType::Obj => Box::new(KObjContextSelector::new(config.k_limit)),
        ContextType::Func => Box::new(KFuncContextSelector::new(config.k_limit)),
    }
}

impl SharedSelector {
    pub(super) fn new(inner: Box<dyn ContextSelection>) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(inner)))
    }
}

impl Clone for SharedSelector {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl ContextSelection for SharedSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        self.0.borrow_mut().select_context(caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        self.0.borrow_mut().empty_context(func_id)
    }
}
