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

use super::PagPlugin;
use super::PluginContext;
use super::types::PluginCallSite;
use super::types::PluginCallee;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::ContainerNodeData;
use crate::graph::pta::pag::Pag;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::classify_node_kind;
use crate::graph::pta::utils::BuiltApiType;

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
