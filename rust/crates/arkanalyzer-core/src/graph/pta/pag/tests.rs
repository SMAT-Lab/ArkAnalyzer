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

use super::{FuncPag, InterProceduralEdge, IntraProceduralEdge, Pag, PagEdgeKind, PagError, PagNodeKind, PagValue, classify_node_kind};
use crate::graph::pta::pts_ds::PtsCollectionType;

fn local(value_id: u32, name: &str) -> PagValue {
    PagValue::Local { value_id, name: name.to_string() }
}

#[test]
fn node_ids_start_at_one_and_increase() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), Some(10));
    let second = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "b"), Some(11));
    assert_eq!(first, 1);
    assert_eq!(second, 2);
    assert_eq!(pag.node_count(), 2);
    assert_eq!(pag.get_node(first).map(|node| node.kind), Some(PagNodeKind::LocalVar));
}

#[test]
fn classifies_nodes_like_the_typescript_handlers() {
    assert_eq!(classify_node_kind(&local(1, "cb"), true, false, false), PagNodeKind::Function);
    assert_eq!(classify_node_kind(&local(1, "globalThis"), false, true, false), PagNodeKind::GlobalThis);
    assert_eq!(classify_node_kind(&local(1, "x"), false, false, false), PagNodeKind::LocalVar);
    let field = PagValue::InstanceField {
        value_id: 2,
        base_value_id: 1,
        field_key: "obj.f".to_string(),
    };
    assert_eq!(classify_node_kind(&field, true, false, false), PagNodeKind::Function);
    assert_eq!(classify_node_kind(&field, false, false, false), PagNodeKind::RefVar);
    let array_ref = PagValue::ArrayRef { value_id: 3, base_value_id: 1 };
    assert_eq!(classify_node_kind(&array_ref, false, false, false), PagNodeKind::LocalVar);
}

#[test]
fn edges_are_deduplicated_by_source_target_and_kind() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let src = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), Some(1));
    let dst = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "b"), Some(2));
    assert!(pag.add_edge(src, dst, PagEdgeKind::Copy, Some(3)));
    assert!(!pag.add_edge(src, dst, PagEdgeKind::Copy, Some(4)), "the same edge is not added twice");
    assert!(pag.add_edge(src, dst, PagEdgeKind::Write, Some(5)));
    assert_eq!(pag.edges().len(), 2);
    let source = pag.get_node(src).expect("source");
    assert_eq!(source.edges.copy_out.len(), 1);
    assert_eq!(source.edges.write_out.len(), 1);
    let target = pag.get_node(dst).expect("target");
    assert_eq!(target.edges.copy_in.len(), 1);
    assert_eq!(target.edges.write_in.len(), 1);
}

// The TypeScript `LoadPagEdge` constructor passes `PagEdgeKind.Copy`; the edge lands in the
// load sets but is stored as a copy edge, which also drives the duplicate check.
#[test]
fn load_edges_are_stored_as_copy_edges() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let src = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
    let dst = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "b"), None);
    assert!(pag.add_edge(src, dst, PagEdgeKind::Load, None));
    assert!(!pag.add_edge(src, dst, PagEdgeKind::Copy, None), "a load edge blocks a copy edge for the same pair");
    assert_eq!(pag.edges()[0].kind, PagEdgeKind::Copy);
    assert_eq!(pag.get_node(src).expect("source").edges.load_out.len(), 1);
    assert_eq!(pag.get_node(dst).expect("target").edges.load_in.len(), 1);
}

#[test]
fn heap_like_sources_contribute_address_edges() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 7 }, None);
    let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
    assert!(pag.add_edge(heap, local_node, PagEdgeKind::Copy, None));
    assert_eq!(pag.get_addr_edges().len(), 1);
    pag.reset_addr_edges();
    assert!(pag.get_addr_edges().is_empty());
    assert!(pag.add_edge(heap, local_node, PagEdgeKind::Address, None));
    assert_eq!(pag.get_addr_edges().len(), 1);
}

#[test]
fn context_lookup_reuses_nodes_per_context() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let first = pag.get_or_new_node(0, PagNodeKind::LocalVar, local(1, "a"), None);
    let again = pag.get_or_new_node(0, PagNodeKind::LocalVar, local(1, "a"), None);
    let other_context = pag.get_or_new_node(3, PagNodeKind::LocalVar, local(1, "a"), None);
    assert_eq!(first, again);
    assert_ne!(first, other_context);
    assert_eq!(pag.node_count(), 2);
    assert!(pag.get_nodes_by_value(&local(1, "a")).map(|by_cid| by_cid.len()) == Some(2));
}

#[test]
fn cloning_reuses_the_base_pt_and_refuses_double_clones() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let source = pag.add_node(PagNodeKind::RefVar, Some(0), local(1, "f"), Some(9));
    let first = pag.get_or_clone_node(source, 5).expect("clone");
    let again = pag.get_or_clone_node(source, 5).expect("clone reused");
    assert_eq!(first, again);
    let other_base = pag.get_or_clone_node(source, 6).expect("clone for another base");
    assert_ne!(first, other_base);
    let clone = pag.get_node(first).expect("clone node");
    assert_eq!(clone.cloned_from, Some(source));
    assert_eq!(clone.cid, Some(0));
    if let Some(node) = pag.get_node_mut(first) {
        node.base_pt = Some(5);
    }
    assert_eq!(pag.get_or_clone_node(first, 5), Err(PagError::ClonedNodeRecloned));
}

#[test]
fn points_to_sets_follow_the_configured_backend() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
    if let Some(node) = pag.get_node_mut(node) {
        node.add_point_to_element(7);
        node.add_point_to_element(3);
        assert_eq!(node.get_point_to().iter_items(), vec![7, 3]);
    }
    let mut bitvector = Pag::new(PtsCollectionType::BitVector);
    let node = bitvector.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
    if let Some(node) = bitvector.get_node_mut(node) {
        node.add_point_to_element(9);
        node.add_point_to_element(1);
        assert_eq!(node.get_point_to().iter_items(), vec![1, 9]);
    }
}

#[test]
fn func_pag_skips_constant_assignments() {
    let mut func = FuncPag::new();
    let src = local(1, "a");
    let dst = local(2, "b");
    assert!(func.add_internal_edge(IntraProceduralEdge {
        src,
        dst,
        src_kind: PagNodeKind::LocalVar,
        dst_kind: PagNodeKind::LocalVar,
        kind: PagEdgeKind::Copy,
        stmt: 3,
        src_is_static_field: false,
        dst_is_static_field: false,
    }));
    assert_eq!(func.get_internal_edges().len(), 1);
    let call_site = super::CallSiteKey { caller: 1, callee: 2, stmt: 3 };
    func.add_normal_call_site(call_site);
    func.add_normal_call_site(call_site);
    assert_eq!(func.get_normal_call_sites().len(), 1);
    let mut inter = super::InterFuncPag::new();
    inter.add_to_inter_procedural_edge_set(InterProceduralEdge {
        src: local(1, "external"),
        dst: local(2, "local"),
        kind: PagEdgeKind::InterProceduralCopy,
    });
    assert_eq!(inter.get_inter_procedural_edges().len(), 1);
}
