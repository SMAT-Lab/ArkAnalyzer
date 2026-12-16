//! First slice of the PAG builder: the statement-shape rules that decide the edge kind.
//!
//! Ported from `src/callgraph/pointerAnalysis/PagBuilder.ts` (`getEdgeKindForAssignStmt`,
//! `stmtIsCreateAddressObj`, `stmtIsCopyKind`, `stmtIsWriteKind`, `stmtIsReadKind`).
//! The TypeScript version inspects `instanceof` checks on IR values; here the caller maps
//! an `ArkAssignStmt` to [`AssignStmtShape`], which keeps the decision table pure and
//! testable. The CFG walk, context selection, call edges and plugins are not ported yet.

use std::collections::{HashMap, HashSet};

use super::config::PtaAnalysisScale;
use super::context::{CallSiteRef, ContextId, ContextSelector, DUMMY_CID, EMPTY_ID, KCallSiteContextSelector, KFuncContextSelector, KObjContextSelector};
use super::pag::{
    CallSiteKey, ContainerNodeData, DynCallSiteKey, FuncNodeData, FuncPag, InterFuncPag, InterProceduralEdge, IntraProceduralEdge, Pag, PagEdgeKind, PagError, PagNode, PagNodeData, PagNodeId,
    PagNodeKind, PagValue, classify_node_kind,
};
use super::utils::BuiltApiType;
use crate::graph::call_graph::{CallGraph, CallGraphNodeKind};
use crate::graph::pta::pts_ds::PtsData;

pub const GLOBAL_THIS_NAME: &str = "globalThis";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CSFuncID {
    pub cid: i32,
    pub func_id: u32,
}

impl CSFuncID {
    pub fn new(cid: i32, func_id: u32) -> Self {
        Self { cid, func_id }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StmtOperand {
    Local { name: String, is_function_type: bool, has_declaring_stmt: bool },
    InstanceField { is_function_type: bool },
    StaticField { is_function_type: bool },
    ArrayRef,
    Parameter,
    ThisRef,
    ClosureField { is_function_type: bool },
    NewExpr,
    NewArrayExpr,
    Constant,
    Other,
}

impl StmtOperand {
    pub fn local(name: &str) -> Self {
        StmtOperand::Local {
            name: name.to_string(),
            is_function_type: false,
            has_declaring_stmt: true,
        }
    }

    pub fn function_local(name: &str, has_declaring_stmt: bool) -> Self {
        StmtOperand::Local {
            name: name.to_string(),
            is_function_type: true,
            has_declaring_stmt,
        }
    }

    fn is_local(&self) -> bool {
        matches!(self, StmtOperand::Local { .. })
    }

    fn is_instance_field(&self) -> bool {
        matches!(self, StmtOperand::InstanceField { .. })
    }

    fn is_static_field(&self) -> bool {
        matches!(self, StmtOperand::StaticField { .. })
    }

    fn is_array_ref(&self) -> bool {
        matches!(self, StmtOperand::ArrayRef)
    }

    fn is_field_ref(&self) -> bool {
        self.is_instance_field() || self.is_static_field()
    }

    fn is_function_type(&self) -> bool {
        match self {
            StmtOperand::Local { is_function_type, .. }
            | StmtOperand::InstanceField { is_function_type }
            | StmtOperand::StaticField { is_function_type }
            | StmtOperand::ClosureField { is_function_type } => *is_function_type,
            _ => false,
        }
    }

    fn has_declaring_stmt(&self) -> bool {
        match self {
            StmtOperand::Local { has_declaring_stmt, .. } => *has_declaring_stmt,
            _ => true,
        }
    }

    fn is_global_this(&self) -> bool {
        match self {
            StmtOperand::Local { name, .. } => name == GLOBAL_THIS_NAME,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignStmtShape {
    pub left: StmtOperand,
    pub right: StmtOperand,
}

impl AssignStmtShape {
    pub fn new(left: StmtOperand, right: StmtOperand) -> Self {
        Self { left, right }
    }
}

pub fn stmt_is_create_address_obj(shape: &AssignStmtShape) -> bool {
    let left = &shape.left;
    let right = &shape.right;
    if matches!(right, StmtOperand::NewExpr | StmtOperand::NewArrayExpr) {
        return true;
    }
    let local_left = left.is_local();
    let function_local = right.is_local() && right.is_function_type() && !right.has_declaring_stmt();
    let function_field = right.is_field_ref() && right.is_function_type();
    if local_left && (function_local || function_field) {
        return true;
    }
    right.is_local() && right.is_global_this() && !right.has_declaring_stmt()
}

pub fn stmt_is_copy_kind(shape: &AssignStmtShape) -> bool {
    let left = &shape.left;
    let right = &shape.right;
    let from_local_like = left.is_local() && (right.is_local() || matches!(right, StmtOperand::Parameter | StmtOperand::ThisRef | StmtOperand::ClosureField { .. }) || right.is_static_field());
    let to_static_field = left.is_static_field() && right.is_local();
    from_local_like || to_static_field
}

pub fn stmt_is_write_kind(shape: &AssignStmtShape) -> bool {
    shape.right.is_local() && (shape.left.is_instance_field() || shape.left.is_array_ref())
}

pub fn stmt_is_read_kind(shape: &AssignStmtShape) -> bool {
    shape.left.is_local() && (shape.right.is_instance_field() || shape.right.is_array_ref())
}

pub fn get_edge_kind_for_assign_stmt(shape: &AssignStmtShape) -> PagEdgeKind {
    if stmt_is_create_address_obj(shape) {
        return PagEdgeKind::Address;
    }
    if stmt_is_copy_kind(shape) {
        return PagEdgeKind::Copy;
    }
    if stmt_is_read_kind(shape) {
        return PagEdgeKind::Load;
    }
    if stmt_is_write_kind(shape) {
        return PagEdgeKind::Write;
    }
    PagEdgeKind::Unknown
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignStmtInfo {
    pub stmt: u32,
    pub left: PagValue,
    pub right: PagValue,
    pub left_kind: PagNodeKind,
    pub right_kind: PagNodeKind,
    pub shape: AssignStmtShape,
}

impl AssignStmtInfo {
    pub fn new(stmt: u32, left: PagValue, right: PagValue, left_kind: PagNodeKind, right_kind: PagNodeKind, shape: AssignStmtShape) -> Self {
        Self {
            stmt,
            left,
            right,
            left_kind,
            right_kind,
            shape,
        }
    }

    fn rhs_is_constant(&self) -> bool {
        matches!(self.shape.right, StmtOperand::Constant)
    }
}

/// Builds one `FuncPag` from an assign statement list and lowers it into the PAG.
///
/// Call-site edges, context selection, plugins and the SDK/global-this handling are not ported
/// yet; this slice covers `buildFuncPag` (statement classification) and `addEdgesFromFuncPag`
/// (node creation plus intra-procedural edges).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalleeInfo {
    pub func_id: u32,
    pub has_cfg: bool,
    pub is_sdk: bool,
    pub params: Vec<PagValue>,
    pub returns: Vec<ReturnValue>,
    pub statements: Vec<FuncStmt>,
    pub return_is_class_type: bool,
    pub is_static: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BindOverride {
    pub args: Vec<CallArg>,
    pub offset: usize,
    pub origin_cid: ContextId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaticCallSite {
    pub args: Vec<CallArg>,
    pub base: Option<PagValue>,
    pub this_ref: Option<PagValue>,
    pub foreach: Option<crate::graph::pta::plugins::ForeachInfo>,
    pub call_stmt: u32,
    pub call_stmt_left: Option<(PagValue, PagNodeKind)>,
    pub bind: Option<BindOverride>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicCallInput {
    pub key: DynCallSiteKey,
    pub caller_func_id: i32,
    pub caller_cid: ContextId,
    pub base_pt: PagNodeId,
    pub method_name: String,
    pub invoke_signature: u32,
    pub call: StaticCallSite,
    pub this_base: Option<PagValue>,
    pub this_fallback: Option<PagValue>,
    pub this_ref: Option<PagValue>,
}

pub trait DynamicCallSink {
    fn add_call_edge(&mut self, caller_id: i32, callee_id: u32, stmt: u32);
    fn detect_reachable(&self, from: u32, to: i32) -> bool;
}

pub trait StaticCalleeProvider {
    fn callee_info(&self, func_id: u32) -> Option<CalleeInfo>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownDynamicCallInput {
    pub key: DynCallSiteKey,
    pub caller_func_id: i32,
    pub caller_cid: ContextId,
    pub invoke_signature: u32,
}

pub trait UnknownCalleeResolver {
    fn method_by_invoke_signature(&self, signature: u32) -> Option<u32>;
    fn function_typed_arg_methods(&self, call_site: &DynCallSiteKey) -> Vec<u32>;
}

pub trait UnknownDynamicHandler {
    fn handle_unknown_dynamic_call(&mut self, builder: &mut PagBuilder, call_site: &DynCallSiteKey, cid: ContextId) -> Vec<PagNodeId>;
}

pub trait PluginDispatch {
    fn process_call_site(&mut self, callee_func_id: u32, caller_cid: ContextId, base_pt: PagNodeId) -> Option<Vec<PagNodeId>>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalScopeValue {
    Local {
        value: PagValue,
        has_declaring_stmt: bool,
        is_this: bool,
        has_type: bool,
    },
    InstanceField {
        field: PagValue,
        base: Box<ExternalScopeValue>,
    },
}

pub trait ExternalScopeResolver {
    fn default_method_source(&self, value: &PagValue, func_id: u32) -> Option<PagValue>;
    fn export_source(&self, value: &PagValue, func_id: u32) -> Option<PagValue>;
}

pub fn source_from_external_scope(resolver: &dyn ExternalScopeResolver, value: &PagValue, func_id: u32) -> Option<PagValue> {
    resolver.default_method_source(value, func_id).or_else(|| resolver.export_source(value, func_id))
}

pub trait ContextSelection {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId;
    fn empty_context(&mut self, func_id: u32) -> ContextId;
}

fn select_with(selector: &mut impl ContextSelector, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
    let call_site = CallSiteRef {
        id: call_site_stmt,
        callee_func_id: Some(callee_func_id as i32),
    };
    selector.select_context(caller_cid, call_site, obj_pt, callee_func_id as i32)
}

impl ContextSelection for KCallSiteContextSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        select_with(self, caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        ContextSelector::empty_context(self, func_id as i32)
    }
}

impl ContextSelection for KObjContextSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        select_with(self, caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        ContextSelector::empty_context(self, func_id as i32)
    }
}

impl ContextSelection for KFuncContextSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        select_with(self, caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        ContextSelector::empty_context(self, func_id as i32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvokeCallSite {
    pub key: CallSiteKey,
    pub callee_func_id: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynCallSiteInfo {
    pub key: DynCallSiteKey,
    pub base: Option<PagValue>,
    pub left: Option<(PagValue, PagNodeKind)>,
}

pub trait CalleeResolver {
    fn method_of_function_node(&self, node: &PagNode) -> Option<u32>;
    fn class_of_new_value(&self, value: &PagValue) -> Option<i32>;
    fn method_in_class_hierarchy(&self, class_id: i32, method_name: &str) -> Option<u32>;
    fn method_of_signature(&self, signature: u32) -> Option<u32>;
    fn function_typed_arg_methods(&self, call_site: &DynCallSiteKey) -> Vec<u32>;
}

/// Mirrors `getDynamicCallee`: a function node resolves through its method, an instance call
/// only resolves when the points-to value is a `new` expression (walking the class hierarchy for
/// the method name), falling back to the invoke signature and finally to function-typed arguments.
pub fn get_dynamic_callee(resolver: &dyn CalleeResolver, pt_node: &PagNode, method_name: &str, invoke_signature: u32, call_site: &DynCallSiteKey) -> Vec<u32> {
    let mut callees: Vec<u32> = Vec::new();
    if pt_node.kind == PagNodeKind::Function {
        if let Some(method) = resolver.method_of_function_node(pt_node) {
            callees.push(method);
        }
        return callees;
    }
    let value = &pt_node.value;
    if !matches!(value, PagValue::NewExpr { .. } | PagValue::NewArrayExpr { .. }) {
        return callees;
    }
    let mut temp_callee = resolver.class_of_new_value(value).and_then(|class_id| resolver.method_in_class_hierarchy(class_id, method_name));
    if temp_callee.is_none() {
        temp_callee = resolver.method_of_signature(invoke_signature);
    }
    match temp_callee {
        Some(method) => callees.push(method),
        None => callees.extend(resolver.function_typed_arg_methods(call_site)),
    }
    callees
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FuncStmt {
    Assign(AssignStmtInfo),
    Invoke { stmt: u32 },
}

pub trait CallGraphQueries {
    fn call_sites_at_stmt(&self, stmt: u32) -> Vec<InvokeCallSite>;
    fn dyn_call_site_at_stmt(&self, stmt: u32) -> Option<DynCallSiteKey>;
    fn is_unknown_method(&self, func_id: i32) -> bool;
    fn signature_of(&self, func_id: u32) -> Option<String> {
        let _ = func_id;
        None
    }

    fn resolved_callees(&self, stmt: u32) -> Vec<u32> {
        let _ = stmt;
        Vec::new()
    }
}

#[derive(Clone, Debug, Default)]
pub struct EmptyCallGraphQueries;

impl CallGraphQueries for EmptyCallGraphQueries {
    fn call_sites_at_stmt(&self, _stmt: u32) -> Vec<InvokeCallSite> {
        Vec::new()
    }

    fn dyn_call_site_at_stmt(&self, _stmt: u32) -> Option<DynCallSiteKey> {
        None
    }

    fn is_unknown_method(&self, _func_id: i32) -> bool {
        false
    }
}

impl CallGraphQueries for CallGraph {
    fn call_sites_at_stmt(&self, stmt: u32) -> Vec<InvokeCallSite> {
        CallGraph::call_sites_at_stmt(self, stmt)
            .into_iter()
            .map(|site| InvokeCallSite {
                key: CallSiteKey {
                    caller: site.caller,
                    callee: site.callee,
                    stmt: site.stmt,
                },
                callee_func_id: site.callee,
            })
            .collect()
    }

    fn dyn_call_site_at_stmt(&self, _stmt: u32) -> Option<DynCallSiteKey> {
        None
    }

    fn is_unknown_method(&self, func_id: i32) -> bool {
        match self.get_node(func_id) {
            Some(node) => node.kind == CallGraphNodeKind::Virtual,
            None => true,
        }
    }

    fn signature_of(&self, func_id: u32) -> Option<String> {
        self.signature_of(func_id as i32).map(str::to_string)
    }

    fn resolved_callees(&self, stmt: u32) -> Vec<u32> {
        CallGraph::call_sites_at_stmt(self, stmt)
            .into_iter()
            .filter(|site| site.callee >= 0)
            .map(|site| site.callee as u32)
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallArg {
    pub value: PagValue,
    pub kind: PagNodeKind,
    pub is_constant: bool,
    pub is_expression: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReturnValue {
    pub value: PagValue,
    pub kind: PagNodeKind,
    pub stmt: u32,
    pub is_constant: bool,
    pub is_expression: bool,
}

pub struct PagBuilder {
    pag: Pag,
    scale: PtaAnalysisScale,
    func_pags: HashMap<u32, FuncPag>,
    handled_func: HashSet<(i32, u32)>,
    return_stmt_ids: HashSet<u32>,
    num_total_function: usize,
    num_dynamic_call: usize,
    unresolved_call_stmts: Vec<u32>,
    worklist: Vec<CSFuncID>,
    sdk_return_value_ids: HashMap<(u32, i32), u32>,
    next_synthetic_value_id: u32,
    singleton_func_map: HashMap<u32, bool>,
    unresolved_dyn_bases: Vec<DynCallSiteKey>,
    func_handled_this_round: HashSet<u32>,
    retrigger_nodes: indexmap::IndexSet<PagNodeId>,
    inter_func_pags: HashMap<u32, InterFuncPag>,
    external_scope_variable_map: HashMap<PagValue, Vec<PagValue>>,
    updated_nodes_this_round: HashMap<PagNodeId, PtsData>,
    plugin_selector: Option<Box<dyn ContextSelection>>,
    container_classes: HashMap<u32, String>,
    function_method_ids: HashMap<u32, u32>,
    pending_plugin_calls: Vec<PendingPluginCall>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPluginCall {
    pub caller_cid: ContextId,
    pub callee_func_id: u32,
    pub callee_is_sdk: bool,
    pub call: StaticCallSite,
    pub base: PagValue,
    pub method_type: BuiltApiType,
}

pub struct ReachabilityContext<'a> {
    pub ctx: &'a mut dyn ContextSelection,
    pub queries: &'a dyn CallGraphQueries,
    #[allow(clippy::type_complexity)]
    pub calls_for: &'a dyn Fn(&CallSiteKey) -> Option<(StaticCallSite, CalleeInfo)>,
    #[allow(clippy::type_complexity)]
    pub closures: Option<&'a dyn Fn(&PagValue) -> Vec<u32>>,
}

impl PagBuilder {
    pub fn new(pag: Pag, scale: PtaAnalysisScale) -> Self {
        Self {
            pag,
            scale,
            func_pags: HashMap::new(),
            handled_func: HashSet::new(),
            return_stmt_ids: HashSet::new(),
            num_total_function: 0,
            num_dynamic_call: 0,
            unresolved_call_stmts: Vec::new(),
            worklist: Vec::new(),
            sdk_return_value_ids: HashMap::new(),
            next_synthetic_value_id: 1_000_000_000,
            singleton_func_map: HashMap::new(),
            unresolved_dyn_bases: Vec::new(),
            func_handled_this_round: HashSet::new(),
            retrigger_nodes: indexmap::IndexSet::new(),
            inter_func_pags: HashMap::new(),
            external_scope_variable_map: HashMap::new(),
            updated_nodes_this_round: HashMap::new(),
            plugin_selector: None,
            container_classes: HashMap::new(),
            function_method_ids: HashMap::new(),
            pending_plugin_calls: Vec::new(),
        }
    }

    pub fn take_pag(&mut self) -> Pag {
        std::mem::take(self.pag_mut())
    }

    pub fn export_variable_map_snapshot(&self) -> HashMap<PagValue, Vec<PagValue>> {
        self.external_scope_variable_map.clone()
    }

    pub fn pag(&self) -> &Pag {
        &self.pag
    }

    pub fn pag_mut(&mut self) -> &mut Pag {
        &mut self.pag
    }

    pub fn scale(&self) -> PtaAnalysisScale {
        self.scale
    }

    pub fn func_pag(&self, func_id: u32) -> Option<&FuncPag> {
        self.func_pags.get(&func_id)
    }

    pub fn num_total_function(&self) -> usize {
        self.num_total_function
    }

    pub fn num_dynamic_call(&self) -> usize {
        self.num_dynamic_call
    }

    pub fn unresolved_call_stmts(&self) -> &[u32] {
        &self.unresolved_call_stmts
    }

    pub fn worklist(&self) -> &[CSFuncID] {
        &self.worklist
    }

    pub fn pop_worklist(&mut self) -> Option<CSFuncID> {
        if self.worklist.is_empty() { None } else { Some(self.worklist.remove(0)) }
    }

    pub fn build_func_pag_and_add_to_worklist(&mut self, cs: CSFuncID, stmts: &[FuncStmt], queries: &dyn CallGraphQueries, func_is_static: bool, return_values: &[PagValue]) -> CSFuncID {
        if self.worklist.contains(&cs) {
            return cs;
        }
        self.build_func_pag(cs.func_id, stmts, queries);
        let func_pag = self.func_pags.get(&cs.func_id).cloned().unwrap_or_default();
        let mut cs = cs;
        if self.is_singleton_function(cs.func_id, func_is_static, &func_pag, return_values) {
            cs = CSFuncID::new(DUMMY_CID, cs.func_id);
        }
        self.worklist.push(cs);
        cs
    }

    pub fn record_this_ref_node(&mut self, callee_cid: ContextId, this_ref: &PagValue) -> PagNodeId {
        self.pag.get_or_new_node(callee_cid, PagNodeKind::ThisRef, this_ref.clone(), None)
    }

    pub fn set_function_method_ids(&mut self, function_method_ids: HashMap<u32, u32>) {
        self.function_method_ids = function_method_ids;
    }

    pub fn set_container_classes(&mut self, container_classes: HashMap<u32, String>) {
        self.container_classes = container_classes;
    }

    pub fn node_for_value(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: Option<u32>) -> PagNodeId {
        if kind == PagNodeKind::Function {
            if let Some(method_sig_id) = value.value_id().and_then(|id| self.function_method_ids.get(&id).copied()) {
                let data = PagNodeData::Func(FuncNodeData {
                    method_sig_id: Some(method_sig_id as i32),
                    ..FuncNodeData::default()
                });
                return self.pag.get_or_new_node_with(cid, kind, value, stmt, data);
            }
        }
        if kind == PagNodeKind::HeapObj {
            if let Some(class_name) = value.value_id().and_then(|id| self.container_classes.get(&id).cloned()) {
                let data = PagNodeData::Container(ContainerNodeData { class_name, element_node: None });
                return self.pag.get_or_new_node_with(cid, kind, value, stmt, data);
            }
        }
        self.pag.get_or_new_node(cid, kind, value, stmt)
    }

    pub fn set_plugin_selector(&mut self, selector: Box<dyn ContextSelection>) {
        self.plugin_selector = Some(selector);
    }

    pub fn add_plugin_call_param_edges(&mut self, params: &[PagValue], args: &[CallArg], caller_cid: ContextId, callee_cid: ContextId, offset: usize, stmt: u32) -> Vec<PagNodeId> {
        self.add_call_param_pag_edge(params, args, caller_cid, callee_cid, offset, stmt)
    }

    pub fn add_plugin_this_edge(&mut self, caller_cid: ContextId, base: &PagValue, callee_cid: ContextId, this_ref: &PagValue) -> Option<PagNodeId> {
        self.add_this_ref_call_edge(caller_cid, base, None, callee_cid, this_ref).ok()
    }

    pub fn select_plugin_context(&mut self, caller_cid: ContextId, call_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        match self.plugin_selector.as_mut() {
            Some(selector) => selector.select_context(caller_cid, call_stmt, callee_func_id, obj_pt),
            None => caller_cid,
        }
    }

    pub fn enqueue_plugin_callee(&mut self, cid: ContextId, func_id: u32) {
        let entry = CSFuncID::new(cid, func_id);
        if !self.worklist.contains(&entry) {
            self.worklist.push(entry);
        }
    }

    pub fn retrigger_nodes(&self) -> impl Iterator<Item = PagNodeId> + '_ {
        self.retrigger_nodes.iter().copied()
    }

    pub fn take_retrigger_nodes(&mut self) -> Vec<PagNodeId> {
        self.retrigger_nodes.iter().copied().collect()
    }

    pub fn inter_func_pag(&self, func_id: u32) -> Option<&InterFuncPag> {
        self.inter_func_pags.get(&func_id)
    }

    pub fn get_export_variable_map(&self, src: &PagValue) -> &[PagValue] {
        self.external_scope_variable_map.get(src).map(|values| values.as_slice()).unwrap_or(&[])
    }

    pub fn add_export_variable_map(&mut self, src: &PagValue, dst: &PagValue) {
        let exported = self.external_scope_variable_map.entry(src.clone()).or_default();
        if !exported.contains(dst) {
            exported.push(dst.clone());
        }
    }

    pub fn add_updated_node(&mut self, node: PagNodeId, diff: &PtsData) {
        let updated = self.updated_nodes_this_round.entry(node).or_default();
        updated.union_with(diff);
    }

    pub fn get_updated_nodes(&self) -> &HashMap<PagNodeId, PtsData> {
        &self.updated_nodes_this_round
    }

    pub fn reset_updated_nodes(&mut self) {
        self.updated_nodes_this_round.clear();
    }

    /// Mirrors `handleValueFromExternalScope`: values without a declaring statement (and not
    /// `this`) are resolved through the default method or the export table, then connected with an
    /// inter-procedural copy edge; field refs recurse on their base with the field as origin.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_value_from_external_scope(
        &mut self,
        value: &ExternalScopeValue,
        func_id: u32,
        origin: Option<&PagValue>,
        resolver: &dyn ExternalScopeResolver,
        src_func_of: &dyn Fn(&PagValue) -> Option<u32>,
        stmts_for: &dyn Fn(u32) -> Vec<FuncStmt>,
        ctx: &mut dyn ContextSelection,
        queries: &dyn CallGraphQueries,
    ) {
        match value {
            ExternalScopeValue::Local {
                value,
                has_declaring_stmt,
                is_this,
                has_type,
            } => {
                if *has_declaring_stmt || *is_this || !*has_type {
                    return;
                }
                if let Some(src) = source_from_external_scope(resolver, value, func_id) {
                    self.add_inter_func_edge(src, origin.unwrap_or(value), func_id, src_func_of, stmts_for, ctx, queries);
                }
            }
            ExternalScopeValue::InstanceField { field, base } => {
                self.handle_value_from_external_scope(base, func_id, Some(field), resolver, src_func_of, stmts_for, ctx, queries);
            }
        }
    }

    /// Mirrors `addInterFuncEdge`: records the inter-procedural copy edge (or the export-base use
    /// for field destinations) and queues the function that declares the source local.
    #[allow(clippy::too_many_arguments)]
    pub fn add_inter_func_edge(
        &mut self,
        src: PagValue,
        dst: &PagValue,
        func_id: u32,
        src_func_of: &dyn Fn(&PagValue) -> Option<u32>,
        stmts_for: &dyn Fn(u32) -> Vec<FuncStmt>,
        ctx: &mut dyn ContextSelection,
        queries: &dyn CallGraphQueries,
    ) {
        let entry = self.inter_func_pags.entry(func_id).or_default();
        match dst {
            PagValue::Local { .. } => {
                entry.add_to_inter_procedural_edge_set(InterProceduralEdge {
                    src: src.clone(),
                    dst: dst.clone(),
                    kind: PagEdgeKind::InterProceduralCopy,
                });
                self.add_export_variable_map(&src, dst);
            }
            PagValue::InstanceField { base_value_id, .. } => {
                let base = PagValue::Local {
                    value_id: *base_value_id,
                    name: String::new(),
                };
                self.add_export_variable_map(&src, &base);
            }
            _ => {}
        }
        if let Some(src_func_id) = src_func_of(&src) {
            let cid = ctx.empty_context(func_id);
            self.build_func_pag_and_add_to_worklist(CSFuncID::new(cid, src_func_id), &stmts_for(src_func_id), queries, false, &[]);
        }
    }

    /// Mirrors `addEdgesFromInterFuncPag`: every existing node of the exported local reaches the
    /// destination node in `cid`, and each source node is retriggered.
    pub fn add_edges_from_inter_func_pag(&mut self, func_id: u32, cid: ContextId) -> bool {
        let Some(inter) = self.inter_func_pags.get(&func_id) else {
            return false;
        };
        if inter.get_inter_procedural_edges().is_empty() {
            return false;
        }
        let edges: Vec<InterProceduralEdge> = inter.get_inter_procedural_edges().iter().cloned().collect();
        for edge in edges {
            let dst_kind = classify_node_kind(&edge.dst, false, false, false);
            let dst_node = self.pag.get_or_new_node(cid, dst_kind, edge.dst.clone(), None);
            let Some(by_cid) = self.pag.get_nodes_by_value(&edge.src) else {
                continue;
            };
            let nodes: Vec<PagNodeId> = by_cid.values().copied().collect();
            for node in nodes {
                self.pag.add_edge(node, dst_node, edge.kind, None);
                self.retrigger_nodes.insert(node);
            }
        }
        true
    }

    /// Mirrors `setupArrowFunctionThis`: arrow functions (`%AM` in the name) take their `this`
    /// from the outer function's `this` node in the context where the arrow object was created.
    pub fn setup_arrow_function_this(&mut self, func_name: &str, cid: ContextId, arrow_func_this_ref: &PagValue, arrow_func_obj_node: Option<PagNodeId>, outer_this_node: Option<PagNodeId>) -> bool {
        if !func_name.contains("%AM") {
            return false;
        }
        let this_ref_node = self.record_this_ref_node(cid, arrow_func_this_ref);
        if let Some(obj_node) = arrow_func_obj_node {
            if let Some(node) = self.pag.get_node_mut(obj_node) {
                if let PagNodeData::Func(func) = &mut node.data {
                    func.this_pt = Some(this_ref_node);
                }
            }
        }
        let Some(outer) = outer_this_node else {
            return false;
        };
        if self.pag.add_edge(outer, this_ref_node, PagEdgeKind::This, None) {
            self.retrigger_nodes.insert(outer);
            return true;
        }
        false
    }

    pub fn find_this_node_for_method(&self, this_local: &PagValue, context: Option<ContextId>) -> Option<PagNodeId> {
        let by_cid = self.pag.get_nodes_by_value(this_local)?;
        match context {
            Some(cid) => by_cid.get(&cid).copied(),
            None => by_cid.values().next().copied(),
        }
    }

    pub fn add_this_ref_call_edge(&mut self, caller_cid: ContextId, base: &PagValue, fallback_base: Option<&PagValue>, callee_cid: ContextId, this_ref: &PagValue) -> Result<PagNodeId, PagError> {
        let this_ref_node = self.record_this_ref_node(callee_cid, this_ref);
        let mut src = self.pag.has_ctx_node(caller_cid, base);
        if src.is_none() {
            if let Some(fallback) = fallback_base {
                src = self.pag.has_ctx_node(caller_cid, fallback);
            }
        }
        let src = src.ok_or(PagError::MissingThisBase)?;
        self.pag.add_edge(src, this_ref_node, PagEdgeKind::This, None);
        Ok(src)
    }

    /// Mirrors `addSDKMethodReturnPagEdge`: class-typed SDK returns get a cached fake heap object
    /// per `(callee, callee_cid)` so every use in the same context points at the same node.
    pub fn add_sdk_method_return_pag_edge(
        &mut self,
        callee_func_id: u32,
        caller_cid: ContextId,
        callee_cid: ContextId,
        call_stmt: u32,
        call_stmt_left: Option<&(PagValue, PagNodeKind)>,
        return_is_class_type: bool,
    ) -> Vec<PagNodeId> {
        let Some((left, left_kind)) = call_stmt_left else {
            return Vec::new();
        };
        if !return_is_class_type {
            return Vec::new();
        }
        let key = (callee_func_id, callee_cid);
        let value_id = match self.sdk_return_value_ids.get(&key) {
            Some(value_id) => *value_id,
            None => {
                let value_id = self.next_synthetic_value_id;
                self.next_synthetic_value_id = self.next_synthetic_value_id.wrapping_add(1);
                self.sdk_return_value_ids.insert(key, value_id);
                value_id
            }
        };
        let new_expr = PagValue::NewExpr { value_id };
        let src = self.pag.get_or_new_node(callee_cid, PagNodeKind::HeapObj, new_expr, Some(call_stmt));
        let dst = self.pag.get_or_new_node(caller_cid, *left_kind, left.clone(), Some(call_stmt));
        self.pag.add_edge(src, dst, PagEdgeKind::Address, Some(call_stmt));
        vec![src]
    }

    pub fn unresolved_dyn_bases(&self) -> &[DynCallSiteKey] {
        &self.unresolved_dyn_bases
    }

    pub fn add_to_func_handled_list_this_round(&mut self, func_id: u32) {
        self.func_handled_this_round.insert(func_id);
    }

    pub fn clear_func_handled_this_round(&mut self) {
        self.func_handled_this_round.clear();
    }

    pub fn func_handled_this_round(&self) -> &HashSet<u32> {
        &self.func_handled_this_round
    }

    /// Mirrors `addUnknownCallSite`: every unknown call site is attached to the local node named
    /// after the callee. The TypeScript version throws when the callee method is missing.
    pub fn add_unknown_call_site(&mut self, func_id: u32, method_exists: bool, base_by_call_site: &dyn Fn(&CallSiteKey) -> Option<PagValue>) -> Result<usize, PagError> {
        if !method_exists {
            return Err(PagError::MissingMethod(func_id));
        }
        let sites: Vec<CallSiteKey> = self
            .func_pags
            .get(&func_id)
            .map(|func_pag| func_pag.get_unknown_call_sites().iter().copied().collect())
            .unwrap_or_default();
        let mut attached = 0;
        for site in sites {
            let Some(base) = base_by_call_site(&site) else {
                continue;
            };
            let Some(by_cid) = self.pag.get_nodes_by_value(&base) else {
                continue;
            };
            let node_ids: Vec<PagNodeId> = by_cid.values().copied().collect();
            for node_id in node_ids {
                let Some(node) = self.pag.get_node_mut(node_id) else {
                    continue;
                };
                if node.kind != PagNodeKind::LocalVar {
                    continue;
                }
                if let PagNodeData::Local(local) = &mut node.data {
                    local.related_unknown_call_sites.insert(site);
                    attached += 1;
                }
            }
        }
        Ok(attached)
    }

    /// Mirrors `handleUnkownDynamicCall`: the invoke signature wins, otherwise every function-typed
    /// argument contributes a callee. Each callee gets a dynamic call-graph edge; unreachable ones
    /// are cloned into a static call site and lowered through `add_static_pag_call_edge`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_unknown_dynamic_call(
        &mut self,
        input: &UnknownDynamicCallInput,
        resolver: &dyn UnknownCalleeResolver,
        sink: &mut dyn DynamicCallSink,
        clone_call_site: &dyn Fn(&DynCallSiteKey, u32) -> StaticCallSite,
        provider: &dyn StaticCalleeProvider,
        ctx: &mut dyn ContextSelection,
        queries: &dyn CallGraphQueries,
    ) -> Vec<PagNodeId> {
        let mut src_nodes: Vec<PagNodeId> = Vec::new();
        let callees = match resolver.method_by_invoke_signature(input.invoke_signature) {
            Some(callee) => vec![callee],
            None => resolver.function_typed_arg_methods(&input.key),
        };
        for callee_func_id in callees {
            sink.add_call_edge(input.caller_func_id, callee_func_id, input.key.stmt);
            if sink.detect_reachable(callee_func_id, input.caller_func_id) {
                continue;
            }
            let Some(callee) = provider.callee_info(callee_func_id) else {
                continue;
            };
            let static_call = clone_call_site(&input.key, callee_func_id);
            let callee_cid = ctx.select_context(input.caller_cid, static_call.call_stmt, callee_func_id, EMPTY_ID);
            src_nodes.extend(self.add_static_pag_call_edge(&callee, &static_call, input.caller_cid, Some(callee_cid), ctx, queries));
        }
        src_nodes
    }

    /// Mirrors `handleUnprocessedCallSites`: dynamic call sites of the functions handled this round
    /// that are not in `processed` are re-analyzed for every base context.
    pub fn handle_unprocessed_call_sites(
        &mut self,
        processed: &HashSet<DynCallSiteKey>,
        base_of: &dyn Fn(&DynCallSiteKey) -> Option<PagValue>,
        real_this: &dyn Fn(&PagValue, i32) -> PagValue,
        handler: &mut dyn UnknownDynamicHandler,
    ) -> Vec<PagNodeId> {
        let mut pending: Vec<(DynCallSiteKey, ContextId)> = Vec::new();
        for func_id in self.func_handled_this_round.iter().copied().collect::<Vec<_>>() {
            let Some(func_pag) = self.func_pags.get(&func_id) else {
                continue;
            };
            for site in func_pag.get_dynamic_call_sites().iter().copied().collect::<Vec<_>>() {
                if processed.contains(&site) {
                    continue;
                }
                let Some(base) = base_of(&site) else {
                    continue;
                };
                let base = real_this(&base, site.caller);
                let Some(by_cid) = self.pag.get_nodes_by_value(&base) else {
                    continue;
                };
                for cid in by_cid.keys().copied().collect::<Vec<_>>() {
                    pending.push((site, cid));
                }
            }
        }
        let mut nodes = Vec::new();
        for (site, cid) in pending {
            nodes.extend(handler.handle_unknown_dynamic_call(self, &site, cid));
        }
        nodes
    }

    /// Mirrors `addDynamicCallSite`: attaches every dynamic call site to the local nodes of its
    /// base value, then materializes the call statement's left operand node.
    pub fn add_dynamic_call_site(&mut self, sites: &[DynCallSiteInfo], cid: ContextId, external_base: Option<&PagValue>) -> usize {
        let mut attached = 0;
        for site in sites {
            let Some(base) = &site.base else {
                // A pointer invoke through a field reference is skipped by the TypeScript version.
                continue;
            };
            let mut base_nodes = self.pag.get_nodes_by_value(base).map(|by_cid| by_cid.values().copied().collect::<Vec<_>>());
            if base_nodes.is_none() {
                if let Some(external) = external_base {
                    base_nodes = self.pag.get_nodes_by_value(external).map(|by_cid| by_cid.values().copied().collect::<Vec<_>>());
                }
            }
            let Some(nodes) = base_nodes else {
                self.unresolved_dyn_bases.push(site.key);
                continue;
            };
            for node_id in nodes {
                let Some(node) = self.pag.get_node_mut(node_id) else {
                    continue;
                };
                if node.kind != PagNodeKind::LocalVar {
                    continue;
                }
                if let PagNodeData::Local(local) = &mut node.data {
                    local.related_dyn_call_sites.insert(site.key);
                    attached += 1;
                }
            }
            if let Some((left, left_kind)) = &site.left {
                self.pag.get_or_new_node(cid, *left_kind, left.clone(), Some(site.key.stmt));
            }
        }
        attached
    }

    pub fn is_singleton_function(&mut self, func_id: u32, func_is_static: bool, func_pag: &FuncPag, return_values: &[PagValue]) -> bool {
        if let Some(cached) = self.singleton_func_map.get(&func_id) {
            return *cached;
        }
        if !func_is_static {
            self.singleton_func_map.insert(func_id, false);
            return false;
        }
        let edges: Vec<&IntraProceduralEdge> = func_pag.get_internal_edges().iter().collect();
        let heap_objects: Vec<PagValue> = edges.iter().filter(|edge| edge.kind == PagEdgeKind::Address).map(|edge| edge.dst.clone()).collect();
        let result = is_value_connected(&edges, &heap_objects, return_values);
        self.singleton_func_map.insert(func_id, result);
        result
    }

    /// Mirrors `addReachable`-driven dynamic dispatch: for every resolved callee the call graph
    /// gets a dynamic edge, circular callees stop the walk, method-level analysis only adds the
    /// SDK return edge, plugins may take over, and the normal path adds parameter/return/this edges.
    #[allow(clippy::too_many_arguments)]
    pub fn add_dynamic_call_edge(
        &mut self,
        input: &DynamicCallInput,
        resolver: &dyn CalleeResolver,
        sink: &mut dyn DynamicCallSink,
        provider: &dyn StaticCalleeProvider,
        ctx: &mut dyn ContextSelection,
        queries: &dyn CallGraphQueries,
        plugins: Option<&mut dyn PluginDispatch>,
    ) -> Vec<PagNodeId> {
        let mut src_nodes: Vec<PagNodeId> = Vec::new();
        let Some(pt_node) = self.pag.get_node(input.base_pt).cloned() else {
            return src_nodes;
        };
        let callees = get_dynamic_callee(resolver, &pt_node, &input.method_name, input.invoke_signature, &input.key);
        let mut plugins = plugins;
        for callee_func_id in callees {
            sink.add_call_edge(input.caller_func_id, callee_func_id, input.call.call_stmt);
            if sink.detect_reachable(callee_func_id, input.caller_func_id) {
                return src_nodes;
            }
            let Some(callee) = provider.callee_info(callee_func_id) else {
                continue;
            };
            if self.scale == PtaAnalysisScale::MethodLevel {
                let callee_cid = ctx.select_context(input.caller_cid, input.call.call_stmt, callee_func_id, input.base_pt as i32);
                src_nodes.extend(self.add_sdk_method_return_pag_edge(
                    callee_func_id,
                    input.caller_cid,
                    callee_cid,
                    input.call.call_stmt,
                    input.call.call_stmt_left.as_ref(),
                    callee.return_is_class_type,
                ));
                continue;
            }
            if let Some(dispatcher) = plugins.as_deref_mut() {
                if let Some(handled) = dispatcher.process_call_site(callee_func_id, input.caller_cid, input.base_pt) {
                    src_nodes.extend(handled);
                    continue;
                }
            }
            let callee_cid = ctx.select_context(input.caller_cid, input.call.call_stmt, callee_func_id, input.base_pt as i32);
            src_nodes.extend(self.add_static_pag_call_edge(&callee, &input.call, input.caller_cid, Some(callee_cid), ctx, queries));
            if !callee.is_sdk {
                if let (Some(base), Some(this_ref)) = (&input.this_base, &input.this_ref) {
                    if let Ok(node) = self.add_this_ref_call_edge(input.caller_cid, base, input.this_fallback.as_ref(), callee_cid, this_ref) {
                        src_nodes.push(node);
                    }
                }
            }
        }
        src_nodes
    }

    /// Mirrors `addStaticPagCallEdge`: select the callee context, queue the callee's FuncPag,
    /// then connect arguments to parameters and returns to the call statement's left operand.
    /// SDK callees and callees without a CFG return no source nodes before any edge is built.
    pub fn add_static_pag_call_edge(
        &mut self,
        callee: &CalleeInfo,
        call: &StaticCallSite,
        caller_cid: ContextId,
        callee_cid: Option<ContextId>,
        ctx: &mut dyn ContextSelection,
        queries: &dyn CallGraphQueries,
    ) -> Vec<PagNodeId> {
        let mut src_nodes: Vec<PagNodeId> = Vec::new();
        let selected_cid = callee_cid.unwrap_or_else(|| ctx.select_context(caller_cid, call.call_stmt, callee.func_id, EMPTY_ID));
        if callee.is_sdk || !callee.has_cfg {
            return src_nodes;
        }
        let mut caller_cid = caller_cid;
        let (real_args, offset) = match &call.bind {
            Some(bind) => {
                caller_cid = bind.origin_cid;
                (bind.args.as_slice(), bind.offset)
            }
            None => (call.args.as_slice(), 0),
        };
        let callee_cs = self.build_func_pag_and_add_to_worklist(
            CSFuncID::new(selected_cid, callee.func_id),
            &callee.statements,
            queries,
            callee.is_static,
            &callee.returns.iter().map(|ret| ret.value.clone()).collect::<Vec<_>>(),
        );
        let callee_cid = callee_cs.cid;
        src_nodes.extend(self.add_call_param_pag_edge(&callee.params, real_args, caller_cid, callee_cid, offset, call.call_stmt));
        src_nodes.extend(self.add_call_return_pag_edge(&callee.returns, call.call_stmt_left.as_ref(), caller_cid, callee_cid, call.call_stmt));
        if let (Some(base), Some(this_ref)) = (&call.base, &call.this_ref) {
            let base_node = self.node_for_value(caller_cid, classify_node_kind(base, false, false, false), base.clone(), Some(call.call_stmt));
            let this_node = self.node_for_value(callee_cid, PagNodeKind::ThisRef, this_ref.clone(), Some(call.call_stmt));
            self.pag.add_edge(base_node, this_node, PagEdgeKind::This, Some(call.call_stmt));
        }
        src_nodes
    }

    pub fn handled_count(&self) -> usize {
        self.handled_func.len()
    }

    pub fn mark_return_stmt(&mut self, stmt: u32) {
        self.return_stmt_ids.insert(stmt);
    }

    pub fn build_func_pag(&mut self, func_id: u32, stmts: &[FuncStmt], queries: &dyn CallGraphQueries) -> bool {
        if self.func_pags.contains_key(&func_id) {
            return false;
        }
        let mut func_pag = FuncPag::new();
        let mut call_stmts: Vec<u32> = Vec::new();
        for stmt in stmts {
            let info = match stmt {
                FuncStmt::Assign(info) => info,
                FuncStmt::Invoke { stmt } => {
                    if self.scale == PtaAnalysisScale::WholeProgram {
                        call_stmts.push(*stmt);
                    }
                    continue;
                }
            };
            let kind = get_edge_kind_for_assign_stmt(&info.shape);
            if kind == PagEdgeKind::Unknown {
                call_stmts.push(info.stmt);
                continue;
            }
            let src_is_static_field = matches!(info.shape.right, StmtOperand::StaticField { .. });
            let dst_is_static_field = matches!(info.shape.left, StmtOperand::StaticField { .. });
            func_pag.add_internal_edge(
                info.right.clone(),
                info.left.clone(),
                info.right_kind,
                info.left_kind,
                kind,
                info.stmt,
                info.rhs_is_constant(),
                src_is_static_field,
                dst_is_static_field,
            );
        }
        self.func_pags.insert(func_id, func_pag);
        for stmt in call_stmts {
            self.build_invoke_expr_in_stmt(stmt, func_id, queries);
        }
        self.num_total_function += 1;
        true
    }

    pub fn build_invoke_expr_in_stmt(&mut self, stmt: u32, func_id: u32, queries: &dyn CallGraphQueries) {
        let call_sites = queries.call_sites_at_stmt(stmt);
        if !call_sites.is_empty() {
            if let Some(func_pag) = self.func_pags.get_mut(&func_id) {
                for call_site in call_sites {
                    if queries.is_unknown_method(call_site.callee_func_id) {
                        func_pag.add_unknown_call_site(call_site.key);
                    } else {
                        func_pag.add_normal_call_site(call_site.key);
                    }
                }
            }
            return;
        }
        if let Some(dyn_call_site) = queries.dyn_call_site_at_stmt(stmt) {
            if let Some(func_pag) = self.func_pags.get_mut(&func_id) {
                func_pag.add_dynamic_call_site(dyn_call_site);
            }
            self.num_dynamic_call += 1;
        } else {
            // The TypeScript version logs "can not find callSite by stmt"; keep the statement for diagnostics.
            self.unresolved_call_stmts.push(stmt);
        }
    }

    /// Mirrors `addCallParamPagEdge`: every argument gets a copy edge into the matching
    /// callee parameter node. The loop stops at the first missing parameter, exactly like the
    /// TypeScript `return` inside the loop.
    pub fn add_call_param_pag_edge(&mut self, params: &[PagValue], args: &[CallArg], caller_cid: i32, callee_cid: i32, offset: usize, call_stmt: u32) -> Vec<PagNodeId> {
        let mut created: Vec<PagNodeId> = Vec::new();
        for (index, arg) in args.iter().enumerate().skip(offset) {
            let Some(param) = params.get(index - offset) else {
                break;
            };
            if arg.is_constant || arg.is_expression {
                continue;
            }
            let src = self.pag.get_or_new_node(caller_cid, arg.kind, arg.value.clone(), Some(call_stmt));
            let dst = self.pag.get_or_new_node(callee_cid, PagNodeKind::Param, param.clone(), Some(call_stmt));
            self.pag.add_edge(src, dst, PagEdgeKind::Copy, Some(call_stmt));
            created.push(src);
        }
        created
    }

    /// Mirrors `addCallReturnPagEdge`: every local returned by the callee reaches the call
    /// statement's left operand through a copy edge. Constants and expressions are skipped.
    pub fn add_call_return_pag_edge(&mut self, returns: &[ReturnValue], call_stmt_left: Option<&(PagValue, PagNodeKind)>, caller_cid: i32, callee_cid: i32, call_stmt: u32) -> Vec<PagNodeId> {
        let Some((left_value, left_kind)) = call_stmt_left else {
            return Vec::new();
        };
        for ret in returns {
            if ret.is_constant || ret.is_expression {
                continue;
            }
            let src = self.pag.get_or_new_node(callee_cid, ret.kind, ret.value.clone(), Some(ret.stmt));
            let dst = self.pag.get_or_new_node(caller_cid, *left_kind, left_value.clone(), Some(call_stmt));
            self.pag.add_edge(src, dst, PagEdgeKind::Copy, Some(ret.stmt));
        }
        Vec::new()
    }

    /// Mirrors `buildForEntries` + `handleReachable`: queue every entry with its empty context,
    /// then drain the worklist and lower each `(cid, func)` into the PAG exactly once.
    pub fn build_for_entries_with_calls(
        &mut self,
        entries: &[u32],
        stmts_for: &dyn Fn(u32) -> Vec<FuncStmt>,
        func_is_static: &dyn Fn(u32) -> bool,
        returns_for: &dyn Fn(u32) -> Vec<PagValue>,
        reach: &mut ReachabilityContext<'_>,
    ) -> bool {
        self.worklist.clear();
        for func_id in entries {
            let cid = reach.ctx.empty_context(*func_id);
            self.build_func_pag_and_add_to_worklist(CSFuncID::new(cid, *func_id), &stmts_for(*func_id), reach.queries, func_is_static(*func_id), &returns_for(*func_id));
        }
        self.handle_reachable_with(reach)
    }

    pub fn handle_reachable_with(&mut self, reach: &mut ReachabilityContext<'_>) -> bool {
        if self.worklist.is_empty() {
            return false;
        }
        self.clear_func_handled_this_round();
        while let Some(cs) = self.pop_worklist() {
            self.build_pag_from_func_pag_with_calls(cs.func_id, cs.cid, reach);
            self.add_to_func_handled_list_this_round(cs.func_id);
        }
        true
    }

    pub fn build_pag_from_func_pag_with_calls(&mut self, func_id: u32, cid: i32, reach: &mut ReachabilityContext<'_>) -> bool {
        let lowered = self.build_pag_from_func_pag(func_id, cid);
        self.add_closure_edges(func_id, cid, reach);
        self.add_edges_from_inter_func_pag(func_id, cid);
        self.add_calls_edges_from_func_pag(func_id, cid, reach);
        lowered
    }

    pub fn add_closure_edges(&mut self, func_id: u32, cid: i32, reach: &mut ReachabilityContext<'_>) {
        let Some(closure_of) = reach.closures else {
            return;
        };
        let edges: Vec<IntraProceduralEdge> = self
            .func_pags
            .get(&func_id)
            .map(|func_pag| func_pag.get_internal_edges().iter().filter(|edge| matches!(edge.src, PagValue::ClosureField { .. })).cloned().collect())
            .unwrap_or_default();
        for edge in edges {
            let dst = self.node_for_value(cid, edge.dst_kind, edge.dst.clone(), Some(edge.stmt));
            for value_id in closure_of(&edge.src) {
                for node in self.pag.nodes_by_value_id(value_id) {
                    self.pag.add_edge(node, dst, edge.kind, Some(edge.stmt));
                    self.retrigger_nodes.insert(node);
                }
            }
        }
    }

    pub fn inter_func_pag_ids(&self) -> Vec<u32> {
        self.inter_func_pags.keys().copied().collect()
    }

    pub fn add_calls_edges_from_func_pag(&mut self, func_id: u32, cid: i32, reach: &mut ReachabilityContext<'_>) -> Vec<PagNodeId> {
        let sites: Vec<CallSiteKey> = self
            .func_pags
            .get(&func_id)
            .map(|func_pag| func_pag.get_normal_call_sites().iter().chain(func_pag.get_unknown_call_sites().iter()).copied().collect())
            .unwrap_or_default();
        let mut src_nodes = Vec::new();
        for site in sites {
            let resolved = (reach.calls_for)(&site);
            if resolved.is_none() {
                for callee_id in reach.queries.resolved_callees(site.stmt) {
                    let fallback = CallSiteKey {
                        caller: site.caller,
                        callee: callee_id as i32,
                        stmt: site.stmt,
                    };
                    if let Some((call, callee)) = (reach.calls_for)(&fallback) {
                        src_nodes.extend(self.add_static_pag_call_edge(&callee, &call, cid, None, reach.ctx, reach.queries));
                    }
                }
                continue;
            }
            let Some((call, callee)) = resolved else {
                continue;
            };
            let method_type = reach
                .queries
                .signature_of(callee.func_id)
                .map(|signature| super::utils::get_built_in_api_type(&signature))
                .unwrap_or(BuiltApiType::NotBuiltIn);
            let container_api = matches!(
                method_type,
                BuiltApiType::ArrayPush | BuiltApiType::SetAdd | BuiltApiType::MapSet | BuiltApiType::MapGet | BuiltApiType::Foreach
            );
            if container_api {
                if let Some(base) = call.base.clone() {
                    self.pending_plugin_calls.push(PendingPluginCall {
                        caller_cid: cid,
                        callee_func_id: callee.func_id,
                        callee_is_sdk: callee.is_sdk,
                        call,
                        base,
                        method_type,
                    });
                    continue;
                }
            }
            src_nodes.extend(self.add_static_pag_call_edge(&callee, &call, cid, None, reach.ctx, reach.queries));
        }
        src_nodes
    }

    pub fn take_pending_plugin_calls(&mut self) -> Vec<PendingPluginCall> {
        std::mem::take(&mut self.pending_plugin_calls)
    }

    pub fn set_pag(&mut self, pag: Pag) {
        self.pag = pag;
    }

    pub fn build_for_entries(
        &mut self,
        entries: &[u32],
        stmts_for: &dyn Fn(u32) -> Vec<FuncStmt>,
        queries: &dyn CallGraphQueries,
        ctx: &mut dyn ContextSelection,
        func_is_static: &dyn Fn(u32) -> bool,
        returns_for: &dyn Fn(u32) -> Vec<PagValue>,
    ) -> bool {
        self.worklist.clear();
        for func_id in entries {
            let cid = ctx.empty_context(*func_id);
            self.build_func_pag_and_add_to_worklist(CSFuncID::new(cid, *func_id), &stmts_for(*func_id), queries, func_is_static(*func_id), &returns_for(*func_id));
        }
        self.handle_reachable()
    }

    pub fn handle_reachable(&mut self) -> bool {
        if self.worklist.is_empty() {
            return false;
        }
        self.clear_func_handled_this_round();
        while let Some(cs) = self.pop_worklist() {
            self.build_pag_from_func_pag(cs.func_id, cs.cid);
            self.add_to_func_handled_list_this_round(cs.func_id);
        }
        true
    }

    pub fn build_pag_from_func_pag(&mut self, func_id: u32, cid: i32) -> bool {
        if self.handled_func.contains(&(cid, func_id)) {
            return false;
        }
        let added = self.add_edges_from_func_pag(func_id, cid);
        self.handled_func.insert((cid, func_id));
        added
    }

    pub fn add_edges_from_func_pag(&mut self, func_id: u32, cid: i32) -> bool {
        let Some(edges) = self.func_pags.get(&func_id).map(|func_pag| func_pag.get_internal_edges().iter().cloned().collect::<Vec<_>>()) else {
            return false;
        };
        for edge in edges {
            if matches!(edge.src, PagValue::ClosureField { .. }) {
                continue;
            }
            let src = self.node_for_value(cid, edge.src_kind, edge.src.clone(), Some(edge.stmt));
            let dst = self.node_for_value(cid, edge.dst_kind, edge.dst.clone(), Some(edge.stmt));
            self.pag.add_edge(src, dst, edge.kind, Some(edge.stmt));
            if self.return_stmt_ids.contains(&edge.stmt) {
                if let Some(node) = self.pag.get_node_mut(dst) {
                    node.stmt = Some(edge.stmt);
                }
            }
        }
        true
    }
}

pub fn real_this_local(input: &PagValue, method_this_local: Option<&PagValue>) -> PagValue {
    match input {
        PagValue::Local { name, .. } if name == "this" => method_this_local.cloned().unwrap_or_else(|| input.clone()),
        _ => input.clone(),
    }
}

fn is_value_connected(edges: &[&IntraProceduralEdge], left_nodes: &[PagValue], target_nodes: &[PagValue]) -> bool {
    let mut graph: HashMap<PagValue, Vec<PagValue>> = HashMap::new();
    let mut static_values: std::collections::HashSet<PagValue> = std::collections::HashSet::new();
    let mut has_static_field = false;
    for edge in edges {
        graph.entry(edge.dst.clone()).or_default();
        graph.entry(edge.src.clone()).or_default();
        if edge.src_is_static_field {
            static_values.insert(edge.src.clone());
            has_static_field = true;
        }
        if edge.dst_is_static_field {
            static_values.insert(edge.dst.clone());
            has_static_field = true;
        }
        graph.entry(edge.src.clone()).or_default().push(edge.dst.clone());
    }
    if !has_static_field {
        return false;
    }
    // The TypeScript version keeps `meetStaticField` at false and breaks after the first heap
    // object, so only the first left node is ever tried for each target.
    let Some(left) = left_nodes.first() else {
        return false;
    };
    for target in target_nodes {
        let mut visited: std::collections::HashSet<PagValue> = std::collections::HashSet::new();
        if func_pag_dfs(&graph, &static_values, &mut visited, left, target, false) {
            return true;
        }
    }
    false
}

fn func_pag_dfs(
    graph: &HashMap<PagValue, Vec<PagValue>>,
    static_values: &std::collections::HashSet<PagValue>,
    visited: &mut std::collections::HashSet<PagValue>,
    current: &PagValue,
    target: &PagValue,
    static_field_found: bool,
) -> bool {
    if current == target {
        return static_field_found;
    }
    visited.insert(current.clone());
    let Some(neighbors) = graph.get(current) else {
        return false;
    };
    for neighbor in neighbors {
        if visited.contains(neighbor) {
            continue;
        }
        let mut next_found = static_field_found;
        if static_values.contains(neighbor) {
            next_found = true;
        }
        if func_pag_dfs(graph, static_values, visited, neighbor, target, next_found) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{AssignStmtShape, CSFuncID, StmtOperand, get_edge_kind_for_assign_stmt, stmt_is_copy_kind, stmt_is_create_address_obj, stmt_is_read_kind, stmt_is_write_kind};
    use super::{CallGraphQueries, EmptyCallGraphQueries, FuncStmt, InvokeCallSite};
    use crate::graph::pta::pag::PagEdgeKind;

    fn shape(left: StmtOperand, right: StmtOperand) -> AssignStmtShape {
        AssignStmtShape::new(left, right)
    }

    fn field() -> StmtOperand {
        StmtOperand::InstanceField { is_function_type: false }
    }

    fn function_field() -> StmtOperand {
        StmtOperand::InstanceField { is_function_type: true }
    }

    #[test]
    fn csfun_id_keeps_context_and_function() {
        let entry = CSFuncID::new(3, 42);
        assert_eq!(entry.cid, 3);
        assert_eq!(entry.func_id, 42);
    }

    #[test]
    fn new_expressions_and_function_values_create_address_nodes() {
        assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::NewExpr)));
        assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::NewArrayExpr)));
        assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::function_local("f", false))));
        assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), function_field())));
        assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::function_local("globalThis", false))));
        assert!(!stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::local("b"))));
        assert!(
            !stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::function_local("f", true))),
            "a function value with a declaring statement is a copy, not an address object"
        );
        assert!(
            !stmt_is_create_address_obj(&shape(field(), StmtOperand::function_local("f", false))),
            "the left operand must be a local"
        );
    }

    #[test]
    fn copies_cover_local_and_static_field_targets() {
        assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::local("b"))));
        assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::Parameter)));
        assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::ThisRef)));
        assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::ClosureField { is_function_type: false })));
        assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::StaticField { is_function_type: false })));
        assert!(stmt_is_copy_kind(&shape(StmtOperand::StaticField { is_function_type: false }, StmtOperand::local("b"))));
        assert!(!stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::Constant)));
        assert!(!stmt_is_copy_kind(&shape(StmtOperand::local("a"), field())));
    }

    #[test]
    fn writes_and_reads_use_field_or_array_refs() {
        assert!(stmt_is_write_kind(&shape(field(), StmtOperand::local("b"))));
        assert!(stmt_is_write_kind(&shape(StmtOperand::ArrayRef, StmtOperand::local("b"))));
        assert!(!stmt_is_write_kind(&shape(StmtOperand::local("a"), StmtOperand::local("b"))));
        assert!(stmt_is_read_kind(&shape(StmtOperand::local("a"), field())));
        assert!(stmt_is_read_kind(&shape(StmtOperand::local("a"), StmtOperand::ArrayRef)));
        assert!(!stmt_is_read_kind(&shape(field(), StmtOperand::local("b"))));
    }

    #[test]
    fn edge_kind_prefers_address_then_copy_then_load_then_write() {
        assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), StmtOperand::NewExpr)), PagEdgeKind::Address);
        assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), StmtOperand::local("b"))), PagEdgeKind::Copy);
        assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), field())), PagEdgeKind::Load);
        assert_eq!(get_edge_kind_for_assign_stmt(&shape(field(), StmtOperand::local("b"))), PagEdgeKind::Write);
        assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), StmtOperand::Constant)), PagEdgeKind::Unknown);
    }

    #[test]
    fn address_wins_over_copy_for_function_locals() {
        let shape = shape(StmtOperand::local("handler"), StmtOperand::function_local("cb", false));
        assert!(stmt_is_copy_kind(&shape), "a local to local copy also matches copy");
        assert_eq!(get_edge_kind_for_assign_stmt(&shape), PagEdgeKind::Address);
    }

    fn local_value(value_id: u32, name: &str) -> super::PagValue {
        super::PagValue::Local { value_id, name: name.to_string() }
    }

    fn assign_info(stmt: u32, left: super::PagValue, right: super::PagValue, shape: AssignStmtShape) -> super::AssignStmtInfo {
        super::AssignStmtInfo::new(stmt, left, right, super::PagNodeKind::LocalVar, super::PagNodeKind::LocalVar, shape)
    }

    #[test]
    fn build_func_pag_keeps_known_kinds_and_skips_constants() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let copy = assign_info(1, local_value(2, "b"), local_value(1, "a"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")));
        let constant = assign_info(
            2,
            local_value(3, "c"),
            super::PagValue::Constant { value_id: 9, text: "1".to_string() },
            AssignStmtShape::new(StmtOperand::local("c"), StmtOperand::Constant),
        );
        let unknown = assign_info(3, local_value(4, "d"), local_value(5, "e"), AssignStmtShape::new(StmtOperand::local("d"), StmtOperand::Other));
        assert!(builder.build_func_pag(7, &[FuncStmt::Assign(copy), FuncStmt::Assign(constant), FuncStmt::Assign(unknown)], &EmptyCallGraphQueries));
        assert!(!builder.build_func_pag(7, &[], &EmptyCallGraphQueries), "a second build is a no-op");
        assert_eq!(builder.num_total_function(), 1);
        // The constant assignment classifies as Unknown (and would be rejected by add_internal_edge
        // anyway); the unknown shape has no invoke expression, so only the copy edge remains.
        assert_eq!(builder.func_pag(7).expect("func pag").get_internal_edges().len(), 1);
    }

    #[test]
    fn add_edges_lowers_internal_edges_into_pag_nodes() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let copy = assign_info(1, local_value(2, "b"), local_value(1, "a"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")));
        builder.build_func_pag(7, &[FuncStmt::Assign(copy)], &EmptyCallGraphQueries);
        assert!(builder.build_pag_from_func_pag(7, 0));
        assert_eq!(builder.pag().node_count(), 2);
        assert_eq!(builder.pag().edges().len(), 1);
        let edge = &builder.pag().edges()[0];
        assert_eq!(edge.kind, PagEdgeKind::Copy);
        assert_eq!(edge.stmt, Some(1));
        assert!(!builder.build_pag_from_func_pag(7, 0), "the same (cid, func) is only lowered once");
        assert_eq!(builder.handled_count(), 1);
    }

    #[test]
    fn closure_field_edges_are_skipped_until_external_scope_is_ported() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let closure = assign_info(
            1,
            local_value(2, "b"),
            super::PagValue::ClosureField {
                value_id: 1,
                field_name: "cb".to_string(),
            },
            AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("cb")),
        );
        builder.build_func_pag(7, &[FuncStmt::Assign(closure)], &EmptyCallGraphQueries);
        assert!(builder.build_pag_from_func_pag(7, 0));
        assert_eq!(builder.pag().node_count(), 0);
        assert_eq!(builder.pag().edges().len(), 0);
    }

    #[test]
    fn load_edges_reuse_the_copy_kind_of_the_pag_edge() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let read = assign_info(
            4,
            local_value(2, "b"),
            super::PagValue::InstanceField {
                value_id: 1,
                base_value_id: 2,
                field_key: "obj.f".to_string(),
            },
            AssignStmtShape::new(StmtOperand::local("b"), field()),
        );
        builder.build_func_pag(7, &[FuncStmt::Assign(read)], &EmptyCallGraphQueries);
        assert!(builder.build_pag_from_func_pag(7, 0));
        assert_eq!(builder.pag().edges().len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy, "LoadPagEdge is constructed as a copy edge");
    }

    struct FakeQueries {
        sites: std::collections::HashMap<u32, Vec<InvokeCallSite>>,
        dyns: std::collections::HashMap<u32, super::DynCallSiteKey>,
    }

    impl CallGraphQueries for FakeQueries {
        fn call_sites_at_stmt(&self, stmt: u32) -> Vec<InvokeCallSite> {
            self.sites.get(&stmt).cloned().unwrap_or_default()
        }

        fn dyn_call_site_at_stmt(&self, stmt: u32) -> Option<super::DynCallSiteKey> {
            self.dyns.get(&stmt).copied()
        }

        fn is_unknown_method(&self, func_id: i32) -> bool {
            func_id < 0
        }
    }

    fn site(caller: i32, callee: i32, stmt: u32) -> InvokeCallSite {
        InvokeCallSite {
            key: super::CallSiteKey { caller, callee, stmt },
            callee_func_id: callee,
        }
    }

    #[test]
    fn call_sites_are_classified_as_normal_or_unknown() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut sites = std::collections::HashMap::new();
        sites.insert(5, vec![site(1, 2, 5)]);
        sites.insert(6, vec![site(1, -1, 6)]);
        let queries = FakeQueries {
            sites,
            dyns: std::collections::HashMap::new(),
        };
        let unknown_assign = assign_info(5, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
        let unknown_assign2 = assign_info(6, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
        assert!(builder.build_func_pag(7, &[FuncStmt::Assign(unknown_assign), FuncStmt::Assign(unknown_assign2)], &queries));
        let func_pag = builder.func_pag(7).expect("func pag");
        assert_eq!(func_pag.get_normal_call_sites().len(), 1);
        assert_eq!(func_pag.get_unknown_call_sites().len(), 1);
        assert!(builder.unresolved_call_stmts().is_empty());
    }

    #[test]
    fn dynamic_call_sites_are_counted_and_recorded() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut dyns = std::collections::HashMap::new();
        dyns.insert(9, super::DynCallSiteKey { caller: 1, stmt: 9 });
        let queries = FakeQueries {
            sites: std::collections::HashMap::new(),
            dyns,
        };
        let unknown_assign = assign_info(9, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
        assert!(builder.build_func_pag(7, &[FuncStmt::Assign(unknown_assign)], &queries));
        assert_eq!(builder.num_dynamic_call(), 1);
        assert_eq!(builder.func_pag(7).expect("func pag").get_dynamic_call_sites().len(), 1);
    }

    #[test]
    fn statements_without_call_sites_are_kept_for_diagnostics() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let unknown_assign = assign_info(11, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
        builder.build_func_pag(7, &[FuncStmt::Assign(unknown_assign)], &EmptyCallGraphQueries);
        assert_eq!(builder.unresolved_call_stmts(), &[11]);
    }

    #[test]
    fn invoke_statements_are_only_visited_in_whole_program_scale() {
        let mut whole = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut sites = std::collections::HashMap::new();
        sites.insert(20, vec![site(1, 2, 20)]);
        let queries = FakeQueries {
            sites,
            dyns: std::collections::HashMap::new(),
        };
        whole.build_func_pag(7, &[FuncStmt::Invoke { stmt: 20 }], &queries);
        assert_eq!(whole.func_pag(7).expect("func pag").get_normal_call_sites().len(), 1);

        let mut method_level = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::MethodLevel,
        );
        method_level.build_func_pag(7, &[FuncStmt::Invoke { stmt: 20 }], &queries);
        assert_eq!(method_level.func_pag(7).expect("func pag").get_normal_call_sites().len(), 0);
    }

    fn call_arg(value_id: u32, name: &str) -> super::CallArg {
        super::CallArg {
            value: local_value(value_id, name),
            kind: super::PagNodeKind::LocalVar,
            is_constant: false,
            is_expression: false,
        }
    }

    fn param(value_id: u32, index: u32) -> super::PagValue {
        super::PagValue::Parameter { value_id, index }
    }

    #[test]
    fn call_parameters_get_copy_edges_from_arguments() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let params = vec![param(11, 0), param(12, 1)];
        let args = vec![call_arg(1, "a"), call_arg(2, "b")];
        let created = builder.add_call_param_pag_edge(&params, &args, 0, 5, 0, 20);
        assert_eq!(created.len(), 2);
        assert_eq!(builder.pag().node_count(), 4, "one node per argument and parameter");
        assert_eq!(builder.pag().edges().len(), 2);
        for edge in builder.pag().edges() {
            assert_eq!(edge.kind, PagEdgeKind::Copy);
            assert_eq!(edge.stmt, Some(20));
        }
        let param_node = builder.pag().get_node(created[0]).expect("argument node");
        assert_eq!(param_node.cid, Some(0));
    }

    #[test]
    fn call_parameter_offset_skips_the_bound_receiver() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let params = vec![param(11, 0)];
        let args = vec![call_arg(1, "boundThis"), call_arg(2, "real")];
        let created = builder.add_call_param_pag_edge(&params, &args, 0, 5, 1, 20);
        assert_eq!(created.len(), 1);
        let node = builder.pag().get_node(created[0]).expect("argument node");
        assert_eq!(node.value, local_value(2, "real"));
    }

    #[test]
    fn constant_and_expression_arguments_are_skipped() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let params = vec![param(11, 0), param(12, 1)];
        let constant = super::CallArg {
            value: super::PagValue::Constant { value_id: 9, text: "1".to_string() },
            kind: super::PagNodeKind::LocalVar,
            is_constant: true,
            is_expression: false,
        };
        let expression = super::CallArg {
            value: local_value(3, "%0"),
            kind: super::PagNodeKind::LocalVar,
            is_constant: false,
            is_expression: true,
        };
        let created = builder.add_call_param_pag_edge(&params, &[constant, expression], 0, 5, 0, 20);
        assert!(created.is_empty());
        assert_eq!(builder.pag().node_count(), 0);
        assert_eq!(builder.pag().edges().len(), 0);
    }

    #[test]
    fn missing_parameters_stop_the_argument_loop() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let created = builder.add_call_param_pag_edge(&[param(11, 0)], &[call_arg(1, "a"), call_arg(2, "b")], 0, 5, 0, 20);
        assert_eq!(created.len(), 1, "the second argument has no parameter and ends the loop");
        assert_eq!(builder.pag().edges().len(), 1);
    }

    #[test]
    fn returned_locals_reach_the_call_left_operand() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let returns = vec![
            super::ReturnValue {
                value: local_value(21, "ret"),
                kind: super::PagNodeKind::LocalVar,
                stmt: 30,
                is_constant: false,
                is_expression: false,
            },
            super::ReturnValue {
                value: super::PagValue::Constant { value_id: 22, text: "0".to_string() },
                kind: super::PagNodeKind::LocalVar,
                stmt: 31,
                is_constant: true,
                is_expression: false,
            },
        ];
        let left = (local_value(1, "x"), super::PagNodeKind::LocalVar);
        builder.add_call_return_pag_edge(&returns, Some(&left), 0, 5, 40);
        assert_eq!(builder.pag().node_count(), 2);
        assert_eq!(builder.pag().edges().len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy);
        assert_eq!(builder.pag().edges()[0].stmt, Some(30));
    }

    #[test]
    fn calls_without_a_left_operand_get_no_return_edges() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let returns = vec![super::ReturnValue {
            value: local_value(21, "ret"),
            kind: super::PagNodeKind::LocalVar,
            stmt: 30,
            is_constant: false,
            is_expression: false,
        }];
        builder.add_call_return_pag_edge(&returns, None, 0, 5, 40);
        assert_eq!(builder.pag().node_count(), 0);
        assert_eq!(builder.pag().edges().len(), 0);
    }

    struct FakeSelector {
        calls: Vec<(i32, u32, u32, i32)>,
        next_cid: i32,
    }

    impl super::ContextSelection for FakeSelector {
        fn select_context(&mut self, caller_cid: i32, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> i32 {
            self.calls.push((caller_cid, call_site_stmt, callee_func_id, obj_pt));
            self.next_cid
        }

        fn empty_context(&mut self, _func_id: u32) -> i32 {
            self.next_cid
        }
    }

    fn callee_info(params: Vec<super::PagValue>, returns: Vec<super::ReturnValue>) -> super::CalleeInfo {
        let statements = vec![FuncStmt::Assign(assign_info(
            50,
            local_value(30, "param0"),
            local_value(31, "ret"),
            AssignStmtShape::new(StmtOperand::local("param0"), StmtOperand::local("ret")),
        ))];
        super::CalleeInfo {
            func_id: 9,
            has_cfg: true,
            is_sdk: false,
            params,
            returns,
            statements,
            return_is_class_type: false,
            is_static: false,
        }
    }

    #[test]
    fn static_call_selects_context_and_queues_the_callee() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut selector = FakeSelector { calls: Vec::new(), next_cid: 7 };
        let callee = callee_info(vec![param(11, 0)], Vec::new());
        let call = super::StaticCallSite {
            args: vec![call_arg(1, "a")],
            base: None,
            this_ref: None,
            foreach: None,
            call_stmt: 20,
            call_stmt_left: None,
            bind: None,
        };
        let created = builder.add_static_pag_call_edge(&callee, &call, 0, None, &mut selector, &EmptyCallGraphQueries);
        assert_eq!(selector.calls, vec![(0, 20, 9, -1)]);
        assert_eq!(created.len(), 1);
        assert_eq!(builder.worklist().len(), 1);
        assert_eq!(builder.worklist()[0], super::CSFuncID::new(7, 9));
        assert_eq!(builder.pag().edges().len(), 1, "argument to parameter copy edge");
    }

    #[test]
    fn sdk_and_bodiless_callees_stop_before_any_edge() {
        for (is_sdk, has_cfg) in [(true, true), (false, false)] {
            let mut builder = super::PagBuilder::new(
                super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
                crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
            );
            let mut selector = FakeSelector { calls: Vec::new(), next_cid: 3 };
            let mut callee = callee_info(vec![param(11, 0)], Vec::new());
            callee.is_sdk = is_sdk;
            callee.has_cfg = has_cfg;
            let call = super::StaticCallSite {
                args: vec![call_arg(1, "a")],
                base: None,
                this_ref: None,
                foreach: None,
                call_stmt: 20,
                call_stmt_left: None,
                bind: None,
            };
            let created = builder.add_static_pag_call_edge(&callee, &call, 0, None, &mut selector, &EmptyCallGraphQueries);
            assert!(created.is_empty());
            assert_eq!(builder.pag().edges().len(), 0);
            assert!(builder.worklist().is_empty());
            assert_eq!(selector.calls.len(), 1, "the context is selected before the SDK/CFG check");
        }
    }

    #[test]
    fn bind_override_uses_the_origin_context_and_offset() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut selector = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let callee = callee_info(vec![param(11, 0)], Vec::new());
        let call = super::StaticCallSite {
            args: vec![call_arg(1, "bound"), call_arg(2, "real")],
            base: None,
            this_ref: None,
            foreach: None,
            call_stmt: 20,
            call_stmt_left: None,
            bind: Some(super::BindOverride {
                args: vec![call_arg(1, "bound"), call_arg(2, "real")],
                offset: 1,
                origin_cid: 12,
            }),
        };
        let created = builder.add_static_pag_call_edge(&callee, &call, 0, Some(4), &mut selector, &EmptyCallGraphQueries);
        assert_eq!(created.len(), 1);
        let node = builder.pag().get_node(created[0]).expect("argument node");
        assert_eq!(node.cid, Some(12), "the argument node belongs to the bind origin context");
        assert_eq!(node.value, local_value(2, "real"));
        assert!(selector.calls.is_empty(), "an explicit callee cid skips context selection");
    }

    #[test]
    fn repeated_static_calls_do_not_queue_the_callee_twice() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut selector = FakeSelector { calls: Vec::new(), next_cid: 2 };
        let callee = callee_info(vec![param(11, 0)], Vec::new());
        let call = super::StaticCallSite {
            args: vec![call_arg(1, "a")],
            base: None,
            this_ref: None,
            foreach: None,
            call_stmt: 20,
            call_stmt_left: None,
            bind: None,
        };
        builder.add_static_pag_call_edge(&callee, &call, 0, Some(2), &mut selector, &EmptyCallGraphQueries);
        builder.add_static_pag_call_edge(&callee, &call, 0, Some(2), &mut selector, &EmptyCallGraphQueries);
        assert_eq!(builder.worklist().len(), 1);
        assert_eq!(builder.num_total_function(), 1);
    }

    fn this_ref(value_id: u32) -> super::PagValue {
        super::PagValue::ThisRef { value_id }
    }

    #[test]
    fn this_ref_edge_connects_the_base_node_to_the_callee_this_node() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let base = local_value(1, "obj");
        let base_node = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
        let src = builder.add_this_ref_call_edge(0, &base, None, 5, &this_ref(2)).expect("this edge");
        assert_eq!(src, base_node);
        assert_eq!(builder.pag().edges().len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::This);
        let this_nodes = builder.pag().nodes().filter(|node| node.kind == super::PagNodeKind::ThisRef && node.cid == Some(5)).count();
        assert_eq!(this_nodes, 1, "the callee this node is created once");
    }

    #[test]
    fn this_ref_edge_reports_a_missing_base_and_uses_the_fallback() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let missing = builder.add_this_ref_call_edge(0, &local_value(1, "obj"), None, 5, &this_ref(2));
        assert_eq!(missing, Err(super::PagError::MissingThisBase));
        let fallback = local_value(9, "external");
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, fallback.clone(), None);
        let src = builder.add_this_ref_call_edge(0, &local_value(1, "obj"), Some(&fallback), 5, &this_ref(2)).expect("fallback base");
        assert_eq!(builder.pag().get_node(src).expect("fallback node").value, fallback);
    }

    #[test]
    fn sdk_return_values_are_cached_per_callee_context() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let left = (local_value(1, "result"), super::PagNodeKind::LocalVar);
        let first = builder.add_sdk_method_return_pag_edge(9, 0, 3, 20, Some(&left), true);
        let second = builder.add_sdk_method_return_pag_edge(9, 0, 3, 21, Some(&left), true);
        assert_eq!(first.len(), 1);
        assert_eq!(first, second, "the fake heap object is reused for the same callee context");
        assert_eq!(builder.pag().edges().len(), 1, "the repeated address edge is deduplicated by (src, dst, kind)");
        assert!(builder.pag().edges().iter().all(|edge| edge.kind == PagEdgeKind::Address));
        let other_context = builder.add_sdk_method_return_pag_edge(9, 0, 4, 22, Some(&left), true);
        assert_ne!(first, other_context);
    }

    #[test]
    fn sdk_return_edges_need_a_class_type_and_a_left_operand() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let left = (local_value(1, "result"), super::PagNodeKind::LocalVar);
        assert!(builder.add_sdk_method_return_pag_edge(9, 0, 3, 20, Some(&left), false).is_empty());
        assert!(builder.add_sdk_method_return_pag_edge(9, 0, 3, 20, None, true).is_empty());
        assert_eq!(builder.pag().edges().len(), 0);
    }

    fn singleton_func_pag(with_static_field: bool) -> super::FuncPag {
        let mut func_pag = super::FuncPag::new();
        let heap = super::PagValue::NewExpr { value_id: 7 };
        let object = local_value(1, "obj");
        let returned = local_value(2, "ret");
        let static_field = super::PagValue::StaticField {
            value_id: 3,
            field_key: "Holder.value".to_string(),
        };
        func_pag.add_internal_edge(
            heap,
            object.clone(),
            super::PagNodeKind::HeapObj,
            super::PagNodeKind::LocalVar,
            PagEdgeKind::Address,
            10,
            false,
            false,
            false,
        );
        func_pag.add_internal_edge(
            object,
            static_field.clone(),
            super::PagNodeKind::LocalVar,
            super::PagNodeKind::RefVar,
            PagEdgeKind::Copy,
            11,
            false,
            false,
            with_static_field,
        );
        func_pag.add_internal_edge(
            static_field,
            returned,
            super::PagNodeKind::RefVar,
            super::PagNodeKind::LocalVar,
            PagEdgeKind::Copy,
            12,
            false,
            with_static_field,
            false,
        );
        func_pag
    }

    #[test]
    fn singleton_functions_need_a_static_path_to_a_return_value() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let func_pag = singleton_func_pag(true);
        let returns = vec![local_value(2, "ret")];
        assert!(builder.is_singleton_function(1, true, &func_pag, &returns));

        let no_static = singleton_func_pag(false);
        assert!(!builder.is_singleton_function(2, true, &no_static, &returns));

        assert!(!builder.is_singleton_function(3, false, &func_pag, &returns));
    }

    #[test]
    fn singleton_results_are_memoized() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let func_pag = singleton_func_pag(true);
        let returns = vec![local_value(2, "ret")];
        assert!(builder.is_singleton_function(1, true, &func_pag, &returns));
        let no_static = singleton_func_pag(false);
        assert!(builder.is_singleton_function(1, true, &no_static, &returns), "the cached answer wins");
    }

    struct FakeResolver {
        function_method: Option<u32>,
        class_of_new: Option<i32>,
        hierarchy_method: Option<u32>,
        signature_method: Option<u32>,
        arg_methods: Vec<u32>,
    }

    impl super::CalleeResolver for FakeResolver {
        fn method_of_function_node(&self, _node: &crate::graph::pta::pag::PagNode) -> Option<u32> {
            self.function_method
        }

        fn class_of_new_value(&self, _value: &super::PagValue) -> Option<i32> {
            self.class_of_new
        }

        fn method_in_class_hierarchy(&self, _class_id: i32, _method_name: &str) -> Option<u32> {
            self.hierarchy_method
        }

        fn method_of_signature(&self, _signature: u32) -> Option<u32> {
            self.signature_method
        }

        fn function_typed_arg_methods(&self, _call_site: &super::DynCallSiteKey) -> Vec<u32> {
            self.arg_methods.clone()
        }
    }

    fn default_resolver() -> FakeResolver {
        FakeResolver {
            function_method: None,
            class_of_new: None,
            hierarchy_method: None,
            signature_method: None,
            arg_methods: Vec::new(),
        }
    }

    fn dynamic_site(stmt: u32) -> super::DynCallSiteKey {
        super::DynCallSiteKey { caller: 1, stmt }
    }

    #[test]
    fn function_nodes_resolve_through_their_method() {
        let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
        let node = pag.add_node(
            super::PagNodeKind::Function,
            Some(0),
            super::PagValue::Function {
                value_id: 1,
                signature_key: "f".to_string(),
            },
            None,
        );
        let mut resolver = default_resolver();
        resolver.function_method = Some(42);
        let callees = super::get_dynamic_callee(&resolver, pag.get_node(node).expect("node"), "call", 7, &dynamic_site(10));
        assert_eq!(callees, vec![42]);
    }

    #[test]
    fn non_new_values_have_no_dynamic_callee() {
        let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
        let node = pag.add_node(super::PagNodeKind::LocalVar, Some(0), local_value(1, "obj"), None);
        let resolver = default_resolver();
        let callees = super::get_dynamic_callee(&resolver, pag.get_node(node).expect("node"), "call", 7, &dynamic_site(10));
        assert!(callees.is_empty());
    }

    #[test]
    fn new_values_walk_the_hierarchy_then_the_invoke_signature_then_args() {
        let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
        let node = pag.add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 1 }, None);
        let pag_node = pag.get_node(node).expect("node").clone();

        let mut hierarchy = default_resolver();
        hierarchy.class_of_new = Some(3);
        hierarchy.hierarchy_method = Some(11);
        assert_eq!(super::get_dynamic_callee(&hierarchy, &pag_node, "call", 7, &dynamic_site(10)), vec![11]);

        let mut by_signature = default_resolver();
        by_signature.class_of_new = Some(3);
        by_signature.signature_method = Some(12);
        assert_eq!(super::get_dynamic_callee(&by_signature, &pag_node, "call", 7, &dynamic_site(10)), vec![12]);

        let mut by_args = default_resolver();
        by_args.class_of_new = Some(3);
        by_args.arg_methods = vec![13, 14];
        assert_eq!(super::get_dynamic_callee(&by_args, &pag_node, "call", 7, &dynamic_site(10)), vec![13, 14]);
    }

    #[test]
    fn new_array_values_resolve_like_new_expressions() {
        let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
        let node = pag.add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewArrayExpr { value_id: 1 }, None);
        let mut resolver = default_resolver();
        resolver.class_of_new = Some(99);
        resolver.hierarchy_method = Some(21);
        assert_eq!(super::get_dynamic_callee(&resolver, pag.get_node(node).expect("node"), "push", 7, &dynamic_site(10)), vec![21]);
    }

    #[test]
    fn dynamic_call_sites_attach_to_the_base_local_nodes() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let base = local_value(1, "obj");
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
        let key = dynamic_site(10);
        let sites = vec![super::DynCallSiteInfo {
            key,
            base: Some(base),
            left: Some((local_value(2, "result"), super::PagNodeKind::LocalVar)),
        }];
        let attached = builder.add_dynamic_call_site(&sites, 0, None);
        assert_eq!(attached, 1);
        let base_node = builder.pag().get_nodes_by_value(&local_value(1, "obj")).expect("base node");
        let node_id = base_node.values().next().copied().expect("node id");
        let node = builder.pag().get_node(node_id).expect("node");
        match &node.data {
            crate::graph::pta::pag::PagNodeData::Local(local) => assert!(local.related_dyn_call_sites.contains(&key)),
            _ => panic!("expected local node data"),
        }
        assert!(builder.pag().get_nodes_by_value(&local_value(2, "result")).is_some(), "the call left operand is materialized");
    }

    #[test]
    fn external_base_fallback_attaches_dynamic_call_sites() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let external = local_value(5, "external");
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, external.clone(), None);
        let sites = vec![super::DynCallSiteInfo {
            key: dynamic_site(10),
            base: Some(local_value(1, "missing")),
            left: None,
        }];
        assert_eq!(builder.add_dynamic_call_site(&sites, 0, Some(&external)), 1);
        assert!(builder.unresolved_dyn_bases().is_empty());
    }

    #[test]
    fn missing_bases_are_reported_and_field_pointer_bases_are_skipped() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let sites = vec![
            super::DynCallSiteInfo {
                key: dynamic_site(10),
                base: Some(local_value(1, "missing")),
                left: None,
            },
            super::DynCallSiteInfo {
                key: dynamic_site(11),
                base: None,
                left: None,
            },
        ];
        assert_eq!(builder.add_dynamic_call_site(&sites, 0, None), 0);
        assert_eq!(builder.unresolved_dyn_bases(), &[open_key()]);
    }

    fn open_key() -> super::DynCallSiteKey {
        super::DynCallSiteKey { caller: 1, stmt: 10 }
    }

    struct RecordingSink {
        edges: Vec<(i32, u32, u32)>,
        reachable: bool,
    }

    impl super::DynamicCallSink for RecordingSink {
        fn add_call_edge(&mut self, caller_id: i32, callee_id: u32, stmt: u32) {
            self.edges.push((caller_id, callee_id, stmt));
        }

        fn detect_reachable(&self, _from: u32, _to: i32) -> bool {
            self.reachable
        }
    }

    struct OneCallee {
        info: Option<super::CalleeInfo>,
    }

    impl super::StaticCalleeProvider for OneCallee {
        fn callee_info(&self, func_id: u32) -> Option<super::CalleeInfo> {
            self.info.clone().map(|mut info| {
                info.func_id = func_id;
                info
            })
        }
    }

    struct FakePlugin {
        nodes: Vec<super::PagNodeId>,
    }

    impl super::PluginDispatch for FakePlugin {
        fn process_call_site(&mut self, _callee_func_id: u32, _caller_cid: i32, _base_pt: super::PagNodeId) -> Option<Vec<super::PagNodeId>> {
            Some(self.nodes.clone())
        }
    }

    fn dynamic_input(base_pt: super::PagNodeId, left: Option<(super::PagValue, super::PagNodeKind)>) -> super::DynamicCallInput {
        super::DynamicCallInput {
            key: dynamic_site(20),
            caller_func_id: 1,
            caller_cid: 0,
            base_pt,
            method_name: "call".to_string(),
            invoke_signature: 7,
            call: super::StaticCallSite {
                args: Vec::new(),
                base: None,
                this_ref: None,
                foreach: None,
                call_stmt: 20,
                call_stmt_left: left,
                bind: None,
            },
            this_base: None,
            this_fallback: None,
            this_ref: None,
        }
    }

    #[test]
    fn dynamic_edges_follow_the_normal_path() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
        let mut resolver = default_resolver();
        resolver.class_of_new = Some(3);
        resolver.hierarchy_method = Some(9);
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let provider = OneCallee {
            info: Some(callee_info(vec![param(11, 0)], Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let created = builder.add_dynamic_call_edge(&dynamic_input(heap, None), &resolver, &mut sink, &provider, &mut ctx, &EmptyCallGraphQueries, None);
        assert_eq!(sink.edges, vec![(1, 9, 20)]);
        assert_eq!(ctx.calls.len(), 1, "the callee context is selected once");
        assert_eq!(builder.worklist().len(), 1);
        assert!(created.is_empty(), "no arguments means no parameter edges");
    }

    #[test]
    fn reachable_callees_stop_the_dynamic_walk() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
        let mut resolver = default_resolver();
        resolver.class_of_new = Some(3);
        resolver.hierarchy_method = Some(9);
        let mut sink = RecordingSink { edges: Vec::new(), reachable: true };
        let provider = OneCallee {
            info: Some(callee_info(Vec::new(), Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let created = builder.add_dynamic_call_edge(&dynamic_input(heap, None), &resolver, &mut sink, &provider, &mut ctx, &EmptyCallGraphQueries, None);
        assert!(created.is_empty());
        assert!(builder.worklist().is_empty(), "a reachable callee aborts before the FuncPag is queued");
    }

    #[test]
    fn method_level_analysis_only_adds_the_sdk_return_edge() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::MethodLevel,
        );
        let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
        let mut resolver = default_resolver();
        resolver.class_of_new = Some(3);
        resolver.hierarchy_method = Some(9);
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let mut info = callee_info(vec![param(11, 0)], Vec::new());
        info.return_is_class_type = true;
        let provider = OneCallee { info: Some(info) };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let left = Some((local_value(2, "result"), super::PagNodeKind::LocalVar));
        let created = builder.add_dynamic_call_edge(&dynamic_input(heap, left), &resolver, &mut sink, &provider, &mut ctx, &EmptyCallGraphQueries, None);
        assert_eq!(created.len(), 1);
        assert_eq!(builder.pag().edges().len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Address);
        assert!(builder.worklist().is_empty(), "method level does not queue the callee");
    }

    #[test]
    fn plugins_take_over_the_dynamic_call_edge() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
        let plugin_node = builder.pag_mut().add_node(super::PagNodeKind::LocalVar, Some(0), local_value(8, "plugin"), None);
        let mut resolver = default_resolver();
        resolver.class_of_new = Some(3);
        resolver.hierarchy_method = Some(9);
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let provider = OneCallee {
            info: Some(callee_info(vec![param(11, 0)], Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let mut plugin = FakePlugin { nodes: vec![plugin_node] };
        let created = builder.add_dynamic_call_edge(&dynamic_input(heap, None), &resolver, &mut sink, &provider, &mut ctx, &EmptyCallGraphQueries, Some(&mut plugin));
        assert_eq!(created, vec![plugin_node]);
        assert!(ctx.calls.is_empty(), "the plugin path skips the normal call edge");
        assert!(builder.worklist().is_empty());
    }

    #[test]
    fn normal_path_adds_the_this_edge_with_the_bound_base() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
        let this_base = local_value(1, "obj");
        let this_base_node = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, this_base.clone(), None);
        let mut input = dynamic_input(heap, None);
        input.this_base = Some(this_base);
        input.this_ref = Some(this_ref(2));
        let mut resolver = default_resolver();
        resolver.class_of_new = Some(3);
        resolver.hierarchy_method = Some(9);
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let provider = OneCallee {
            info: Some(callee_info(Vec::new(), Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let created = builder.add_dynamic_call_edge(&input, &resolver, &mut sink, &provider, &mut ctx, &EmptyCallGraphQueries, None);
        assert_eq!(created, vec![this_base_node]);
        assert!(builder.pag().edges().iter().any(|edge| edge.kind == PagEdgeKind::This));
    }

    struct RecordingUnknownHandler {
        calls: Vec<(super::DynCallSiteKey, i32)>,
    }

    impl super::UnknownDynamicHandler for RecordingUnknownHandler {
        fn handle_unknown_dynamic_call(&mut self, _builder: &mut super::PagBuilder, call_site: &super::DynCallSiteKey, cid: i32) -> Vec<super::PagNodeId> {
            self.calls.push((*call_site, cid));
            vec![999]
        }
    }

    fn unknown_func_pag(site: super::CallSiteKey, dynamic_site_key: super::DynCallSiteKey) -> super::FuncPag {
        let mut func_pag = super::FuncPag::new();
        func_pag.add_unknown_call_site(site);
        func_pag.add_dynamic_call_site(dynamic_site_key);
        func_pag
    }

    #[test]
    fn unknown_call_sites_attach_to_the_callee_named_local() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let site = super::CallSiteKey { caller: 1, callee: -1, stmt: 10 };
        let base = local_value(3, "cb");
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
        builder.func_pags.insert(1, unknown_func_pag(site, dynamic_site(20)));
        let resolver = |query: &super::CallSiteKey| if *query == site { Some(base.clone()) } else { None };
        assert_eq!(builder.add_unknown_call_site(1, true, &resolver), Ok(1));
        let node_id = builder.pag().get_nodes_by_value(&base).expect("base nodes").values().next().copied().expect("node");
        let node = builder.pag().get_node(node_id).expect("node");
        match &node.data {
            crate::graph::pta::pag::PagNodeData::Local(local) => assert!(local.related_unknown_call_sites.contains(&site)),
            _ => panic!("expected local data"),
        }
    }

    #[test]
    fn unknown_call_sites_need_an_existing_method_and_a_local_base() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let site = super::CallSiteKey { caller: 1, callee: -1, stmt: 10 };
        builder.func_pags.insert(1, unknown_func_pag(site, dynamic_site(20)));
        assert_eq!(builder.add_unknown_call_site(1, false, &|_| None), Err(super::PagError::MissingMethod(1)));
        assert_eq!(builder.add_unknown_call_site(1, true, &|_| None), Ok(0));

        let heap = super::PagValue::NewExpr { value_id: 4 };
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::HeapObj, heap.clone(), None);
        assert_eq!(builder.add_unknown_call_site(1, true, &|_| Some(heap.clone())), Ok(0), "only local nodes are annotated");
    }

    #[test]
    fn unprocessed_dynamic_sites_are_reanalyzed_for_every_base_context() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let site = dynamic_site(20);
        let base = local_value(3, "obj");
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
        builder.pag_mut().get_or_new_node(2, super::PagNodeKind::LocalVar, base.clone(), None);
        builder.func_pags.insert(1, unknown_func_pag(super::CallSiteKey { caller: 1, callee: 2, stmt: 7 }, site));
        builder.add_to_func_handled_list_this_round(1);
        let mut handler = RecordingUnknownHandler { calls: Vec::new() };
        let nodes = builder.handle_unprocessed_call_sites(&Default::default(), &|_| Some(base.clone()), &|value, _| value.clone(), &mut handler);
        assert_eq!(nodes, vec![999, 999]);
        assert_eq!(handler.calls, vec![(site, 0), (site, 2)]);
        assert_eq!(builder.func_handled_this_round().len(), 1);
        builder.clear_func_handled_this_round();
        assert!(builder.func_handled_this_round().is_empty());
    }

    #[test]
    fn processed_or_baseless_dynamic_sites_are_skipped() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let site = dynamic_site(20);
        let base = local_value(3, "obj");
        builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
        builder.func_pags.insert(1, unknown_func_pag(super::CallSiteKey { caller: 1, callee: 2, stmt: 7 }, site));
        builder.add_to_func_handled_list_this_round(1);

        let mut handler = RecordingUnknownHandler { calls: Vec::new() };
        let processed: std::collections::HashSet<super::DynCallSiteKey> = [site].into_iter().collect();
        assert!(
            builder
                .handle_unprocessed_call_sites(&processed, &|_| Some(base.clone()), &|value, _| value.clone(), &mut handler)
                .is_empty()
        );
        assert!(handler.calls.is_empty());

        assert!(
            builder
                .handle_unprocessed_call_sites(&Default::default(), &|_| None, &|value, _| value.clone(), &mut handler)
                .is_empty()
        );
        assert!(
            builder
                .handle_unprocessed_call_sites(&Default::default(), &|_| Some(local_value(4, "absent")), &|value, _| value.clone(), &mut handler)
                .is_empty()
        );
    }

    struct FakeUnknownResolver {
        signature_method: Option<u32>,
        arg_methods: Vec<u32>,
    }

    impl super::UnknownCalleeResolver for FakeUnknownResolver {
        fn method_by_invoke_signature(&self, _signature: u32) -> Option<u32> {
            self.signature_method
        }

        fn function_typed_arg_methods(&self, _call_site: &super::DynCallSiteKey) -> Vec<u32> {
            self.arg_methods.clone()
        }
    }

    fn unknown_input() -> super::UnknownDynamicCallInput {
        super::UnknownDynamicCallInput {
            key: dynamic_site(20),
            caller_func_id: 1,
            caller_cid: 0,
            invoke_signature: 7,
        }
    }

    fn clone_call(key: &super::DynCallSiteKey, _callee: u32) -> super::StaticCallSite {
        super::StaticCallSite {
            args: Vec::new(),
            base: None,
            this_ref: None,
            foreach: None,
            call_stmt: key.stmt,
            call_stmt_left: None,
            bind: None,
        }
    }

    #[test]
    fn unknown_dynamic_calls_resolve_through_the_invoke_signature() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let resolver = FakeUnknownResolver {
            signature_method: Some(9),
            arg_methods: vec![11, 12],
        };
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let provider = OneCallee {
            info: Some(callee_info(vec![param(11, 0)], Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        builder.handle_unknown_dynamic_call(&unknown_input(), &resolver, &mut sink, &clone_call, &provider, &mut ctx, &EmptyCallGraphQueries);
        assert_eq!(sink.edges, vec![(1, 9, 20)], "the signature callee wins over function-typed arguments");
        assert_eq!(ctx.calls.len(), 1);
        assert_eq!(builder.worklist().len(), 1);
    }

    #[test]
    fn unknown_dynamic_calls_fall_back_to_function_typed_arguments() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let resolver = FakeUnknownResolver {
            signature_method: None,
            arg_methods: vec![11, 12],
        };
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let provider = OneCallee {
            info: Some(callee_info(Vec::new(), Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        builder.handle_unknown_dynamic_call(&unknown_input(), &resolver, &mut sink, &clone_call, &provider, &mut ctx, &EmptyCallGraphQueries);
        assert_eq!(sink.edges, vec![(1, 11, 20), (1, 12, 20)]);
        assert_eq!(builder.worklist().len(), 2);
    }

    #[test]
    fn reachable_unknown_callees_skip_static_edges() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let resolver = FakeUnknownResolver {
            signature_method: Some(9),
            arg_methods: Vec::new(),
        };
        let mut sink = RecordingSink { edges: Vec::new(), reachable: true };
        let provider = OneCallee {
            info: Some(callee_info(Vec::new(), Vec::new())),
        };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        let created = builder.handle_unknown_dynamic_call(&unknown_input(), &resolver, &mut sink, &clone_call, &provider, &mut ctx, &EmptyCallGraphQueries);
        assert!(created.is_empty());
        assert!(ctx.calls.is_empty());
        assert!(builder.worklist().is_empty());
    }

    #[test]
    fn unknown_dynamic_calls_without_callees_do_nothing() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let resolver = FakeUnknownResolver {
            signature_method: None,
            arg_methods: Vec::new(),
        };
        let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
        let provider = OneCallee { info: None };
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
        builder.handle_unknown_dynamic_call(&unknown_input(), &resolver, &mut sink, &clone_call, &provider, &mut ctx, &EmptyCallGraphQueries);
        assert!(sink.edges.is_empty());
        assert!(builder.worklist().is_empty());
    }

    fn singleton_statements() -> Vec<FuncStmt> {
        let object = local_value(1, "obj");
        let static_field = super::PagValue::StaticField {
            value_id: 3,
            field_key: "Holder.value".to_string(),
        };
        let returned = local_value(2, "ret");
        vec![
            FuncStmt::Assign(super::AssignStmtInfo::new(
                1,
                object.clone(),
                super::PagValue::NewExpr { value_id: 7 },
                super::PagNodeKind::LocalVar,
                super::PagNodeKind::HeapObj,
                AssignStmtShape::new(StmtOperand::local("obj"), StmtOperand::NewExpr),
            )),
            FuncStmt::Assign(super::AssignStmtInfo::new(
                2,
                static_field.clone(),
                object,
                super::PagNodeKind::RefVar,
                super::PagNodeKind::LocalVar,
                AssignStmtShape::new(StmtOperand::StaticField { is_function_type: false }, StmtOperand::local("obj")),
            )),
            FuncStmt::Assign(super::AssignStmtInfo::new(
                3,
                returned,
                static_field,
                super::PagNodeKind::LocalVar,
                super::PagNodeKind::RefVar,
                AssignStmtShape::new(StmtOperand::local("ret"), StmtOperand::StaticField { is_function_type: false }),
            )),
        ]
    }

    #[test]
    fn singleton_functions_are_queued_in_the_dummy_context() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let returns = vec![local_value(2, "ret")];
        let cs = builder.build_func_pag_and_add_to_worklist(super::CSFuncID::new(5, 7), &singleton_statements(), &EmptyCallGraphQueries, true, &returns);
        assert_eq!(cs, super::CSFuncID::new(super::DUMMY_CID, 7));
        assert_eq!(builder.worklist(), &[super::CSFuncID::new(super::DUMMY_CID, 7)]);
    }

    #[test]
    fn non_static_functions_keep_their_context() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let returns = vec![local_value(2, "ret")];
        let cs = builder.build_func_pag_and_add_to_worklist(super::CSFuncID::new(5, 7), &singleton_statements(), &EmptyCallGraphQueries, false, &returns);
        assert_eq!(cs, super::CSFuncID::new(5, 7));
    }

    #[test]
    fn real_this_local_replaces_the_placeholder_this() {
        let this_local = local_value(1, "this");
        let concrete = local_value(9, "this");
        assert_eq!(super::real_this_local(&this_local, Some(&concrete)), concrete);
        assert_eq!(super::real_this_local(&this_local, None), this_local);
        let other = local_value(2, "obj");
        assert_eq!(super::real_this_local(&other, Some(&concrete)), other);
    }

    #[test]
    fn arrow_functions_get_their_this_from_the_outer_node() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let arrow_obj = builder.pag_mut().add_node(
            super::PagNodeKind::Function,
            Some(0),
            super::PagValue::Function {
                value_id: 1,
                signature_key: "arrow".to_string(),
            },
            None,
        );
        let outer = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, local_value(2, "this"), None);
        let this_ref = this_ref(3);
        assert!(builder.setup_arrow_function_this("%AM0", 4, &this_ref, Some(arrow_obj), Some(outer)));
        assert!(builder.pag().edges().iter().any(|edge| edge.kind == PagEdgeKind::This && edge.src == outer));
        assert_eq!(builder.retrigger_nodes().collect::<Vec<_>>(), vec![outer]);
        let arrow_node = builder.pag().get_node(arrow_obj).expect("arrow node");
        match &arrow_node.data {
            crate::graph::pta::pag::PagNodeData::Func(func) => assert!(func.this_pt.is_some()),
            _ => panic!("expected function data"),
        }
    }

    #[test]
    fn arrow_function_this_setup_requires_the_arrow_name_and_an_outer_node() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        assert!(!builder.setup_arrow_function_this("regular", 4, &this_ref(3), None, None));
        assert!(!builder.setup_arrow_function_this("%AM0", 4, &this_ref(3), None, None));
        assert!(builder.pag().edges().is_empty());
    }

    #[test]
    fn find_this_node_for_method_honors_the_context() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let this_local = local_value(1, "this");
        let zero = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, this_local.clone(), None);
        let two = builder.pag_mut().get_or_new_node(2, super::PagNodeKind::LocalVar, this_local.clone(), None);
        assert_eq!(builder.find_this_node_for_method(&this_local, Some(2)), Some(two));
        assert_eq!(builder.find_this_node_for_method(&this_local, None), Some(zero));
        assert_eq!(builder.find_this_node_for_method(&local_value(9, "absent"), None), None);
    }

    struct FakeExternalResolver {
        default_source: Option<(super::PagValue, super::PagValue)>,
        export_source: Option<(super::PagValue, super::PagValue)>,
    }

    impl super::ExternalScopeResolver for FakeExternalResolver {
        fn default_method_source(&self, value: &super::PagValue, _func_id: u32) -> Option<super::PagValue> {
            self.default_source.as_ref().and_then(|(key, source)| if key == value { Some(source.clone()) } else { None })
        }

        fn export_source(&self, value: &super::PagValue, _func_id: u32) -> Option<super::PagValue> {
            self.export_source.as_ref().and_then(|(key, source)| if key == value { Some(source.clone()) } else { None })
        }
    }

    fn external_local(value_id: u32, name: &str) -> super::ExternalScopeValue {
        super::ExternalScopeValue::Local {
            value: local_value(value_id, name),
            has_declaring_stmt: false,
            is_this: false,
            has_type: true,
        }
    }

    fn empty_ctx() -> FakeSelector {
        FakeSelector { calls: Vec::new(), next_cid: 6 }
    }

    #[test]
    fn external_locals_get_inter_procedural_edges_and_queue_the_source_function() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let external = local_value(9, "exported");
        let source = local_value(8, "source");
        let resolver = FakeExternalResolver {
            default_source: Some((external.clone(), source.clone())),
            export_source: None,
        };
        let mut ctx = empty_ctx();
        builder.handle_value_from_external_scope(
            &external_local(9, "exported"),
            7,
            None,
            &resolver,
            &|value: &super::PagValue| if *value == source { Some(9) } else { None },
            &|_| Vec::new(),
            &mut ctx,
            &EmptyCallGraphQueries,
        );
        let inter = builder.inter_func_pag(7).expect("inter func pag");
        assert_eq!(inter.get_inter_procedural_edges().len(), 1);
        let edge = inter.get_inter_procedural_edges().iter().next().expect("edge");
        assert_eq!(edge.kind, PagEdgeKind::InterProceduralCopy);
        assert_eq!(edge.src, source);
        assert_eq!(builder.get_export_variable_map(&source), std::slice::from_ref(&external));
        assert_eq!(builder.worklist(), &[super::CSFuncID::new(6, 9)]);
    }

    #[test]
    fn external_scope_skips_locals_with_declaring_statements_this_and_untyped_values() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let resolver = FakeExternalResolver {
            default_source: Some((local_value(9, "x"), local_value(8, "src"))),
            export_source: None,
        };
        let mut ctx = empty_ctx();
        let mut declared = external_local(9, "x");
        if let super::ExternalScopeValue::Local { has_declaring_stmt, .. } = &mut declared {
            *has_declaring_stmt = true;
        }
        builder.handle_value_from_external_scope(&declared, 7, None, &resolver, &|_| None, &|_| Vec::new(), &mut ctx, &EmptyCallGraphQueries);
        let mut this = external_local(9, "this");
        if let super::ExternalScopeValue::Local { is_this, .. } = &mut this {
            *is_this = true;
        }
        builder.handle_value_from_external_scope(&this, 7, None, &resolver, &|_| None, &|_| Vec::new(), &mut ctx, &EmptyCallGraphQueries);
        let mut untyped = external_local(9, "x");
        if let super::ExternalScopeValue::Local { has_type, .. } = &mut untyped {
            *has_type = false;
        }
        builder.handle_value_from_external_scope(&untyped, 7, None, &resolver, &|_| None, &|_| Vec::new(), &mut ctx, &EmptyCallGraphQueries);
        assert!(builder.inter_func_pag(7).is_none());
    }

    #[test]
    fn external_field_refs_recurse_on_the_base_with_the_field_as_origin() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let field = super::PagValue::InstanceField {
            value_id: 2,
            base_value_id: 1,
            field_key: "obj.f".to_string(),
        };
        let base = local_value(9, "obj");
        let source = local_value(8, "source");
        let resolver = FakeExternalResolver {
            default_source: None,
            export_source: Some((base.clone(), source.clone())),
        };
        let mut ctx = empty_ctx();
        let value = super::ExternalScopeValue::InstanceField {
            field: field.clone(),
            base: Box::new(external_local(9, "obj")),
        };
        builder.handle_value_from_external_scope(&value, 7, None, &resolver, &|_| None, &|_| Vec::new(), &mut ctx, &EmptyCallGraphQueries);
        let inter = builder.inter_func_pag(7).expect("inter func pag");
        assert!(inter.get_inter_procedural_edges().is_empty(), "field destinations only record the export-base use");
        let base_local = super::PagValue::Local { value_id: 1, name: String::new() };
        assert_eq!(builder.get_export_variable_map(&source), &[base_local]);
    }

    #[test]
    fn inter_func_edges_connect_all_exported_nodes_and_retrigger_them() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let external = local_value(9, "exported");
        let source = local_value(8, "source");
        let mut ctx = empty_ctx();
        builder.handle_value_from_external_scope(
            &external_local(9, "exported"),
            7,
            None,
            &FakeExternalResolver {
                default_source: Some((external.clone(), source.clone())),
                export_source: None,
            },
            &|_| None,
            &|_| Vec::new(),
            &mut ctx,
            &EmptyCallGraphQueries,
        );
        let zero = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, source.clone(), None);
        let two = builder.pag_mut().get_or_new_node(2, super::PagNodeKind::LocalVar, source.clone(), None);
        assert!(builder.add_edges_from_inter_func_pag(7, 5));
        assert_eq!(builder.pag().edges().len(), 2);
        assert!(builder.pag().edges().iter().all(|edge| edge.kind == PagEdgeKind::InterProceduralCopy));
        let mut retriggered = builder.take_retrigger_nodes();
        retriggered.sort_unstable();
        assert_eq!(retriggered, vec![zero, two]);
        assert!(!builder.add_edges_from_inter_func_pag(8, 0), "no inter-procedural edges means nothing to do");
    }

    #[test]
    fn updated_nodes_union_and_reset() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut first = super::PtsData::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
        first.insert(1);
        let mut second = super::PtsData::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
        second.insert(2);
        builder.add_updated_node(5, &first);
        builder.add_updated_node(5, &second);
        let updated = builder.get_updated_nodes().get(&5).expect("updated node");
        assert_eq!(updated.iter_items(), vec![1, 2]);
        builder.reset_updated_nodes();
        assert!(builder.get_updated_nodes().is_empty());
    }

    #[test]
    fn build_for_entries_lowers_every_entry_once() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 0 };
        let statements = |func_id: u32| {
            vec![FuncStmt::Assign(assign_info(
                func_id * 10,
                local_value(func_id, "b"),
                local_value(func_id + 100, "a"),
                AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")),
            ))]
        };
        assert!(builder.build_for_entries(&[1, 2], &statements, &EmptyCallGraphQueries, &mut ctx, &|_| false, &|_| Vec::new()));
        assert_eq!(builder.handled_count(), 2);
        assert_eq!(builder.num_total_function(), 2);
        assert!(builder.worklist().is_empty());
        assert_eq!(builder.pag().node_count(), 4, "each entry copies two locals");
        assert_eq!(builder.func_handled_this_round().len(), 2);
    }

    #[test]
    fn handle_reachable_without_worklist_is_a_no_op() {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        assert!(!builder.handle_reachable());
    }
}
