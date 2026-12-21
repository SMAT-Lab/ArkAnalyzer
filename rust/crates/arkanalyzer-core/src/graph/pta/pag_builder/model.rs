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

use super::PagBuilder;
use super::ports::CallGraphQueries;
use super::ports::ContextSelection;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::CallSiteKey;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::utils::BuiltApiType;

pub const GLOBAL_THIS_NAME: &str = "globalThis";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CSFuncID {
    pub cid: i32,
    pub func_id: u32,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignStmtShape {
    pub left: StmtOperand,
    pub right: StmtOperand,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownDynamicCallInput {
    pub key: DynCallSiteKey,
    pub caller_func_id: i32,
    pub caller_cid: ContextId,
    pub invoke_signature: u32,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FuncStmt {
    Assign(AssignStmtInfo),
    Invoke { stmt: u32 },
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPluginCall {
    pub caller_cid: ContextId,
    pub callee_func_id: u32,
    pub callee_is_sdk: bool,
    pub call: StaticCallSite,
    pub base: Option<PagValue>,
    pub method_type: BuiltApiType,
}

pub struct ReachabilityContext<'a> {
    pub ctx: &'a mut dyn ContextSelection,
    pub queries: &'a dyn CallGraphQueries,
    #[allow(clippy::type_complexity)]
    pub calls_for: &'a dyn Fn(&CallSiteKey) -> Option<(StaticCallSite, CalleeInfo)>,
    #[allow(clippy::type_complexity)]
    pub closures: Option<&'a dyn Fn(&PagValue) -> Vec<u32>>,
    #[allow(clippy::type_complexity)]
    pub after_build: Option<&'a dyn Fn(&mut PagBuilder, u32, ContextId)>,
}

pub struct FuncQuery<'a> {
    pub src_func_of: &'a dyn Fn(&PagValue) -> Option<u32>,
    pub stmts_for: &'a dyn Fn(u32) -> Vec<FuncStmt>,
}

pub struct CallContext<'a> {
    pub ctx: &'a mut dyn ContextSelection,
    pub queries: &'a dyn CallGraphQueries,
}

impl CSFuncID {
    pub fn new(cid: i32, func_id: u32) -> Self {
        Self { cid, func_id }
    }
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

    pub(super) fn is_local(&self) -> bool {
        matches!(self, StmtOperand::Local { .. })
    }

    pub(super) fn is_instance_field(&self) -> bool {
        matches!(self, StmtOperand::InstanceField { .. })
    }

    pub(super) fn is_static_field(&self) -> bool {
        matches!(self, StmtOperand::StaticField { .. })
    }

    pub(super) fn is_array_ref(&self) -> bool {
        matches!(self, StmtOperand::ArrayRef)
    }

    pub(super) fn is_field_ref(&self) -> bool {
        self.is_instance_field() || self.is_static_field()
    }

    pub(super) fn is_function_type(&self) -> bool {
        match self {
            StmtOperand::Local { is_function_type, .. }
            | StmtOperand::InstanceField { is_function_type }
            | StmtOperand::StaticField { is_function_type }
            | StmtOperand::ClosureField { is_function_type } => *is_function_type,
            _ => false,
        }
    }

    pub(super) fn has_declaring_stmt(&self) -> bool {
        match self {
            StmtOperand::Local { has_declaring_stmt, .. } => *has_declaring_stmt,
            _ => true,
        }
    }

    pub(super) fn is_global_this(&self) -> bool {
        match self {
            StmtOperand::Local { name, .. } => name == GLOBAL_THIS_NAME,
            _ => false,
        }
    }
}

impl AssignStmtShape {
    pub fn new(left: StmtOperand, right: StmtOperand) -> Self {
        Self { left, right }
    }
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

    pub(super) fn rhs_is_constant(&self) -> bool {
        matches!(self.shape.right, StmtOperand::Constant)
    }
}
