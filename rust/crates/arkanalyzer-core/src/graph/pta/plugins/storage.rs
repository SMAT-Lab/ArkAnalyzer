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
use super::types::StorageApi;
use super::types::StorageLinkEdgeType;
use super::types::StorageType;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::pag::PagEdgeKind;
use crate::graph::pta::pag::PagNodeData;
use crate::graph::pta::pag::PagNodeId;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag::classify_node_kind;

#[derive(Debug, Default)]
pub struct StoragePlugin {
    storage_property_values: std::collections::HashMap<(StorageType, String), PagValue>,
    next_property_value_id: u32,
}

struct PropertyLink<'a> {
    property_node: PagNodeId,
    storage_obj: &'a PagValue,
    cid: ContextId,
    stmt: u32,
    edge_kind: StorageLinkEdgeType,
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

    fn add_property_link_edge(&self, ctx: &mut dyn PluginContext, link: &PropertyLink<'_>, src_nodes: &mut Vec<PagNodeId>) {
        let obj_node = ctx.get_or_new_node(link.cid, classify_node_kind(link.storage_obj, false, false, false), link.storage_obj.clone(), link.stmt);
        match link.edge_kind {
            StorageLinkEdgeType::Property2Local => {
                ctx.add_edge(link.property_node, obj_node, PagEdgeKind::Copy, link.stmt);
                src_nodes.push(link.property_node);
            }
            StorageLinkEdgeType::Local2Property => {
                ctx.add_edge(obj_node, link.property_node, PagEdgeKind::Copy, link.stmt);
                src_nodes.push(obj_node);
            }
            StorageLinkEdgeType::TwoWay => {
                ctx.add_edge(link.property_node, obj_node, PagEdgeKind::Copy, link.stmt);
                ctx.add_edge(obj_node, link.property_node, PagEdgeKind::Copy, link.stmt);
                src_nodes.push(link.property_node);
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
                if info.storage_type != StorageType::AppStorage || !info.storage_obj_is_class {
                    return src_nodes;
                }
                let Some(storage_obj) = &info.storage_obj else {
                    return src_nodes;
                };
                let link = PropertyLink {
                    property_node,
                    storage_obj,
                    cid,
                    stmt: call_site.call_stmt,
                    edge_kind: StorageLinkEdgeType::Local2Property,
                };
                self.add_property_link_edge(ctx, &link, &mut src_nodes);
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
                if !info.base_is_storage_linked {
                    return src_nodes;
                }
                let Some(base) = &info.base else {
                    return src_nodes;
                };
                let base_node = ctx.get_or_new_node(cid, classify_node_kind(base, false, false, false), base.clone(), call_site.call_stmt);
                let Some(arg) = info.args.first() else {
                    return src_nodes;
                };
                let arg_node = ctx.get_or_new_node(cid, classify_node_kind(arg, false, false, false), arg.clone(), call_site.call_stmt);
                ctx.add_edge(arg_node, base_node, PagEdgeKind::Copy, call_site.call_stmt);
                src_nodes.push(arg_node);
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
