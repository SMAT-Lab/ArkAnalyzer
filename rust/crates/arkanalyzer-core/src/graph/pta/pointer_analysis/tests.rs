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

use super::PointerAnalysis;
use crate::graph::pta::context::CONTAINER_ELEMENT_CID;
use crate::graph::pta::pag::{ContainerNodeData, Pag, PagEdgeKind, PagNodeData, PagNodeId, PagNodeKind, PagValue};
use crate::graph::pta::pts_ds::PtsCollectionType;

fn local(value_id: u32, name: &str) -> PagValue {
    PagValue::Local { value_id, name: name.to_string() }
}

fn solved_pag() -> (PointerAnalysis, usize, usize, usize) {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
    let second = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "b"), None);
    pag.add_edge(heap, first, PagEdgeKind::Address, None);
    pag.add_edge(first, second, PagEdgeKind::Copy, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    (analysis, heap, first, second)
}

#[test]
fn address_edges_seed_the_worklist_and_copy_edges_propagate() {
    let (analysis, heap, first, second) = solved_pag();
    let expected = vec![heap as i32];
    assert_eq!(analysis.pag().get_node(first).expect("first").get_point_to().iter_items(), expected);
    assert_eq!(analysis.pag().get_node(second).expect("second").get_point_to().iter_items(), expected);
    assert_eq!(analysis.processed_addr(), 1);
    assert_eq!(analysis.processed_copy(), 1);
    assert!(analysis.worklist().is_empty());
}

#[test]
fn this_edges_propagate_like_copy_edges() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let this_ref = pag.add_node(PagNodeKind::ThisRef, Some(3), PagValue::ThisRef { value_id: 2 }, None);
    let base = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "obj"), None);
    pag.add_edge(heap, base, PagEdgeKind::Address, None);
    pag.add_edge(base, this_ref, PagEdgeKind::This, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    assert_eq!(analysis.pag().get_node(this_ref).expect("this").get_point_to().iter_items(), vec![heap as i32]);
    assert_eq!(analysis.processed_this(), 1);
}

#[test]
fn global_this_nodes_are_seeded_with_themselves() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let global_this = pag.add_node(
        PagNodeKind::GlobalThis,
        Some(-1),
        PagValue::Local {
            value_id: 1,
            name: "globalThis".to_string(),
        },
        None,
    );
    let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
    pag.add_edge(global_this, local_node, PagEdgeKind::Address, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    assert_eq!(analysis.pag().get_node(global_this).expect("global this").get_point_to().iter_items(), vec![global_this as i32]);
    assert_eq!(analysis.pag().get_node(local_node).expect("local").get_point_to().iter_items(), vec![global_this as i32]);
}

#[test]
fn address_edges_are_consumed_after_initialization() {
    let (analysis, _, _, _) = solved_pag();
    assert!(analysis.pag().get_addr_edges().is_empty());
    assert_eq!(analysis.iterations(), 0, "solve() runs a single round");
}

#[test]
fn solve_rounds_repeats_until_no_address_edges_remain() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
    pag.add_edge(heap, local_node, PagEdgeKind::Address, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve_rounds();
    assert_eq!(analysis.iterations(), 1);
    assert_eq!(analysis.pag().get_node(local_node).expect("local").get_point_to().iter_items(), vec![heap as i32]);
}

#[test]
fn reanalyze_requires_propagated_points_to() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 2 }, None);
    let node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "a"), None);
    pag.add_edge(heap, node, PagEdgeKind::Address, None);
    let mut analysis = PointerAnalysis::new(pag);
    assert!(!analysis.add_to_reanalyze(&[node]), "a node without propagated points-to is not reanalyzed");
    analysis.solve();
    assert!(analysis.add_to_reanalyze(&[node]));
    assert!(analysis.worklist().contains(&node));
}

#[test]
fn retriggered_nodes_are_seeded_before_the_worklist_runs() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "a"), None);
    let second = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "b"), None);
    pag.add_edge(heap, first, PagEdgeKind::Address, None);
    pag.add_edge(first, second, PagEdgeKind::Copy, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve_with_retrigger(&[second]);
    assert_eq!(analysis.pag().get_node(second).expect("second").get_point_to().iter_items(), vec![heap as i32]);
    assert!(analysis.worklist().is_empty());
}

#[test]
fn field_nodes_are_cloned_and_cached_per_base_pointer() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let base = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let field = pag.add_node(
        PagNodeKind::RefVar,
        Some(0),
        PagValue::InstanceField {
            value_id: 2,
            base_value_id: 1,
            field_key: "obj.f".to_string(),
        },
        None,
    );
    let first = pag.get_or_clone_pag_field_node(field, base).expect("clone");
    let cached = pag.get_or_clone_pag_field_node(field, base).expect("cached clone");
    assert_eq!(first, cached);
    assert_eq!(pag.get_node(first).expect("clone node").base_pt, Some(base));
    assert_eq!(pag.get_node(base).expect("base").get_field_node("obj.f"), Some(first));
    let other_base = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 3 }, None);
    let other = pag.get_or_clone_pag_field_node(field, other_base).expect("other clone");
    assert_ne!(first, other);
}

#[test]
fn container_element_access_is_redirected_to_the_element_node() {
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
    let element_field = pag.add_node(
        PagNodeKind::RefVar,
        Some(0),
        PagValue::InstanceField {
            value_id: 2,
            base_value_id: 1,
            field_key: "arr.0".to_string(),
        },
        None,
    );
    let element = pag.get_or_clone_pag_field_node(element_field, container).expect("element node");
    let element_node = pag.get_node(element).expect("element");
    assert_eq!(element_node.cid, Some(CONTAINER_ELEMENT_CID));
    assert_eq!(element_node.value.field_key(), Some("field"));
    assert_eq!(pag.get_or_clone_pag_field_node(element_field, container), Some(element), "the element node is reused");

    let property_field = pag.add_node(
        PagNodeKind::RefVar,
        Some(0),
        PagValue::InstanceField {
            value_id: 3,
            base_value_id: 1,
            field_key: "arr.length".to_string(),
        },
        None,
    );
    let property = pag.get_or_clone_pag_field_node(property_field, container).expect("property clone");
    assert_eq!(pag.get_node(property).expect("property").cid, Some(0));
    assert_eq!(pag.get_node(container).expect("container").get_field_node("arr.length"), None);
}

#[test]
fn load_and_write_edges_propagate_through_cloned_field_nodes() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let object_heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let object = pag.add_node(PagNodeKind::LocalVar, Some(0), local(1, "obj"), None);
    let field = pag.add_node(
        PagNodeKind::RefVar,
        Some(0),
        PagValue::InstanceField {
            value_id: 2,
            base_value_id: 1,
            field_key: "obj.f".to_string(),
        },
        None,
    );
    let value_heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 3 }, None);
    let value = pag.add_node(PagNodeKind::LocalVar, Some(0), local(3, "val"), None);
    let out = pag.add_node(PagNodeKind::LocalVar, Some(0), local(4, "out"), None);
    pag.add_edge(object_heap, object, PagEdgeKind::Address, None);
    pag.add_edge(value_heap, value, PagEdgeKind::Address, None);
    pag.add_edge(value, field, PagEdgeKind::Write, None);
    pag.add_edge(field, out, PagEdgeKind::Load, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    assert_eq!(analysis.pag().get_node(out).expect("out").get_point_to().iter_items(), vec![value_heap as i32]);
    let copied = analysis.pag().edges().iter().filter(|edge| edge.kind == PagEdgeKind::Copy).count();
    assert!(copied >= 2, "the field clone gets a write edge and a read edge");
}

struct RecordingProcessor {
    dyn_calls: Vec<(super::DynCallSiteKey, PagNodeId, i32)>,
    unprocessed: Vec<std::collections::HashSet<super::DynCallSiteKey>>,
    reachable: bool,
    retrigger: Vec<PagNodeId>,
}

impl super::DynamicCallProcessor for RecordingProcessor {
    fn process_dynamic_call(&mut self, call_site: &super::DynCallSiteKey, pt: PagNodeId, cid: i32) -> Vec<PagNodeId> {
        self.dyn_calls.push((*call_site, pt, cid));
        self.retrigger.clone()
    }

    fn handle_unprocessed_call_sites(&mut self, processed: &std::collections::HashSet<super::DynCallSiteKey>) -> Vec<PagNodeId> {
        self.unprocessed.push(processed.clone());
        Vec::new()
    }

    fn handle_reachable(&mut self) -> bool {
        self.reachable
    }
}

fn node_with_call_sites() -> (PointerAnalysis, PagNodeId, PagNodeId, super::DynCallSiteKey, crate::graph::pta::pag::CallSiteKey) {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let local_node = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "obj"), None);
    pag.add_edge(heap, local_node, PagEdgeKind::Address, None);
    let dyn_site = super::DynCallSiteKey { caller: 1, stmt: 10 };
    let unknown_site = crate::graph::pta::pag::CallSiteKey { caller: 1, callee: -1, stmt: 11 };
    if let Some(node) = pag.get_node_mut(local_node) {
        if let PagNodeData::Local(data) = &mut node.data {
            data.related_dyn_call_sites.insert(dyn_site);
            data.related_unknown_call_sites.insert(unknown_site);
        }
    }
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    (analysis, heap, local_node, dyn_site, unknown_site)
}

#[test]
fn on_the_fly_processing_feeds_dynamic_and_unknown_call_sites() {
    let (mut analysis, heap, local_node, dyn_site, unknown_site) = node_with_call_sites();
    assert!(analysis.updated_nodes().contains_key(&local_node));
    let mut processor = RecordingProcessor {
        dyn_calls: Vec::new(),
        unprocessed: Vec::new(),
        reachable: false,
        retrigger: vec![local_node],
    };
    let changed = analysis.on_the_fly_dynamic_call_solve(&mut processor);
    assert!(changed);
    let expected_unknown = super::DynCallSiteKey {
        caller: unknown_site.caller,
        stmt: unknown_site.stmt,
    };
    assert_eq!(processor.dyn_calls, vec![(dyn_site, heap, 0), (expected_unknown, heap, 0)]);
    assert_eq!(processor.unprocessed.len(), 1);
    assert!(processor.unprocessed[0].contains(&dyn_site));
    assert!(analysis.worklist().contains(&local_node), "retriggered nodes are queued");
    assert!(analysis.updated_nodes().is_empty(), "the updated-node set is reset each round");
}

#[test]
fn on_the_fly_processing_reports_reachability_changes() {
    let (mut analysis, _, _, _, _) = node_with_call_sites();
    let mut processor = RecordingProcessor {
        dyn_calls: Vec::new(),
        unprocessed: Vec::new(),
        reachable: true,
        retrigger: Vec::new(),
    };
    assert!(analysis.on_the_fly_dynamic_call_solve(&mut processor));
}

#[test]
fn builder_entry_flow_feeds_the_solver() {
    use crate::graph::pta::pag_builder::{AssignStmtInfo, AssignStmtShape, EmptyCallGraphQueries, FuncStmt, PagBuilder, StmtOperand};
    let mut builder = PagBuilder::new(Pag::new(PtsCollectionType::Set), crate::graph::pta::config::PtaAnalysisScale::WholeProgram);
    let mut ctx = crate::graph::pta::context::KFuncContextSelector::new(2);
    let heap = PagValue::NewExpr { value_id: 1 };
    let object = local(2, "obj");
    let copy_target = local(3, "b");
    let statements = |_func_id: u32| {
        vec![
            FuncStmt::Assign(AssignStmtInfo::new(
                1,
                object.clone(),
                heap.clone(),
                PagNodeKind::LocalVar,
                PagNodeKind::HeapObj,
                AssignStmtShape::new(StmtOperand::local("obj"), StmtOperand::NewExpr),
            )),
            FuncStmt::Assign(AssignStmtInfo::new(
                2,
                copy_target.clone(),
                object.clone(),
                PagNodeKind::LocalVar,
                PagNodeKind::LocalVar,
                AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")),
            )),
        ]
    };
    assert!(builder.build_for_entries(&[7], &statements, &EmptyCallGraphQueries, &mut ctx, &|_| false, &|_| Vec::new()));
    let pag = builder.take_pag();
    let mut analysis = PointerAnalysis::new(pag);
    analysis.set_export_variable_map(builder.export_variable_map_snapshot());
    analysis.solve_with_retrigger(&builder.take_retrigger_nodes());
    let object_pts = analysis
        .pag()
        .get_nodes_by_value(&object)
        .expect("object node")
        .values()
        .next()
        .copied()
        .map(|id| analysis.pag().get_node(id).expect("node").get_point_to().iter_items())
        .unwrap_or_default();
    let target_pts = analysis
        .pag()
        .get_nodes_by_value(&copy_target)
        .expect("target node")
        .values()
        .next()
        .copied()
        .map(|id| analysis.pag().get_node(id).expect("node").get_point_to().iter_items())
        .unwrap_or_default();
    assert_eq!(object_pts.len(), 1);
    assert_eq!(object_pts, target_pts, "the copy edge propagates the heap object");
    assert_eq!(analysis.processed_addr(), 1);
    assert_eq!(analysis.processed_copy(), 1);
}

#[test]
fn field_nodes_propagate_their_own_points_to_through_load_and_write_edges() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let stored = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 5 }, None);
    let value = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "val"), None);
    let field = pag.add_node(
        PagNodeKind::RefVar,
        Some(0),
        PagValue::InstanceField {
            value_id: 3,
            base_value_id: 9,
            field_key: "obj.f".to_string(),
        },
        None,
    );
    let out = pag.add_node(PagNodeKind::LocalVar, Some(0), local(4, "out"), None);
    pag.add_edge(heap, field, PagEdgeKind::Address, None);
    pag.add_edge(stored, value, PagEdgeKind::Address, None);
    pag.add_edge(value, field, PagEdgeKind::Write, None);
    pag.add_edge(field, out, PagEdgeKind::Load, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    assert_eq!(analysis.pag().get_node(out).expect("out").get_point_to().iter_items(), vec![stored as i32]);
    assert!(analysis.stat().real_write >= 1);
}

#[test]
fn container_element_write_and_read_flow_through_cloned_element_nodes() {
    use crate::graph::pta::pag::{ContainerNodeData, PagNodeData};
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
    let array_local = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "arr"), None);
    let element_ref = pag.add_node(PagNodeKind::LocalVar, Some(0), PagValue::ArrayRef { value_id: 3, base_value_id: 2 }, None);
    let stored = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 4 }, None);
    let value = pag.add_node(PagNodeKind::LocalVar, Some(0), local(5, "val"), None);
    let out = pag.add_node(PagNodeKind::LocalVar, Some(0), local(6, "out"), None);
    pag.add_edge(container, array_local, PagEdgeKind::Address, None);
    pag.add_edge(stored, value, PagEdgeKind::Address, None);
    pag.add_edge(value, element_ref, PagEdgeKind::Write, None);
    pag.add_edge(element_ref, out, PagEdgeKind::Load, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    assert_eq!(analysis.pag().get_node(out).expect("out").get_point_to().iter_items(), vec![stored as i32]);
}

#[test]
fn alias_groups_share_points_to_across_contexts() {
    let mut pag = Pag::new(PtsCollectionType::Set);
    let heap = pag.add_node(PagNodeKind::HeapObj, Some(0), PagValue::NewExpr { value_id: 1 }, None);
    let first = pag.add_node(PagNodeKind::LocalVar, Some(0), local(2, "p"), None);
    let second = pag.add_node(PagNodeKind::LocalVar, Some(1), local(2, "p"), None);
    pag.add_edge(heap, first, PagEdgeKind::Address, None);
    let mut analysis = PointerAnalysis::new(pag);
    analysis.solve();
    assert!(analysis.pag().get_node(second).expect("second").get_point_to().is_empty());
    analysis.set_alias_groups(vec![vec![2]]);
    assert!(analysis.apply_alias_groups());
    assert_eq!(analysis.ptd().get_diff_pts(&second).map(|diff| diff.iter_items()).unwrap_or_default(), vec![heap as i32]);
}
