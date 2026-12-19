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
    site.sdk = Some(super::SdkInfo {
        return_kind,
        return_type_name: None,
        params,
    });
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
        return_type_name: None,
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
        return_type_name: None,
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
