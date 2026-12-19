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

//! Points-to data structures and context handling for the pointer analysis.
//!
//! The modules are hand-ported from `src/callgraph/pointerAnalysis/`; the context,
//! classifier and config layers are validated against a trace recorded from the
//! TypeScript implementation.

pub mod config;
pub mod context;
pub mod glue;
pub mod ir_adapter;
pub mod pag;
pub mod pag_builder;
pub mod plugins;
pub mod pointer_analysis;
pub mod pts_ds;
pub mod report;
pub mod stat;
pub mod utils;

pub use config::{ContextType, PointerAnalysisConfig, PtaAnalysisScale, PtaConfigError, PtaFlags};
pub use context::{
    CONTAINER_ELEMENT_CID, CallSiteRef, Context, ContextCache, ContextElemId, ContextId, ContextItem, ContextItemManager, ContextKind, ContextSelector, DUMMY_CID, EMPTY_ID, KCallSiteContextSelector,
    KFuncContextSelector, KObjContextSelector,
};
pub use glue::{
    FunctionNodeResolver, MethodAnalysis, WholeProjectAnalysis, build_alias_groups, method_func_stmts, method_param_values, method_return_values, method_return_values_with_stmts,
    pointer_analysis_for_method, pointer_analysis_for_whole_project,
};
pub use ir_adapter::IrAdapter;
pub use pag::{
    CallSiteKey, ContainerNodeData, DynCallSiteKey, EdgeSets, FieldNodeData, FuncNodeData, FuncPag, InterFuncPag, InterProceduralEdge, IntraProceduralEdge, LocalNodeData, Pag, PagEdge, PagEdgeKind,
    PagError, PagNode, PagNodeData, PagNodeId, PagNodeKind, PagValue, ThisRefNodeData, classify_node_kind, initial_data_for,
};
pub use pag_builder::{
    AssignStmtInfo, AssignStmtShape, BindOverride, CSFuncID, CallArg, CallContext, CallGraphQueries, CalleeInfo, CalleeResolver, ContextSelection, DynCallSiteInfo, DynamicCallInput, DynamicCallSink,
    EmptyCallGraphQueries, ExternalScopeResolver, ExternalScopeValue, FuncQuery, FuncStmt, GLOBAL_THIS_NAME, InvokeCallSite, PagBuilder, PendingPluginCall, PluginDispatch, ReachabilityContext,
    ReturnValue, StaticCallSite, StaticCalleeProvider, StmtOperand, UnknownCalleeResolver, UnknownDynamicCallInput, UnknownDynamicHandler, get_dynamic_callee, get_edge_kind_for_assign_stmt,
    real_this_local, source_from_external_scope, stmt_is_copy_kind, stmt_is_create_address_obj, stmt_is_read_kind, stmt_is_write_kind,
};
pub use plugins::{
    ContainerPlugin, ForeachInfo, FunctionInfo, FunctionMethodKind, FunctionPlugin, PagPlugin, PluginCallSite, PluginCallee, PluginContext, PluginManager, PluginResult, SdkInfo, SdkParamBinding,
    SdkPlugin, SdkReturnKind, StorageApi, StorageInfo, StorageLinkEdgeType, StoragePlugin, StorageType, TaskPoolInfo, TaskPoolPlugin, WorkerInfo, WorkerPlugin, WorkerTarget, container_class_of,
    default_plugin_manager,
};
pub use pointer_analysis::{DynamicCallProcessor, PointerAnalysis};
pub use pts_ds::{DiffPtsData, PtsBv, PtsCollection, PtsCollectionType, PtsData, PtsIdx, PtsSet};
pub use report::{pta_report_json, pta_report_text};
pub use stat::{PagStat, PtaStat};
pub use utils::{BuiltApiType, ContainerFieldCache, container_field_signature, get_built_in_api_type, is_collection_class};
