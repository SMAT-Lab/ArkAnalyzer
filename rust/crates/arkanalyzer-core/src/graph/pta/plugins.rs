//! Plugin layer for built-in container APIs.
//!
//! Ported from `src/callgraph/pointerAnalysis/plugins/PluginManager.ts` and
//! `ContainerPlugin.ts`. The manager keeps a registry and dispatches through a `PluginContext`
//! so plugins never depend on `Scene`/`CallGraph` directly. `Foreach` and the remaining plugins
//! (Function/SDK/Storage/TaskPool/Worker) are not ported yet.

use super::pag::{ContainerNodeData, DynCallSiteKey, Pag, PagEdgeKind, PagNodeData, PagNodeId, PagNodeKind, PagValue, classify_node_kind};
use super::utils::BuiltApiType;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag_builder::PagBuilder;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeachInfo {
    pub callback_func_id: u32,
    pub container_class: String,
    pub callback_params: Vec<PagValue>,
    pub first_param_is_lexical_env: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SdkParamBinding {
    pub arg: PagValue,
    pub param: PagValue,
    pub dyn_call_site: DynCallSiteKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum SdkReturnKind {
    #[default]
    None,
    Class,
    Array {
        collections_create: bool,
    },
    Union {
        class: Option<String>,
    },
    Generic {
        make_observed: bool,
        first_arg_is_class: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionMethodKind {
    Call,
    Apply,
    Bind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionInfo {
    pub kind: FunctionMethodKind,
    pub params: Vec<PagValue>,
    pub args: Vec<crate::graph::pta::pag_builder::CallArg>,
    pub apply_args: Vec<crate::graph::pta::pag_builder::CallArg>,
    pub this_arg: Option<PagValue>,
    pub this_is_null: bool,
    pub bind_left: Option<(PagValue, PagNodeKind)>,
    pub bind_this_pt: Option<PagNodeId>,
    pub this_ref: Option<PagValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageType {
    AppStorage,
    LocalStorage,
    SubscribedAbstractProperty,
    Undefined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageApi {
    SetOrCreate,
    Link,
    Prop,
    Set,
    Get,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageLinkEdgeType {
    Property2Local,
    Local2Property,
    TwoWay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageInfo {
    pub storage_type: StorageType,
    pub api: StorageApi,
    pub property_name: Option<String>,
    pub storage_obj: Option<PagValue>,
    pub storage_obj_is_class: bool,
    pub base: Option<PagValue>,
    pub base_is_storage_linked: bool,
    pub args: Vec<PagValue>,
    pub left: Option<(PagValue, PagNodeKind)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskPoolInfo {
    pub method_name: String,
    pub func_index: Option<usize>,
    pub args: Vec<crate::graph::pta::pag_builder::CallArg>,
    pub callee_param0: Option<PagValue>,
    pub left: Option<(PagValue, PagNodeKind)>,
    pub return_is_class: bool,
    pub dyn_call_site: Option<DynCallSiteKey>,
    pub task_obj: Option<String>,
    pub task_func: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerTarget {
    pub func_id: u32,
    pub data_left: Option<(PagValue, PagNodeKind)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerInfo {
    pub method_name: String,
    pub data_arg: Option<PagValue>,
    pub targets: Vec<WorkerTarget>,
    pub register: Option<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdkInfo {
    pub return_kind: SdkReturnKind,
    pub params: Vec<SdkParamBinding>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCallSite {
    pub callee_func_id: u32,
    pub call_stmt: u32,
    pub base: Option<PagValue>,
    pub args: Vec<PagValue>,
    pub left: Option<(PagValue, PagNodeKind)>,
    pub method_type: BuiltApiType,
    pub foreach: Option<ForeachInfo>,
    pub sdk: Option<SdkInfo>,
    pub function: Option<FunctionInfo>,
    pub storage: Option<StorageInfo>,
    pub taskpool: Option<TaskPoolInfo>,
    pub worker: Option<WorkerInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCallee {
    pub func_id: u32,
    pub is_sdk: bool,
    pub is_static: bool,
    pub namespace: Option<String>,
}

pub trait PluginContext {
    fn pag(&self) -> &Pag;
    fn pag_mut(&mut self) -> &mut Pag;
    fn get_or_new_node(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: u32) -> PagNodeId;
    fn add_edge(&mut self, src: PagNodeId, dst: PagNodeId, kind: PagEdgeKind, stmt: u32) -> bool;
    fn select_context(&mut self, caller_cid: ContextId, call_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId;
    fn enqueue_callee(&mut self, cid: ContextId, func_id: u32);
    fn add_call_param_edges(&mut self, params: &[PagValue], args: &[crate::graph::pta::pag_builder::CallArg], caller_cid: ContextId, callee_cid: ContextId, offset: usize, stmt: u32)
    -> Vec<PagNodeId>;
    fn add_this_call_edge(&mut self, caller_cid: ContextId, base: &PagValue, callee_cid: ContextId, this_ref: &PagValue) -> Option<PagNodeId>;
}

impl PluginContext for PagBuilder {
    fn pag(&self) -> &Pag {
        self.pag()
    }

    fn pag_mut(&mut self) -> &mut Pag {
        self.pag_mut()
    }

    fn get_or_new_node(&mut self, cid: ContextId, kind: PagNodeKind, value: PagValue, stmt: u32) -> PagNodeId {
        self.node_for_value(cid, kind, value, Some(stmt))
    }

    fn add_edge(&mut self, src: PagNodeId, dst: PagNodeId, kind: PagEdgeKind, stmt: u32) -> bool {
        self.pag_mut().add_edge(src, dst, kind, Some(stmt))
    }

    fn select_context(&mut self, caller_cid: ContextId, call_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        self.select_plugin_context(caller_cid, call_stmt, callee_func_id, obj_pt)
    }

    fn enqueue_callee(&mut self, cid: ContextId, func_id: u32) {
        self.enqueue_plugin_callee(cid, func_id);
    }

    fn add_call_param_edges(
        &mut self,
        params: &[PagValue],
        args: &[crate::graph::pta::pag_builder::CallArg],
        caller_cid: ContextId,
        callee_cid: ContextId,
        offset: usize,
        stmt: u32,
    ) -> Vec<PagNodeId> {
        self.add_plugin_call_param_edges(params, args, caller_cid, callee_cid, offset, stmt)
    }

    fn add_this_call_edge(&mut self, caller_cid: ContextId, base: &PagValue, callee_cid: ContextId, this_ref: &PagValue) -> Option<PagNodeId> {
        self.add_plugin_this_edge(caller_cid, base, callee_cid, this_ref)
    }
}

pub trait PagPlugin {
    fn name(&self) -> &'static str;
    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool;
    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId>;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginResult {
    pub handled: bool,
    pub src_nodes: Vec<PagNodeId>,
    pub enqueued: Vec<(ContextId, u32)>,
}

#[derive(Default)]
pub struct PluginManager {
    plugins: Vec<Box<dyn PagPlugin>>,
}

impl PluginManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, plugin: Box<dyn PagPlugin>) {
        self.plugins.push(plugin);
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.plugins.iter().map(|plugin| plugin.name()).collect()
    }

    pub fn find(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> Option<usize> {
        self.plugins.iter().position(|plugin| plugin.can_handle(call_site, callee))
    }

    pub fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, callee: &PluginCallee, cid: ContextId, base_pt: PagNodeId) -> PluginResult {
        let Some(index) = self.find(call_site, callee) else {
            return PluginResult::default();
        };
        let src_nodes = self.plugins[index].process_call_site(ctx, call_site, cid, base_pt);
        PluginResult {
            handled: true,
            src_nodes,
            enqueued: Vec::new(),
        }
    }
}

pub fn container_class_of(pag: &Pag, node: PagNodeId) -> Option<String> {
    match pag.get_node(node).map(|node| &node.data) {
        Some(PagNodeData::Container(ContainerNodeData { class_name, .. })) => Some(class_name.clone()),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct ContainerPlugin;

impl ContainerPlugin {
    pub fn new() -> Self {
        Self
    }

    fn class_for(method_type: BuiltApiType) -> Option<&'static str> {
        match method_type {
            BuiltApiType::ArrayPush => Some("Array"),
            BuiltApiType::SetAdd => Some("Set"),
            BuiltApiType::MapSet | BuiltApiType::MapGet => Some("Map"),
            _ => None,
        }
    }
}

impl PagPlugin for ContainerPlugin {
    fn name(&self) -> &'static str {
        "ContainerPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        let supported = matches!(call_site.method_type, BuiltApiType::ArrayPush | BuiltApiType::MapSet | BuiltApiType::MapGet | BuiltApiType::SetAdd)
            || (call_site.method_type == BuiltApiType::Foreach && call_site.foreach.is_some());
        callee.func_id == call_site.callee_func_id && supported
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let class_name: &str = match call_site.method_type {
            BuiltApiType::Foreach => match &call_site.foreach {
                Some(info) => info.container_class.as_str(),
                None => return Vec::new(),
            },
            other => match Self::class_for(other) {
                Some(name) => name,
                None => return Vec::new(),
            },
        };
        if ctx.pag().get_node(base_pt).map(|node| node.kind != PagNodeKind::HeapObj).unwrap_or(true) {
            return Vec::new();
        }
        let mut src_nodes = Vec::new();
        if call_site.method_type == BuiltApiType::Foreach {
            let Some(info) = &call_site.foreach else {
                return src_nodes;
            };
            if !matches!(class_name, "Array" | "Set" | "Map") {
                return src_nodes;
            }
            let Some(element) = ctx.pag_mut().get_or_clone_pag_container_field_node(base_pt, class_name) else {
                return src_nodes;
            };
            let element_param = if info.first_param_is_lexical_env {
                info.callback_params.get(1)
            } else {
                info.callback_params.first()
            };
            let Some(element_param) = element_param else {
                return src_nodes;
            };
            let callee_cid = ctx
                .pag()
                .get_nodes_by_value(element_param)
                .and_then(|nodes| nodes.keys().next().copied())
                .unwrap_or_else(|| ctx.select_context(cid, call_site.call_stmt, info.callback_func_id, base_pt as i32));
            let element_node = ctx.get_or_new_node(callee_cid, PagNodeKind::Param, element_param.clone(), call_site.call_stmt);
            ctx.add_edge(element, element_node, PagEdgeKind::Copy, call_site.call_stmt);
            src_nodes.push(element);
            ctx.enqueue_callee(callee_cid, info.callback_func_id);
            return src_nodes;
        }
        match call_site.method_type {
            BuiltApiType::ArrayPush | BuiltApiType::SetAdd => {
                let Some(arg) = call_site.args.first() else {
                    return src_nodes;
                };
                let Some(element) = ctx.pag_mut().get_or_clone_pag_container_field_node(base_pt, class_name) else {
                    return src_nodes;
                };
                let arg_node = ctx.get_or_new_node(cid, classify_node_kind(arg, false, false, false), arg.clone(), call_site.call_stmt);
                ctx.add_edge(arg_node, element, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(arg_node);
            }
            BuiltApiType::MapSet => {
                let Some(arg) = call_site.args.get(1) else {
                    return src_nodes;
                };
                let Some(element) = ctx.pag_mut().get_or_clone_pag_container_field_node(base_pt, class_name) else {
                    return src_nodes;
                };
                let arg_node = ctx.get_or_new_node(cid, classify_node_kind(arg, false, false, false), arg.clone(), call_site.call_stmt);
                ctx.add_edge(arg_node, element, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(arg_node);
            }
            BuiltApiType::MapGet => {
                let Some((left, left_kind)) = &call_site.left else {
                    return src_nodes;
                };
                let Some(element) = ctx.pag_mut().get_or_clone_pag_container_field_node(base_pt, class_name) else {
                    return src_nodes;
                };
                let left_node = ctx.get_or_new_node(cid, *left_kind, left.clone(), call_site.call_stmt);
                ctx.add_edge(element, left_node, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(element);
            }
            _ => {}
        }
        src_nodes
    }
}

#[derive(Debug, Default)]
pub struct SdkPlugin {
    fake_return_value_ids: std::collections::HashMap<(u32, ContextId), u32>,
    fake_array_value_ids: std::collections::HashMap<(u32, ContextId), u32>,
    next_fake_value_id: u32,
}

impl SdkPlugin {
    pub fn new() -> Self {
        Self {
            fake_return_value_ids: std::collections::HashMap::new(),
            fake_array_value_ids: std::collections::HashMap::new(),
            next_fake_value_id: 1_600_000_000,
        }
    }

    fn fake_return_value(&mut self, func_id: u32, callee_cid: ContextId) -> u32 {
        Self::cached_value(&mut self.fake_return_value_ids, &mut self.next_fake_value_id, func_id, callee_cid)
    }

    fn fake_array_value(&mut self, func_id: u32, callee_cid: ContextId) -> u32 {
        Self::cached_value(&mut self.fake_array_value_ids, &mut self.next_fake_value_id, func_id, callee_cid)
    }

    fn cached_value(cache: &mut std::collections::HashMap<(u32, ContextId), u32>, next: &mut u32, func_id: u32, callee_cid: ContextId) -> u32 {
        if let Some(value_id) = cache.get(&(func_id, callee_cid)) {
            return *value_id;
        }
        let value_id = *next;
        *next = next.wrapping_add(1);
        cache.insert((func_id, callee_cid), value_id);
        value_id
    }
}

impl PagPlugin for SdkPlugin {
    fn name(&self) -> &'static str {
        "SdkPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && callee.is_sdk && call_site.method_type == BuiltApiType::NotBuiltIn
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, _base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(sdk) = &call_site.sdk else {
            return Vec::new();
        };
        let mut src_nodes = Vec::new();
        let fake_value = match &sdk.return_kind {
            SdkReturnKind::None => None,
            SdkReturnKind::Class => Some(PagValue::NewExpr {
                value_id: self.fake_return_value(call_site.callee_func_id, cid),
            }),
            SdkReturnKind::Array { collections_create } => {
                if *collections_create {
                    Some(PagValue::NewArrayExpr {
                        value_id: self.fake_array_value(call_site.callee_func_id, cid),
                    })
                } else {
                    None
                }
            }
            SdkReturnKind::Union { class } => {
                if class.is_some() {
                    Some(PagValue::NewExpr {
                        value_id: self.fake_return_value(call_site.callee_func_id, cid),
                    })
                } else {
                    None
                }
            }
            SdkReturnKind::Generic { make_observed, first_arg_is_class } => {
                if *make_observed && *first_arg_is_class {
                    Some(PagValue::NewExpr {
                        value_id: self.fake_return_value(call_site.callee_func_id, cid),
                    })
                } else {
                    None
                }
            }
        };
        if let (Some(new_expr), Some((left, left_kind))) = (fake_value, &call_site.left) {
            let src = ctx.get_or_new_node(cid, PagNodeKind::HeapObj, new_expr, call_site.call_stmt);
            let dst = ctx.get_or_new_node(cid, *left_kind, left.clone(), call_site.call_stmt);
            ctx.add_edge(src, dst, PagEdgeKind::Address, call_site.call_stmt);
            src_nodes.push(src);
        }
        for binding in &sdk.params {
            let dst = ctx.get_or_new_node(cid, PagNodeKind::LocalVar, binding.param.clone(), call_site.call_stmt);
            if let Some(node) = ctx.pag_mut().get_node_mut(dst) {
                if let PagNodeData::Local(data) = &mut node.data {
                    data.sdk_param = true;
                    data.related_dyn_call_sites.insert(binding.dyn_call_site);
                }
            }
            let src = ctx.get_or_new_node(cid, classify_node_kind(&binding.arg, false, false, false), binding.arg.clone(), call_site.call_stmt);
            ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
            src_nodes.push(src);
        }
        src_nodes
    }
}

#[derive(Debug, Default)]
pub struct FunctionPlugin;

impl FunctionPlugin {
    pub fn new() -> Self {
        Self
    }
}

impl PagPlugin for FunctionPlugin {
    fn name(&self) -> &'static str {
        "FunctionPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && matches!(call_site.method_type, BuiltApiType::FunctionCall | BuiltApiType::FunctionApply | BuiltApiType::FunctionBind)
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = &call_site.function else {
            return Vec::new();
        };
        let callee_cid = ctx.select_context(cid, call_site.call_stmt, call_site.callee_func_id, base_pt as i32);
        match info.kind {
            FunctionMethodKind::Call | FunctionMethodKind::Apply => {
                let mut src_nodes = Vec::new();
                ctx.enqueue_callee(callee_cid, call_site.callee_func_id);
                let (args, offset) = if info.kind == FunctionMethodKind::Call {
                    (info.args.as_slice(), 1)
                } else {
                    (info.apply_args.as_slice(), 0)
                };
                src_nodes.extend(ctx.add_call_param_edges(&info.params, args, cid, callee_cid, offset, call_site.call_stmt));
                if !info.this_is_null {
                    if let (Some(this_arg), Some(this_ref)) = (&info.this_arg, &info.this_ref) {
                        if let Some(node) = ctx.add_this_call_edge(cid, this_arg, callee_cid, this_ref) {
                            src_nodes.push(node);
                        }
                    }
                }
                src_nodes
            }
            FunctionMethodKind::Bind => {
                let Some(clone) = ctx.pag_mut().get_or_clone_pag_func_node(base_pt) else {
                    return Vec::new();
                };
                if let Some((left, left_kind)) = &info.bind_left {
                    let dst = ctx.get_or_new_node(cid, *left_kind, left.clone(), call_site.call_stmt);
                    ctx.add_edge(clone, dst, PagEdgeKind::Copy, call_site.call_stmt);
                }
                if let Some(node) = ctx.pag_mut().get_node_mut(clone) {
                    if let PagNodeData::Func(func) = &mut node.data {
                        if let Some(this_pt) = info.bind_this_pt {
                            func.this_pt = Some(this_pt);
                        }
                        func.origin_call_site = Some(call_site.call_stmt as i32);
                        func.args_offset = 1;
                        func.origin_cid = Some(cid);
                    }
                }
                vec![clone]
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct StoragePlugin {
    storage_property_values: std::collections::HashMap<(StorageType, String), PagValue>,
    next_property_value_id: u32,
}

impl StoragePlugin {
    pub fn new() -> Self {
        Self {
            storage_property_values: std::collections::HashMap::new(),
            next_property_value_id: 1_700_000_000,
        }
    }

    fn property_value(&mut self, storage: StorageType, property_name: &str) -> PagValue {
        let key = (storage, property_name.to_string());
        if let Some(value) = self.storage_property_values.get(&key) {
            return value.clone();
        }
        let name = match storage {
            StorageType::AppStorage => format!("AppStorage.{property_name}"),
            StorageType::LocalStorage => format!("LocalStorage.{property_name}"),
            _ => property_name.to_string(),
        };
        let value = PagValue::Local {
            value_id: self.next_property_value_id,
            name,
        };
        self.next_property_value_id = self.next_property_value_id.wrapping_add(1);
        self.storage_property_values.insert(key, value.clone());
        value
    }

    fn property_node(&mut self, ctx: &mut dyn PluginContext, storage: StorageType, property_name: &str, stmt: u32) -> PagNodeId {
        let value = self.property_value(storage, property_name);
        ctx.get_or_new_node(-1, PagNodeKind::LocalVar, value, stmt)
    }

    #[allow(clippy::too_many_arguments)]
    fn add_property_link_edge(
        &self,
        ctx: &mut dyn PluginContext,
        property_node: PagNodeId,
        storage_obj: &PagValue,
        cid: ContextId,
        stmt: u32,
        edge_kind: StorageLinkEdgeType,
        src_nodes: &mut Vec<PagNodeId>,
    ) {
        let obj_node = ctx.get_or_new_node(cid, classify_node_kind(storage_obj, false, false, false), storage_obj.clone(), stmt);
        match edge_kind {
            StorageLinkEdgeType::Property2Local => {
                ctx.add_edge(property_node, obj_node, PagEdgeKind::Copy, stmt);
                src_nodes.push(property_node);
            }
            StorageLinkEdgeType::Local2Property => {
                ctx.add_edge(obj_node, property_node, PagEdgeKind::Copy, stmt);
                src_nodes.push(obj_node);
            }
            StorageLinkEdgeType::TwoWay => {
                ctx.add_edge(property_node, obj_node, PagEdgeKind::Copy, stmt);
                ctx.add_edge(obj_node, property_node, PagEdgeKind::Copy, stmt);
                src_nodes.push(property_node);
                src_nodes.push(obj_node);
            }
        }
    }

    fn set_storage_link(&self, ctx: &mut dyn PluginContext, node: PagNodeId, storage: StorageType, property_name: &str) {
        if let Some(node) = ctx.pag_mut().get_node_mut(node) {
            if let PagNodeData::Local(data) = &mut node.data {
                let storage_name = match storage {
                    StorageType::AppStorage => "AppStorage",
                    StorageType::LocalStorage => "LocalStorage",
                    _ => "SubscribedAbstractProperty",
                };
                data.storage_link = Some((storage_name.to_string(), property_name.to_string()));
            }
        }
    }

    fn left_node(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId) -> Option<PagNodeId> {
        let (left, left_kind) = call_site.left.as_ref()?;
        Some(ctx.get_or_new_node(cid, *left_kind, left.clone(), call_site.call_stmt))
    }
}

impl PagPlugin for StoragePlugin {
    fn name(&self) -> &'static str {
        "StoragePlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && call_site.storage.as_ref().map(|info| info.storage_type != StorageType::Undefined).unwrap_or(false)
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, _base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = call_site.storage.clone() else {
            return Vec::new();
        };
        let mut src_nodes = Vec::new();
        match info.api {
            StorageApi::SetOrCreate => {
                let Some(property_name) = &info.property_name else {
                    return src_nodes;
                };
                let property_node = self.property_node(ctx, StorageType::AppStorage, property_name, call_site.call_stmt);
                if info.storage_type == StorageType::AppStorage {
                    if let Some(storage_obj) = &info.storage_obj {
                        if info.storage_obj_is_class {
                            self.add_property_link_edge(ctx, property_node, storage_obj, cid, call_site.call_stmt, StorageLinkEdgeType::Local2Property, &mut src_nodes);
                        }
                    }
                }
            }
            StorageApi::Link => {
                let Some(property_name) = &info.property_name else {
                    return src_nodes;
                };
                let property_node = self.property_node(ctx, StorageType::AppStorage, property_name, call_site.call_stmt);
                let Some(linked_node) = self.left_node(ctx, call_site, cid) else {
                    return src_nodes;
                };
                if info.storage_type == StorageType::AppStorage {
                    self.set_storage_link(ctx, linked_node, StorageType::AppStorage, property_name);
                    ctx.add_edge(property_node, linked_node, PagEdgeKind::Copy, call_site.call_stmt);
                    ctx.add_edge(linked_node, property_node, PagEdgeKind::Copy, call_site.call_stmt);
                    src_nodes.push(property_node);
                    src_nodes.push(linked_node);
                }
            }
            StorageApi::Prop => {
                let Some(property_name) = &info.property_name else {
                    return src_nodes;
                };
                let property_node = self.property_node(ctx, StorageType::AppStorage, property_name, call_site.call_stmt);
                let Some(proped_node) = self.left_node(ctx, call_site, cid) else {
                    return src_nodes;
                };
                if info.storage_type == StorageType::AppStorage {
                    self.set_storage_link(ctx, proped_node, StorageType::AppStorage, property_name);
                    ctx.add_edge(property_node, proped_node, PagEdgeKind::Copy, call_site.call_stmt);
                    src_nodes.push(property_node);
                }
            }
            StorageApi::Set => {
                if info.base_is_storage_linked {
                    if let Some(base) = &info.base {
                        let base_node = ctx.get_or_new_node(cid, classify_node_kind(base, false, false, false), base.clone(), call_site.call_stmt);
                        if let Some(arg) = info.args.first() {
                            let arg_node = ctx.get_or_new_node(cid, classify_node_kind(arg, false, false, false), arg.clone(), call_site.call_stmt);
                            ctx.add_edge(arg_node, base_node, PagEdgeKind::Copy, call_site.call_stmt);
                            src_nodes.push(arg_node);
                        }
                    }
                }
            }
            StorageApi::Get => {
                let Some(left_node) = self.left_node(ctx, call_site, cid) else {
                    return src_nodes;
                };
                if let Some(property_name) = &info.property_name {
                    let property_node = self.property_node(ctx, info.storage_type, property_name, call_site.call_stmt);
                    ctx.add_edge(property_node, left_node, PagEdgeKind::Copy, call_site.call_stmt);
                    src_nodes.push(property_node);
                } else if let Some(base) = &info.base {
                    let base_node = ctx.get_or_new_node(cid, classify_node_kind(base, false, false, false), base.clone(), call_site.call_stmt);
                    ctx.add_edge(base_node, left_node, PagEdgeKind::Copy, call_site.call_stmt);
                    src_nodes.push(base_node);
                }
            }
            StorageApi::Other => {}
        }
        src_nodes
    }
}

#[derive(Debug, Default)]
pub struct TaskPoolPlugin {
    task_obj_to_func: std::collections::HashMap<String, u32>,
    fake_return_value_ids: std::collections::HashMap<(u32, ContextId), u32>,
    next_fake_value_id: u32,
}

impl TaskPoolPlugin {
    pub fn new() -> Self {
        Self {
            task_obj_to_func: std::collections::HashMap::new(),
            fake_return_value_ids: std::collections::HashMap::new(),
            next_fake_value_id: 1_800_000_000,
        }
    }

    pub fn task_obj_to_func(&self) -> &std::collections::HashMap<String, u32> {
        &self.task_obj_to_func
    }

    fn fake_return_value(&mut self, func_id: u32, callee_cid: ContextId) -> u32 {
        if let Some(value_id) = self.fake_return_value_ids.get(&(func_id, callee_cid)) {
            return *value_id;
        }
        let value_id = self.next_fake_value_id;
        self.next_fake_value_id = self.next_fake_value_id.wrapping_add(1);
        self.fake_return_value_ids.insert((func_id, callee_cid), value_id);
        value_id
    }
}

const TASKPOOL_METHOD_NAMES: &[&str] = &["execute", "executeDelayed", "executePeriodically", "addTask", "constructor"];

impl PagPlugin for TaskPoolPlugin {
    fn name(&self) -> &'static str {
        "TaskPoolPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && call_site.taskpool.is_some() && callee.namespace.as_deref() == Some("taskpool")
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = call_site.taskpool.clone() else {
            return Vec::new();
        };
        let mut src_nodes = Vec::new();
        if info.method_name == "constructor" {
            if let (Some(task_obj), Some(task_func)) = (&info.task_obj, info.task_func) {
                self.task_obj_to_func.insert(task_obj.clone(), task_func);
            }
            return src_nodes;
        }
        if !TASKPOOL_METHOD_NAMES.contains(&info.method_name.as_str()) {
            return src_nodes;
        }
        let Some(func_index) = info.func_index else {
            return src_nodes;
        };
        let callee_cid = ctx.select_context(cid, call_site.call_stmt, call_site.callee_func_id, base_pt as i32);
        ctx.enqueue_callee(callee_cid, call_site.callee_func_id);
        if let (Some(param0), Some(func_arg)) = (&info.callee_param0, info.args.get(func_index)) {
            if !func_arg.is_constant && !func_arg.is_expression {
                let src = ctx.get_or_new_node(cid, classify_node_kind(&func_arg.value, false, false, false), func_arg.value.clone(), call_site.call_stmt);
                let dst = ctx.get_or_new_node(callee_cid, PagNodeKind::LocalVar, param0.clone(), call_site.call_stmt);
                if let Some(node) = ctx.pag_mut().get_node_mut(dst) {
                    if let PagNodeData::Local(data) = &mut node.data {
                        data.sdk_param = true;
                        if let Some(site) = info.dyn_call_site {
                            data.related_dyn_call_sites.insert(site);
                        }
                    }
                }
                ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(src);
            }
        }
        for arg in &info.args {
            if arg.is_constant || arg.is_expression {
                continue;
            }
            let src = ctx.get_or_new_node(cid, classify_node_kind(&arg.value, false, false, false), arg.value.clone(), call_site.call_stmt);
            let dst = ctx.get_or_new_node(callee_cid, classify_node_kind(&arg.value, false, false, false), arg.value.clone(), call_site.call_stmt);
            ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
            src_nodes.push(src);
        }
        if info.return_is_class {
            if let Some((left, left_kind)) = &info.left {
                let value_id = self.fake_return_value(call_site.callee_func_id, callee_cid);
                let src = ctx.get_or_new_node(callee_cid, PagNodeKind::HeapObj, PagValue::NewExpr { value_id }, call_site.call_stmt);
                let dst = ctx.get_or_new_node(callee_cid, *left_kind, left.clone(), call_site.call_stmt);
                ctx.add_edge(src, dst, PagEdgeKind::Address, call_site.call_stmt);
                src_nodes.push(src);
            }
        }
        src_nodes
    }
}

#[derive(Debug, Default)]
pub struct WorkerPlugin {
    worker_obj_to_func: std::collections::HashMap<String, u32>,
}

impl WorkerPlugin {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn worker_obj_to_func(&self) -> &std::collections::HashMap<String, u32> {
        &self.worker_obj_to_func
    }
}

impl PagPlugin for WorkerPlugin {
    fn name(&self) -> &'static str {
        "WorkerPlugin"
    }

    fn can_handle(&self, call_site: &PluginCallSite, callee: &PluginCallee) -> bool {
        callee.func_id == call_site.callee_func_id && call_site.worker.is_some() && callee.namespace.as_deref() == Some("worker")
    }

    fn process_call_site(&mut self, ctx: &mut dyn PluginContext, call_site: &PluginCallSite, cid: ContextId, base_pt: PagNodeId) -> Vec<PagNodeId> {
        let Some(info) = call_site.worker.clone() else {
            return Vec::new();
        };
        if info.method_name == "constructor" {
            if let Some((key, func_id)) = &info.register {
                self.worker_obj_to_func.insert(key.clone(), *func_id);
            }
            return Vec::new();
        }
        if info.method_name != "postMessage" && info.method_name != "postMessageWithSharedSendable" {
            return Vec::new();
        }
        let mut src_nodes = Vec::new();
        for target in &info.targets {
            let callee_cid = ctx.select_context(cid, call_site.call_stmt, target.func_id, base_pt as i32);
            ctx.enqueue_callee(callee_cid, target.func_id);
            if let (Some(data_arg), Some((left, left_kind))) = (&info.data_arg, &target.data_left) {
                let src = ctx.get_or_new_node(cid, classify_node_kind(data_arg, false, false, false), data_arg.clone(), call_site.call_stmt);
                let dst = ctx.get_or_new_node(callee_cid, *left_kind, left.clone(), call_site.call_stmt);
                ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(src);
            }
        }
        src_nodes
    }
}

pub fn default_plugin_manager() -> PluginManager {
    let mut manager = PluginManager::new();
    manager.register(Box::new(StoragePlugin::new()));
    manager.register(Box::new(TaskPoolPlugin::new()));
    manager.register(Box::new(WorkerPlugin::new()));
    manager.register(Box::new(FunctionPlugin::new()));
    manager.register(Box::new(SdkPlugin::new()));
    manager.register(Box::new(ContainerPlugin::new()));
    manager
}

#[cfg(test)]
mod tests {
    use super::{ContainerPlugin, PagPlugin, PluginCallSite, PluginCallee, PluginManager, default_plugin_manager};
    use crate::graph::pta::pag::{ContainerNodeData, Pag, PagEdgeKind, PagNodeData, PagNodeId, PagNodeKind, PagValue};
    use crate::graph::pta::pag_builder::PagBuilder;
    use crate::graph::pta::pts_ds::PtsCollectionType;
    use crate::graph::pta::utils::BuiltApiType;

    fn container_pag() -> (Pag, PagNodeId) {
        let mut pag = Pag::new(PtsCollectionType::Set);
        let container = pag.add_node_with(
            PagNodeKind::HeapObj,
            Some(0),
            PagValue::NewArrayExpr { value_id: 1 },
            None,
            PagNodeData::Container(ContainerNodeData {
                class_name: "lib.es5.d.ts: Array".to_string(),
                element_node: None,
            }),
        );
        (pag, container)
    }

    fn call_site(method_type: BuiltApiType, args: Vec<PagValue>, left: Option<(PagValue, PagNodeKind)>) -> PluginCallSite {
        PluginCallSite {
            callee_func_id: 9,
            call_stmt: 20,
            base: Some(PagValue::Local { value_id: 1, name: "arr".to_string() }),
            args,
            left,
            method_type,
            foreach: None,
            sdk: None,
            function: None,
            storage: None,
            taskpool: None,
            worker: None,
        }
    }

    fn callee() -> PluginCallee {
        PluginCallee {
            func_id: 9,
            is_sdk: true,
            is_static: false,
            namespace: None,
        }
    }

    fn local(value_id: u32, name: &str) -> PagValue {
        PagValue::Local { value_id, name: name.to_string() }
    }

    #[test]
    fn manager_dispatches_to_the_first_matching_plugin() {
        let mut manager = default_plugin_manager();
        assert_eq!(
            manager.names(),
            vec!["StoragePlugin", "TaskPoolPlugin", "WorkerPlugin", "FunctionPlugin", "SdkPlugin", "ContainerPlugin"]
        );
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let result = manager.process_call_site(&mut builder, &call_site(BuiltApiType::ArrayPush, vec![local(2, "x")], None), &callee(), 0, container);
        assert!(result.handled);
        assert_eq!(result.src_nodes.len(), 1);
        assert_eq!(builder.pag().edges().len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy);
    }

    #[test]
    fn manager_ignores_plugins_when_nothing_matches() {
        let mut manager = default_plugin_manager();
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let non_sdk = super::PluginCallee {
            func_id: 9,
            is_sdk: false,
            is_static: false,
            namespace: None,
        };
        let result = manager.process_call_site(&mut builder, &call_site(BuiltApiType::NotBuiltIn, Vec::new(), None), &non_sdk, 0, container);
        assert!(!result.handled);
        assert!(result.src_nodes.is_empty());
        assert_eq!(builder.pag().edges().len(), 0);
    }

    #[test]
    fn array_push_and_set_add_copy_their_first_argument_into_the_element_node() {
        for method_type in [BuiltApiType::ArrayPush, BuiltApiType::SetAdd] {
            let (pag, container) = container_pag();
            let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
            let mut plugin = ContainerPlugin::new();
            let nodes = plugin.process_call_site(&mut builder, &call_site(method_type, vec![local(2, "x")], None), 0, container);
            assert_eq!(nodes.len(), 1);
            assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy);
            assert_eq!(builder.pag().edges()[0].src, nodes[0]);
        }
    }

    #[test]
    fn map_set_uses_the_value_argument_and_map_get_uses_the_left_operand() {
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = ContainerPlugin::new();
        let nodes = plugin.process_call_site(&mut builder, &call_site(BuiltApiType::MapSet, vec![local(2, "key"), local(3, "value")], None), 0, container);
        assert_eq!(nodes.len(), 1);
        let left = (local(4, "result"), PagNodeKind::LocalVar);
        let nodes = plugin.process_call_site(&mut builder, &call_site(BuiltApiType::MapGet, vec![local(2, "key")], Some(left)), 0, container);
        assert_eq!(nodes.len(), 1);
        assert_eq!(builder.pag().edges().len(), 2);
    }

    #[test]
    fn plugins_require_a_container_base_node() {
        let pag = Pag::new(PtsCollectionType::Set);
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let plain = builder.pag_mut().add_node(PagNodeKind::LocalVar, Some(0), local(1, "obj"), None);
        let mut plugin = ContainerPlugin::new();
        let nodes = plugin.process_call_site(&mut builder, &call_site(BuiltApiType::ArrayPush, vec![local(2, "x")], None), 0, plain);
        assert!(nodes.is_empty());
        assert_eq!(builder.pag().edges().len(), 0);
    }

    #[test]
    fn can_handle_requires_a_matching_callee_and_method_type() {
        let plugin = ContainerPlugin::new();
        assert!(plugin.can_handle(&call_site(BuiltApiType::ArrayPush, Vec::new(), None), &callee()));
        assert!(!plugin.can_handle(&call_site(BuiltApiType::NotBuiltIn, Vec::new(), None), &callee()));
        let other = PluginCallee {
            func_id: 7,
            is_sdk: true,
            is_static: false,
            namespace: None,
        };
        assert!(!plugin.can_handle(&call_site(BuiltApiType::ArrayPush, Vec::new(), None), &other));
    }

    #[test]
    fn manager_reports_no_plugins_when_registry_is_empty() {
        let mut manager = PluginManager::new();
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let result = manager.process_call_site(&mut builder, &call_site(BuiltApiType::ArrayPush, Vec::new(), None), &callee(), 0, container);
        assert!(!result.handled);
    }

    fn foreach_site(info: super::ForeachInfo) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::Foreach, vec![local(2, "callback")], None);
        site.foreach = Some(info);
        site
    }

    #[test]
    fn foreach_feeds_the_container_element_into_the_callback_parameter() {
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        builder.set_plugin_selector(Box::new(crate::graph::pta::context::KCallSiteContextSelector::new(2)));
        let mut plugin = ContainerPlugin::new();
        let info = super::ForeachInfo {
            callback_func_id: 30,
            container_class: "Array".to_string(),
            callback_params: vec![local(40, "lexical"), super::PagValue::Parameter { value_id: 41, index: 0 }],
            first_param_is_lexical_env: true,
        };
        let nodes = plugin.process_call_site(&mut builder, &foreach_site(info), 0, container);
        assert_eq!(nodes.len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy);
        assert_eq!(builder.pag().edges()[0].src, nodes[0]);
        let target = builder.pag().get_node(builder.pag().edges()[0].dst).expect("param node");
        assert_eq!(target.kind, PagNodeKind::Param);
        assert_eq!(target.value, super::PagValue::Parameter { value_id: 41, index: 0 });
        assert!(!builder.worklist().is_empty(), "the callback is queued");
    }

    #[test]
    fn foreach_without_an_element_parameter_builds_no_edge() {
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = ContainerPlugin::new();
        let info = super::ForeachInfo {
            callback_func_id: 30,
            container_class: "Array".to_string(),
            callback_params: vec![local(40, "lexical")],
            first_param_is_lexical_env: true,
        };
        let nodes = plugin.process_call_site(&mut builder, &foreach_site(info), 0, container);
        assert!(nodes.is_empty());
        assert_eq!(builder.pag().edges().len(), 0);
        assert!(builder.worklist().is_empty());
    }

    #[test]
    fn foreach_is_only_claimed_when_the_callback_information_is_present() {
        let plugin = ContainerPlugin::new();
        let info = super::ForeachInfo {
            callback_func_id: 30,
            container_class: "Set".to_string(),
            callback_params: Vec::new(),
            first_param_is_lexical_env: false,
        };
        assert!(plugin.can_handle(&foreach_site(info), &callee()));
        let mut plain = call_site(BuiltApiType::Foreach, Vec::new(), None);
        assert!(!plugin.can_handle(&plain, &callee()));
        plain.foreach = Some(super::ForeachInfo {
            callback_func_id: 30,
            container_class: "Set".to_string(),
            callback_params: Vec::new(),
            first_param_is_lexical_env: false,
        });
        assert!(plugin.can_handle(&plain, &callee()));
    }

    fn sdk_site(return_is_class: bool, params: Vec<super::SdkParamBinding>) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), Some((local(5, "result"), PagNodeKind::LocalVar)));
        let return_kind = if return_is_class { super::SdkReturnKind::Class } else { super::SdkReturnKind::None };
        site.sdk = Some(super::SdkInfo { return_kind, params });
        site
    }

    #[test]
    fn sdk_return_values_become_fake_heap_objects_per_context() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::SdkPlugin::new();
        let nodes = plugin.process_call_site(&mut builder, &sdk_site(true, Vec::new()), 0, 1);
        assert_eq!(nodes.len(), 1);
        let edge = &builder.pag().edges()[0];
        assert_eq!(edge.kind, PagEdgeKind::Address);
        assert_eq!(edge.src, nodes[0]);
        let again = plugin.process_call_site(&mut builder, &sdk_site(true, Vec::new()), 0, 1);
        assert_eq!(again, nodes, "the fake heap object is cached per (callee, context)");
    }

    #[test]
    fn sdk_function_typed_arguments_become_parameter_nodes() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::SdkPlugin::new();
        let binding = super::SdkParamBinding {
            arg: local(7, "callback"),
            param: local(8, "cb"),
            dyn_call_site: super::DynCallSiteKey { caller: 1, stmt: 20 },
        };
        let nodes = plugin.process_call_site(&mut builder, &sdk_site(false, vec![binding.clone()]), 0, 1);
        assert_eq!(nodes.len(), 1);
        let edge = &builder.pag().edges()[0];
        assert_eq!(edge.kind, PagEdgeKind::Copy);
        let param_node = builder.pag().get_node(edge.dst).expect("param node");
        match &param_node.data {
            PagNodeData::Local(data) => {
                assert!(data.sdk_param);
                assert!(data.related_dyn_call_sites.contains(&binding.dyn_call_site));
            }
            _ => panic!("expected local data"),
        }
    }

    #[test]
    fn sdk_plugin_claims_only_unknown_sdk_calls() {
        let plugin = super::SdkPlugin::new();
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), None);
        site.sdk = Some(super::SdkInfo::default());
        assert!(plugin.can_handle(&site, &callee()));
        assert!(!plugin.can_handle(&call_site(BuiltApiType::ArrayPush, Vec::new(), None), &callee()));
        let non_sdk = super::PluginCallee {
            func_id: 9,
            is_sdk: false,
            is_static: false,
            namespace: None,
        };
        assert!(!plugin.can_handle(&site, &non_sdk));
    }

    #[test]
    fn manager_routes_unknown_sdk_calls_to_the_sdk_plugin() {
        let mut manager = super::default_plugin_manager();
        assert_eq!(
            manager.names(),
            vec!["StoragePlugin", "TaskPoolPlugin", "WorkerPlugin", "FunctionPlugin", "SdkPlugin", "ContainerPlugin"]
        );
        let (pag, container) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), Some((local(5, "result"), PagNodeKind::LocalVar)));
        site.sdk = Some(super::SdkInfo {
            return_kind: super::SdkReturnKind::Class,
            params: Vec::new(),
        });
        let result = manager.process_call_site(&mut builder, &site, &callee(), 0, container);
        assert!(result.handled);
        assert_eq!(result.src_nodes.len(), 1);
        assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Address);
    }

    fn sdk_site_with(kind: super::SdkReturnKind) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), Some((local(5, "result"), PagNodeKind::LocalVar)));
        site.sdk = Some(super::SdkInfo {
            return_kind: kind,
            params: Vec::new(),
        });
        site
    }

    #[test]
    fn sdk_array_returns_need_the_collections_create_call() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::SdkPlugin::new();
        let nodes = plugin.process_call_site(&mut builder, &sdk_site_with(super::SdkReturnKind::Array { collections_create: true }), 0, 1);
        assert_eq!(nodes.len(), 1);
        let node = builder.pag().get_node(nodes[0]).expect("array node");
        assert!(matches!(node.value, PagValue::NewArrayExpr { .. }));
        let again = plugin.process_call_site(&mut builder, &sdk_site_with(super::SdkReturnKind::Array { collections_create: true }), 0, 1);
        assert_eq!(again, nodes, "array fakes are cached separately");
        let none = plugin.process_call_site(&mut builder, &sdk_site_with(super::SdkReturnKind::Array { collections_create: false }), 0, 1);
        assert!(none.is_empty());
    }

    #[test]
    fn sdk_union_returns_use_the_class_member() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::SdkPlugin::new();
        let nodes = plugin.process_call_site(&mut builder, &sdk_site_with(super::SdkReturnKind::Union { class: Some("Foo".to_string()) }), 0, 1);
        assert_eq!(nodes.len(), 1);
        let none = plugin.process_call_site(&mut builder, &sdk_site_with(super::SdkReturnKind::Union { class: None }), 0, 1);
        assert!(none.is_empty());
    }

    #[test]
    fn sdk_generic_returns_only_apply_to_make_observed_class_arguments() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::SdkPlugin::new();
        let nodes = plugin.process_call_site(
            &mut builder,
            &sdk_site_with(super::SdkReturnKind::Generic {
                make_observed: true,
                first_arg_is_class: true,
            }),
            0,
            1,
        );
        assert_eq!(nodes.len(), 1);
        let not_observed = plugin.process_call_site(
            &mut builder,
            &sdk_site_with(super::SdkReturnKind::Generic {
                make_observed: false,
                first_arg_is_class: true,
            }),
            0,
            1,
        );
        assert!(not_observed.is_empty());
        let not_class = plugin.process_call_site(
            &mut builder,
            &sdk_site_with(super::SdkReturnKind::Generic {
                make_observed: true,
                first_arg_is_class: false,
            }),
            0,
            1,
        );
        assert!(not_class.is_empty());
    }

    fn arg(value_id: u32, name: &str) -> crate::graph::pta::pag_builder::CallArg {
        crate::graph::pta::pag_builder::CallArg {
            value: local(value_id, name),
            kind: PagNodeKind::LocalVar,
            is_constant: false,
            is_expression: false,
        }
    }

    fn function_site(kind: super::FunctionMethodKind, info: super::FunctionInfo) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::FunctionCall, Vec::new(), None);
        site.function = Some(super::FunctionInfo { kind, ..info });
        site
    }

    fn function_info(kind: super::FunctionMethodKind) -> super::FunctionInfo {
        super::FunctionInfo {
            kind,
            params: vec![super::PagValue::Parameter { value_id: 90, index: 0 }],
            args: vec![arg(2, "real")],
            apply_args: Vec::new(),
            this_arg: Some(local(1, "thisArg")),
            this_is_null: false,
            bind_left: None,
            bind_this_pt: None,
            this_ref: Some(local(91, "this")),
        }
    }

    #[test]
    fn function_call_passes_arguments_after_the_this_argument() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::FunctionPlugin::new();
        let info = function_info(super::FunctionMethodKind::Call);
        let site = function_site(super::FunctionMethodKind::Call, info);
        let this_local = local(1, "thisArg");
        builder.pag_mut().get_or_new_node(0, PagNodeKind::LocalVar, this_local.clone(), None);
        let nodes = plugin.process_call_site(&mut builder, &site, 0, 1);
        assert!(!nodes.is_empty());
        assert!(!builder.worklist().is_empty());
        assert!(!builder.pag().edges().is_empty());
    }

    #[test]
    fn function_apply_uses_the_pre_resolved_array_values() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::FunctionPlugin::new();
        let mut info = function_info(super::FunctionMethodKind::Apply);
        info.apply_args = vec![arg(3, "element")];
        let site = function_site(super::FunctionMethodKind::Apply, info);
        builder.pag_mut().get_or_new_node(0, PagNodeKind::LocalVar, local(1, "thisArg"), None);
        let nodes = plugin.process_call_site(&mut builder, &site, 0, 1);
        assert!(!nodes.is_empty());
        assert!(builder.pag().edges().iter().any(|edge| edge.kind == PagEdgeKind::Copy));
    }

    #[test]
    fn function_bind_clones_the_function_node_and_records_the_binding() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::FunctionPlugin::new();
        let base = builder.pag_mut().add_node(
            PagNodeKind::Function,
            Some(0),
            PagValue::Function {
                value_id: 1,
                signature_key: "f".to_string(),
            },
            None,
        );
        let mut info = function_info(super::FunctionMethodKind::Bind);
        info.bind_left = Some((local(4, "bound"), PagNodeKind::LocalVar));
        info.bind_this_pt = Some(base);
        let site = function_site(super::FunctionMethodKind::Bind, info);
        let nodes = plugin.process_call_site(&mut builder, &site, 0, base);
        assert_eq!(nodes.len(), 1);
        let clone = builder.pag().get_node(nodes[0]).expect("clone");
        assert_eq!(clone.cloned_from, Some(base));
        match &clone.data {
            PagNodeData::Func(func) => {
                assert_eq!(func.origin_call_site, Some(20));
                assert_eq!(func.args_offset, 1);
                assert_eq!(func.origin_cid, Some(0));
                assert_eq!(func.this_pt, Some(base));
            }
            _ => panic!("expected function data"),
        }
        assert!(builder.pag().edges().iter().any(|edge| edge.kind == PagEdgeKind::Copy));
    }

    #[test]
    fn function_plugin_claims_only_function_method_types() {
        let plugin = super::FunctionPlugin::new();
        assert!(plugin.can_handle(&call_site(BuiltApiType::FunctionCall, Vec::new(), None), &callee()));
        assert!(plugin.can_handle(&call_site(BuiltApiType::FunctionBind, Vec::new(), None), &callee()));
        assert!(!plugin.can_handle(&call_site(BuiltApiType::NotBuiltIn, Vec::new(), None), &callee()));
    }

    fn storage_info(api: super::StorageApi, storage_type: super::StorageType) -> super::StorageInfo {
        super::StorageInfo {
            storage_type,
            api,
            property_name: None,
            storage_obj: None,
            storage_obj_is_class: false,
            base: None,
            base_is_storage_linked: false,
            args: Vec::new(),
            left: None,
        }
    }

    fn storage_site(info: super::StorageInfo) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), Some((local(5, "left"), PagNodeKind::LocalVar)));
        site.storage = Some(info);
        site
    }

    #[test]
    fn storage_set_or_create_links_the_object_into_the_property_node() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::StoragePlugin::new();
        let mut info = storage_info(super::StorageApi::SetOrCreate, super::StorageType::AppStorage);
        info.property_name = Some("PropA".to_string());
        info.storage_obj = Some(local(7, "obj"));
        info.storage_obj_is_class = true;
        let nodes = plugin.process_call_site(&mut builder, &storage_site(info), 0, 1);
        assert_eq!(nodes.len(), 1);
        let edge = &builder.pag().edges()[0];
        assert_eq!(edge.kind, PagEdgeKind::Copy);
        assert_eq!(edge.src, nodes[0], "Local2Property returns the object node");
        let property_value = local(1_700_000_000, "AppStorage.PropA");
        let property_id = builder.pag().get_nodes_by_value(&property_value).expect("property node").values().next().copied().expect("id");
        assert_eq!(edge.dst, property_id);
        let property_node = builder.pag().get_node(property_id).expect("property node");
        assert_eq!(property_node.cid, Some(-1));
        assert_eq!(property_node.value, property_value);
    }

    #[test]
    fn storage_link_connects_property_and_local_two_ways() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::StoragePlugin::new();
        let mut info = storage_info(super::StorageApi::Link, super::StorageType::AppStorage);
        info.property_name = Some("PropA".to_string());
        let nodes = plugin.process_call_site(&mut builder, &storage_site(info), 0, 1);
        assert_eq!(nodes.len(), 2);
        assert_eq!(builder.pag().edges().len(), 2);
        let linked_node = builder.pag().get_node(nodes[1]).expect("linked node");
        match &linked_node.data {
            PagNodeData::Local(data) => {
                assert_eq!(data.storage_link, Some(("AppStorage".to_string(), "PropA".to_string())));
            }
            _ => panic!("expected local data"),
        }
    }

    #[test]
    fn storage_prop_links_one_way() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::StoragePlugin::new();
        let mut info = storage_info(super::StorageApi::Prop, super::StorageType::AppStorage);
        info.property_name = Some("PropA".to_string());
        let nodes = plugin.process_call_site(&mut builder, &storage_site(info), 0, 1);
        assert_eq!(nodes.len(), 1);
        assert_eq!(builder.pag().edges().len(), 1);
        assert_eq!(builder.pag().edges()[0].src, nodes[0]);
    }

    #[test]
    fn storage_set_only_applies_to_linked_bases() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::StoragePlugin::new();
        let mut info = storage_info(super::StorageApi::Set, super::StorageType::AppStorage);
        info.base = Some(local(6, "linked"));
        info.args = vec![local(7, "value")];
        info.base_is_storage_linked = false;
        let unlinked = plugin.process_call_site(&mut builder, &storage_site(info.clone()), 0, 1);
        assert!(unlinked.is_empty());
        assert_eq!(builder.pag().edges().len(), 0);
        info.base_is_storage_linked = true;
        let linked = plugin.process_call_site(&mut builder, &storage_site(info), 0, 1);
        assert_eq!(linked.len(), 1);
        assert_eq!(builder.pag().edges().len(), 1);
    }

    #[test]
    fn storage_get_reads_from_the_property_or_the_instance_base() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::StoragePlugin::new();
        let mut info = storage_info(super::StorageApi::Get, super::StorageType::AppStorage);
        info.property_name = Some("PropA".to_string());
        let nodes = plugin.process_call_site(&mut builder, &storage_site(info), 0, 1);
        assert_eq!(nodes.len(), 1);
        let base_info = storage_info(super::StorageApi::Get, super::StorageType::SubscribedAbstractProperty);
        let with_base = super::StorageInfo {
            base: Some(local(6, "linked")),
            ..base_info
        };
        let nodes = plugin.process_call_site(&mut builder, &storage_site(with_base), 0, 1);
        assert_eq!(nodes.len(), 1);
        assert_eq!(builder.pag().edges().len(), 2);
    }

    #[test]
    fn storage_plugin_claims_only_known_storage_classes() {
        let plugin = super::StoragePlugin::new();
        let mut info = storage_info(super::StorageApi::Get, super::StorageType::AppStorage);
        info.property_name = Some("PropA".to_string());
        assert!(plugin.can_handle(&storage_site(info), &callee()));
        let mut undefined = storage_site(storage_info(super::StorageApi::Get, super::StorageType::Undefined));
        undefined.storage = Some(super::StorageInfo {
            storage_type: super::StorageType::Undefined,
            ..storage_info(super::StorageApi::Get, super::StorageType::Undefined)
        });
        assert!(!plugin.can_handle(&undefined, &callee()));
    }

    fn ns_callee(namespace: &str) -> super::PluginCallee {
        super::PluginCallee {
            func_id: 9,
            is_sdk: true,
            is_static: false,
            namespace: Some(namespace.to_string()),
        }
    }

    fn taskpool_info(name: &str) -> super::TaskPoolInfo {
        super::TaskPoolInfo {
            method_name: name.to_string(),
            func_index: Some(0),
            args: vec![arg(2, "task")],
            callee_param0: Some(super::PagValue::Parameter { value_id: 50, index: 0 }),
            left: None,
            return_is_class: false,
            dyn_call_site: None,
            task_obj: None,
            task_func: None,
        }
    }

    fn taskpool_site(info: super::TaskPoolInfo) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), None);
        site.taskpool = Some(info);
        site
    }

    #[test]
    fn taskpool_execute_passes_the_task_function_into_the_callee_parameter() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::TaskPoolPlugin::new();
        let nodes = plugin.process_call_site(&mut builder, &taskpool_site(taskpool_info("execute")), 0, 1);
        assert!(!nodes.is_empty());
        assert!(!builder.worklist().is_empty(), "the taskpool callee is queued");
        let param_edges = builder.pag().edges().iter().filter(|edge| edge.kind == PagEdgeKind::Copy && edge.src == nodes[0]).count();
        assert_eq!(param_edges, 2, "one edge into the parameter node and one into the callee copy");
    }

    #[test]
    fn taskpool_constructor_registers_the_task_object() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::TaskPoolPlugin::new();
        let mut info = taskpool_info("constructor");
        info.task_obj = Some("taskObj".to_string());
        info.task_func = Some(42);
        let nodes = plugin.process_call_site(&mut builder, &taskpool_site(info), 0, 1);
        assert!(nodes.is_empty());
        assert_eq!(plugin.task_obj_to_func().get("taskObj"), Some(&42));
    }

    #[test]
    fn taskpool_plugin_claims_only_the_taskpool_namespace() {
        let plugin = super::TaskPoolPlugin::new();
        assert!(plugin.can_handle(&taskpool_site(taskpool_info("execute")), &ns_callee("taskpool")));
        assert!(!plugin.can_handle(&taskpool_site(taskpool_info("execute")), &ns_callee("worker")));
        assert!(!plugin.can_handle(&call_site(BuiltApiType::NotBuiltIn, Vec::new(), None), &ns_callee("taskpool")));
    }

    fn worker_site(info: super::WorkerInfo) -> PluginCallSite {
        let mut site = call_site(BuiltApiType::NotBuiltIn, Vec::new(), None);
        site.worker = Some(info);
        site
    }

    #[test]
    fn worker_post_message_feeds_the_payload_into_the_data_local() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::WorkerPlugin::new();
        let info = super::WorkerInfo {
            method_name: "postMessage".to_string(),
            data_arg: Some(local(3, "data")),
            targets: vec![super::WorkerTarget {
                func_id: 30,
                data_left: Some((local(4, "payload"), PagNodeKind::LocalVar)),
            }],
            register: None,
        };
        let nodes = plugin.process_call_site(&mut builder, &worker_site(info), 0, 1);
        assert_eq!(nodes.len(), 1);
        let edge = &builder.pag().edges()[0];
        assert_eq!(edge.kind, PagEdgeKind::Copy);
        assert_eq!(edge.src, nodes[0]);
        assert!(!builder.worklist().is_empty(), "the worker onmessage function is queued");
    }

    #[test]
    fn worker_constructor_registers_the_worker_object() {
        let (pag, _) = container_pag();
        let mut builder = PagBuilder::new(pag, crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
        let mut plugin = super::WorkerPlugin::new();
        let info = super::WorkerInfo {
            method_name: "constructor".to_string(),
            data_arg: None,
            targets: Vec::new(),
            register: Some(("workerObj".to_string(), 55)),
        };
        assert!(plugin.process_call_site(&mut builder, &worker_site(info), 0, 1).is_empty());
        assert_eq!(plugin.worker_obj_to_func().get("workerObj"), Some(&55));
    }

    #[test]
    fn worker_plugin_claims_only_the_worker_namespace() {
        let plugin = super::WorkerPlugin::new();
        let info = super::WorkerInfo {
            method_name: "postMessage".to_string(),
            data_arg: None,
            targets: Vec::new(),
            register: None,
        };
        assert!(plugin.can_handle(&worker_site(info), &ns_callee("worker")));
        assert!(!plugin.can_handle(
            &worker_site(super::WorkerInfo {
                method_name: "postMessage".to_string(),
                data_arg: None,
                targets: Vec::new(),
                register: None,
            }),
            &ns_callee("taskpool")
        ));
    }
}
