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
use super::model::CalleeInfo;
use super::model::InvokeCallSite;
use crate::graph::call_graph::{CallGraph, CallGraphNodeKind};
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::CallSiteKey;
use crate::graph::pta::pag::DynCallSiteKey;
use crate::graph::pta::pag::PagNode;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;

pub trait DynamicCallSink {
    fn add_call_edge(&mut self, caller_id: i32, callee_id: u32, stmt: u32);
    fn detect_reachable(&self, from: u32, to: i32) -> bool;
}

pub trait StaticCalleeProvider {
    fn callee_info(&self, func_id: u32) -> Option<CalleeInfo>;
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
#[doc(alias = "getDynamicCallee")]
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
