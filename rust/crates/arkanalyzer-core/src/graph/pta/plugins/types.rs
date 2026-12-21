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

use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::utils::BuiltApiType;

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
    pub return_type_name: Option<String>,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginResult {
    pub handled: bool,
    pub src_nodes: Vec<PagNodeId>,
    pub enqueued: Vec<(ContextId, u32)>,
}
