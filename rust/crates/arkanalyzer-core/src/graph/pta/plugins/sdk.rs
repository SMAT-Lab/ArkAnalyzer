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
use super::types::SdkReturnKind;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag::classify_node_kind;
use crate::graph::pta::utils::BuiltApiType;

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
            SdkReturnKind::Class => Some(match &sdk.return_type_name {
                Some(type_name) => PagValue::SyntheticNewExpr {
                    value_id: self.fake_return_value(call_site.callee_func_id, cid),
                    type_name: type_name.clone(),
                },
                None => PagValue::NewExpr {
                    value_id: self.fake_return_value(call_site.callee_func_id, cid),
                },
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
            let src = ctx.get_or_new_node(crate::graph::pta::context::DUMMY_CID, PagNodeKind::HeapObj, new_expr, call_site.call_stmt);
            let dst = ctx.get_or_new_node(cid, *left_kind, left.clone(), call_site.call_stmt);
            ctx.add_edge(src, dst, PagEdgeKind::Address, call_site.call_stmt);
            src_nodes.push(src);
        }
        for binding in &sdk.params {
            let dst = ctx.get_or_new_node(crate::graph::pta::context::DUMMY_CID, PagNodeKind::LocalVar, binding.param.clone(), call_site.call_stmt);
            if let Some(PagNodeData::Local(data)) = ctx.pag_mut().get_node_mut(dst).map(|node| &mut node.data) {
                data.sdk_param = true;
                data.related_dyn_call_sites.insert(binding.dyn_call_site);
            }
            let src = ctx.get_or_new_node(cid, classify_node_kind(&binding.arg, false, false, false), binding.arg.clone(), call_site.call_stmt);
            ctx.add_edge(src, dst, PagEdgeKind::Copy, call_site.call_stmt);
            src_nodes.push(src);
        }
        src_nodes
    }
}
