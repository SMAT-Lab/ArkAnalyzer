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

use super::IntraProceduralEdge;
use super::{AssignStmtShape, CSFuncID, StmtOperand, get_edge_kind_for_assign_stmt, stmt_is_copy_kind, stmt_is_create_address_obj, stmt_is_read_kind, stmt_is_write_kind};
use super::{CallContext, FuncQuery};
use super::{CallGraphQueries, EmptyCallGraphQueries, FuncStmt, InvokeCallSite};
use crate::graph::pta::pag::PagEdgeKind;

fn shape(left: StmtOperand, right: StmtOperand) -> AssignStmtShape {
    AssignStmtShape::new(left, right)
}

fn field() -> StmtOperand {
    StmtOperand::InstanceField { is_function_type: false }
}

fn function_field() -> StmtOperand {
    StmtOperand::InstanceField { is_function_type: true }
}

#[test]
fn csfun_id_keeps_context_and_function() {
    let entry = CSFuncID::new(3, 42);
    assert_eq!(entry.cid, 3);
    assert_eq!(entry.func_id, 42);
}

#[test]
fn new_expressions_and_function_values_create_address_nodes() {
    assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::NewExpr)));
    assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::NewArrayExpr)));
    assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::function_local("f", false))));
    assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), function_field())));
    assert!(stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::function_local("globalThis", false))));
    assert!(!stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::local("b"))));
    assert!(
        !stmt_is_create_address_obj(&shape(StmtOperand::local("a"), StmtOperand::function_local("f", true))),
        "a function value with a declaring statement is a copy, not an address object"
    );
    assert!(
        !stmt_is_create_address_obj(&shape(field(), StmtOperand::function_local("f", false))),
        "the left operand must be a local"
    );
}

#[test]
fn copies_cover_local_and_static_field_targets() {
    assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::local("b"))));
    assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::Parameter)));
    assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::ThisRef)));
    assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::ClosureField { is_function_type: false })));
    assert!(stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::StaticField { is_function_type: false })));
    assert!(stmt_is_copy_kind(&shape(StmtOperand::StaticField { is_function_type: false }, StmtOperand::local("b"))));
    assert!(!stmt_is_copy_kind(&shape(StmtOperand::local("a"), StmtOperand::Constant)));
    assert!(!stmt_is_copy_kind(&shape(StmtOperand::local("a"), field())));
}

#[test]
fn writes_and_reads_use_field_or_array_refs() {
    assert!(stmt_is_write_kind(&shape(field(), StmtOperand::local("b"))));
    assert!(stmt_is_write_kind(&shape(StmtOperand::ArrayRef, StmtOperand::local("b"))));
    assert!(!stmt_is_write_kind(&shape(StmtOperand::local("a"), StmtOperand::local("b"))));
    assert!(stmt_is_read_kind(&shape(StmtOperand::local("a"), field())));
    assert!(stmt_is_read_kind(&shape(StmtOperand::local("a"), StmtOperand::ArrayRef)));
    assert!(!stmt_is_read_kind(&shape(field(), StmtOperand::local("b"))));
}

#[test]
fn edge_kind_prefers_address_then_copy_then_load_then_write() {
    assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), StmtOperand::NewExpr)), PagEdgeKind::Address);
    assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), StmtOperand::local("b"))), PagEdgeKind::Copy);
    assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), field())), PagEdgeKind::Load);
    assert_eq!(get_edge_kind_for_assign_stmt(&shape(field(), StmtOperand::local("b"))), PagEdgeKind::Write);
    assert_eq!(get_edge_kind_for_assign_stmt(&shape(StmtOperand::local("a"), StmtOperand::Constant)), PagEdgeKind::Unknown);
}

#[test]
fn address_wins_over_copy_for_function_locals() {
    let shape = shape(StmtOperand::local("handler"), StmtOperand::function_local("cb", false));
    assert!(stmt_is_copy_kind(&shape), "a local to local copy also matches copy");
    assert_eq!(get_edge_kind_for_assign_stmt(&shape), PagEdgeKind::Address);
}

fn local_value(value_id: u32, name: &str) -> super::PagValue {
    super::PagValue::Local { value_id, name: name.to_string() }
}

fn assign_info(stmt: u32, left: super::PagValue, right: super::PagValue, shape: AssignStmtShape) -> super::AssignStmtInfo {
    super::AssignStmtInfo::new(stmt, left, right, super::PagNodeKind::LocalVar, super::PagNodeKind::LocalVar, shape)
}

#[test]
fn build_func_pag_keeps_known_kinds_and_skips_constants() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let copy = assign_info(1, local_value(2, "b"), local_value(1, "a"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")));
    let constant = assign_info(
        2,
        local_value(3, "c"),
        super::PagValue::Constant { value_id: 9, text: "1".to_string() },
        AssignStmtShape::new(StmtOperand::local("c"), StmtOperand::Constant),
    );
    let unknown = assign_info(3, local_value(4, "d"), local_value(5, "e"), AssignStmtShape::new(StmtOperand::local("d"), StmtOperand::Other));
    assert!(builder.build_func_pag(7, &[FuncStmt::Assign(copy), FuncStmt::Assign(constant), FuncStmt::Assign(unknown)], &EmptyCallGraphQueries));
    assert!(!builder.build_func_pag(7, &[], &EmptyCallGraphQueries), "a second build is a no-op");
    assert_eq!(builder.num_total_function(), 1);
    // The constant assignment classifies as Unknown (and would be rejected by add_internal_edge
    // anyway); the unknown shape has no invoke expression, so only the copy edge remains.
    assert_eq!(builder.func_pag(7).expect("func pag").get_internal_edges().len(), 1);
}

#[test]
fn add_edges_lowers_internal_edges_into_pag_nodes() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let copy = assign_info(1, local_value(2, "b"), local_value(1, "a"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")));
    builder.build_func_pag(7, &[FuncStmt::Assign(copy)], &EmptyCallGraphQueries);
    assert!(builder.build_pag_from_func_pag(7, 0));
    assert_eq!(builder.pag().node_count(), 2);
    assert_eq!(builder.pag().edges().len(), 1);
    let edge = &builder.pag().edges()[0];
    assert_eq!(edge.kind, PagEdgeKind::Copy);
    assert_eq!(edge.stmt, Some(1));
    assert!(!builder.build_pag_from_func_pag(7, 0), "the same (cid, func) is only lowered once");
    assert_eq!(builder.handled_count(), 1);
}

#[test]
fn closure_field_edges_are_skipped_until_external_scope_is_ported() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let closure = assign_info(
        1,
        local_value(2, "b"),
        super::PagValue::ClosureField {
            value_id: 1,
            field_name: "cb".to_string(),
        },
        AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("cb")),
    );
    builder.build_func_pag(7, &[FuncStmt::Assign(closure)], &EmptyCallGraphQueries);
    assert!(builder.build_pag_from_func_pag(7, 0));
    assert_eq!(builder.pag().node_count(), 0);
    assert_eq!(builder.pag().edges().len(), 0);
}

#[test]
fn load_edges_reuse_the_copy_kind_of_the_pag_edge() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let read = assign_info(
        4,
        local_value(2, "b"),
        super::PagValue::InstanceField {
            value_id: 1,
            base_value_id: 2,
            field_key: "obj.f".to_string(),
        },
        AssignStmtShape::new(StmtOperand::local("b"), field()),
    );
    builder.build_func_pag(7, &[FuncStmt::Assign(read)], &EmptyCallGraphQueries);
    assert!(builder.build_pag_from_func_pag(7, 0));
    assert_eq!(builder.pag().edges().len(), 1);
    assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy, "LoadPagEdge is constructed as a copy edge");
}

struct FakeQueries {
    sites: std::collections::HashMap<u32, Vec<InvokeCallSite>>,
    dyns: std::collections::HashMap<u32, super::DynCallSiteKey>,
}

impl CallGraphQueries for FakeQueries {
    fn call_sites_at_stmt(&self, stmt: u32) -> Vec<InvokeCallSite> {
        self.sites.get(&stmt).cloned().unwrap_or_default()
    }

    fn dyn_call_site_at_stmt(&self, stmt: u32) -> Option<super::DynCallSiteKey> {
        self.dyns.get(&stmt).copied()
    }

    fn is_unknown_method(&self, func_id: i32) -> bool {
        func_id < 0
    }
}

fn site(caller: i32, callee: i32, stmt: u32) -> InvokeCallSite {
    InvokeCallSite {
        key: super::CallSiteKey { caller, callee, stmt },
        callee_func_id: callee,
    }
}

#[test]
fn call_sites_are_classified_as_normal_or_unknown() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut sites = std::collections::HashMap::new();
    sites.insert(5, vec![site(1, 2, 5)]);
    sites.insert(6, vec![site(1, -1, 6)]);
    let queries = FakeQueries {
        sites,
        dyns: std::collections::HashMap::new(),
    };
    let unknown_assign = assign_info(5, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
    let unknown_assign2 = assign_info(6, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
    assert!(builder.build_func_pag(7, &[FuncStmt::Assign(unknown_assign), FuncStmt::Assign(unknown_assign2)], &queries));
    let func_pag = builder.func_pag(7).expect("func pag");
    assert_eq!(func_pag.get_normal_call_sites().len(), 1);
    assert_eq!(func_pag.get_unknown_call_sites().len(), 1);
    assert!(builder.unresolved_call_stmts().is_empty());
}

#[test]
fn dynamic_call_sites_are_counted_and_recorded() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut dyns = std::collections::HashMap::new();
    dyns.insert(9, super::DynCallSiteKey { caller: 1, stmt: 9 });
    let queries = FakeQueries {
        sites: std::collections::HashMap::new(),
        dyns,
    };
    let unknown_assign = assign_info(9, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
    assert!(builder.build_func_pag(7, &[FuncStmt::Assign(unknown_assign)], &queries));
    assert_eq!(builder.num_dynamic_call(), 1);
    assert_eq!(builder.func_pag(7).expect("func pag").get_dynamic_call_sites().len(), 1);
}

#[test]
fn statements_without_call_sites_are_kept_for_diagnostics() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let unknown_assign = assign_info(11, local_value(2, "b"), local_value(3, "c"), AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::Other));
    builder.build_func_pag(7, &[FuncStmt::Assign(unknown_assign)], &EmptyCallGraphQueries);
    assert_eq!(builder.unresolved_call_stmts(), &[11]);
}

#[test]
fn invoke_statements_are_only_visited_in_whole_program_scale() {
    let mut whole = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut sites = std::collections::HashMap::new();
    sites.insert(20, vec![site(1, 2, 20)]);
    let queries = FakeQueries {
        sites,
        dyns: std::collections::HashMap::new(),
    };
    whole.build_func_pag(7, &[FuncStmt::Invoke { stmt: 20 }], &queries);
    assert_eq!(whole.func_pag(7).expect("func pag").get_normal_call_sites().len(), 1);

    let mut method_level = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::MethodLevel,
    );
    method_level.build_func_pag(7, &[FuncStmt::Invoke { stmt: 20 }], &queries);
    assert_eq!(method_level.func_pag(7).expect("func pag").get_normal_call_sites().len(), 0);
}

fn call_arg(value_id: u32, name: &str) -> super::CallArg {
    super::CallArg {
        value: local_value(value_id, name),
        kind: super::PagNodeKind::LocalVar,
        is_constant: false,
        is_expression: false,
    }
}

fn param(value_id: u32, index: u32) -> super::PagValue {
    super::PagValue::Parameter { value_id, index }
}

#[test]
fn call_parameters_get_copy_edges_from_arguments() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let params = vec![param(11, 0), param(12, 1)];
    let args = vec![call_arg(1, "a"), call_arg(2, "b")];
    let created = builder.add_call_param_pag_edge(&params, &args, 0, 5, 0, 20);
    assert_eq!(created.len(), 2);
    assert_eq!(builder.pag().node_count(), 4, "one node per argument and parameter");
    assert_eq!(builder.pag().edges().len(), 2);
    for edge in builder.pag().edges() {
        assert_eq!(edge.kind, PagEdgeKind::Copy);
        assert_eq!(edge.stmt, Some(20));
    }
    let param_node = builder.pag().get_node(created[0]).expect("argument node");
    assert_eq!(param_node.cid, Some(0));
}

#[test]
fn call_parameter_offset_skips_the_bound_receiver() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let params = vec![param(11, 0)];
    let args = vec![call_arg(1, "boundThis"), call_arg(2, "real")];
    let created = builder.add_call_param_pag_edge(&params, &args, 0, 5, 1, 20);
    assert_eq!(created.len(), 1);
    let node = builder.pag().get_node(created[0]).expect("argument node");
    assert_eq!(node.value, local_value(2, "real"));
}

#[test]
fn constant_and_expression_arguments_are_skipped() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let params = vec![param(11, 0), param(12, 1)];
    let constant = super::CallArg {
        value: super::PagValue::Constant { value_id: 9, text: "1".to_string() },
        kind: super::PagNodeKind::LocalVar,
        is_constant: true,
        is_expression: false,
    };
    let expression = super::CallArg {
        value: local_value(3, "%0"),
        kind: super::PagNodeKind::LocalVar,
        is_constant: false,
        is_expression: true,
    };
    let created = builder.add_call_param_pag_edge(&params, &[constant, expression], 0, 5, 0, 20);
    assert!(created.is_empty());
    assert_eq!(builder.pag().node_count(), 0);
    assert_eq!(builder.pag().edges().len(), 0);
}

#[test]
fn missing_parameters_stop_the_argument_loop() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let created = builder.add_call_param_pag_edge(&[param(11, 0)], &[call_arg(1, "a"), call_arg(2, "b")], 0, 5, 0, 20);
    assert_eq!(created.len(), 1, "the second argument has no parameter and ends the loop");
    assert_eq!(builder.pag().edges().len(), 1);
}

#[test]
fn returned_locals_reach_the_call_left_operand() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let returns = vec![
        super::ReturnValue {
            value: local_value(21, "ret"),
            kind: super::PagNodeKind::LocalVar,
            stmt: 30,
            is_constant: false,
            is_expression: false,
        },
        super::ReturnValue {
            value: super::PagValue::Constant { value_id: 22, text: "0".to_string() },
            kind: super::PagNodeKind::LocalVar,
            stmt: 31,
            is_constant: true,
            is_expression: false,
        },
    ];
    let left = (local_value(1, "x"), super::PagNodeKind::LocalVar);
    builder.add_call_return_pag_edge(&returns, Some(&left), 0, 5, 40);
    assert_eq!(builder.pag().node_count(), 2);
    assert_eq!(builder.pag().edges().len(), 1);
    assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Copy);
    assert_eq!(builder.pag().edges()[0].stmt, Some(30));
}

#[test]
fn calls_without_a_left_operand_get_no_return_edges() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let returns = vec![super::ReturnValue {
        value: local_value(21, "ret"),
        kind: super::PagNodeKind::LocalVar,
        stmt: 30,
        is_constant: false,
        is_expression: false,
    }];
    builder.add_call_return_pag_edge(&returns, None, 0, 5, 40);
    assert_eq!(builder.pag().node_count(), 0);
    assert_eq!(builder.pag().edges().len(), 0);
}

struct FakeSelector {
    calls: Vec<(i32, u32, u32, i32)>,
    next_cid: i32,
}

impl super::ContextSelection for FakeSelector {
    fn select_context(&mut self, caller_cid: i32, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> i32 {
        self.calls.push((caller_cid, call_site_stmt, callee_func_id, obj_pt));
        self.next_cid
    }

    fn empty_context(&mut self, _func_id: u32) -> i32 {
        self.next_cid
    }
}

fn callee_info(params: Vec<super::PagValue>, returns: Vec<super::ReturnValue>) -> super::CalleeInfo {
    let statements = vec![FuncStmt::Assign(assign_info(
        50,
        local_value(30, "param0"),
        local_value(31, "ret"),
        AssignStmtShape::new(StmtOperand::local("param0"), StmtOperand::local("ret")),
    ))];
    super::CalleeInfo {
        func_id: 9,
        has_cfg: true,
        is_sdk: false,
        params,
        returns,
        statements,
        return_is_class_type: false,
        is_static: false,
    }
}

#[test]
fn static_call_selects_context_and_queues_the_callee() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut selector = FakeSelector { calls: Vec::new(), next_cid: 7 };
    let callee = callee_info(vec![param(11, 0)], Vec::new());
    let call = super::StaticCallSite {
        args: vec![call_arg(1, "a")],
        base: None,
        this_ref: None,
        foreach: None,
        call_stmt: 20,
        call_stmt_left: None,
        bind: None,
    };
    let created = builder.add_static_pag_call_edge(&callee, &call, 0, None, &mut selector, &EmptyCallGraphQueries);
    assert_eq!(selector.calls, vec![(0, 20, 9, -1)]);
    assert_eq!(created.len(), 1);
    assert_eq!(builder.worklist().len(), 1);
    assert_eq!(builder.worklist()[0], super::CSFuncID::new(7, 9));
    assert_eq!(builder.pag().edges().len(), 1, "argument to parameter copy edge");
}

#[test]
fn sdk_and_bodiless_callees_stop_before_any_edge() {
    for (is_sdk, has_cfg) in [(true, true), (false, false)] {
        let mut builder = super::PagBuilder::new(
            super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
            crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
        );
        let mut selector = FakeSelector { calls: Vec::new(), next_cid: 3 };
        let mut callee = callee_info(vec![param(11, 0)], Vec::new());
        callee.is_sdk = is_sdk;
        callee.has_cfg = has_cfg;
        let call = super::StaticCallSite {
            args: vec![call_arg(1, "a")],
            base: None,
            this_ref: None,
            foreach: None,
            call_stmt: 20,
            call_stmt_left: None,
            bind: None,
        };
        let created = builder.add_static_pag_call_edge(&callee, &call, 0, None, &mut selector, &EmptyCallGraphQueries);
        assert!(created.is_empty());
        assert_eq!(builder.pag().edges().len(), 0);
        assert!(builder.worklist().is_empty());
        assert_eq!(selector.calls.len(), 1, "the context is selected before the SDK/CFG check");
    }
}

#[test]
fn bind_override_uses_the_origin_context_and_offset() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut selector = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let callee = callee_info(vec![param(11, 0)], Vec::new());
    let call = super::StaticCallSite {
        args: vec![call_arg(1, "bound"), call_arg(2, "real")],
        base: None,
        this_ref: None,
        foreach: None,
        call_stmt: 20,
        call_stmt_left: None,
        bind: Some(super::BindOverride {
            args: vec![call_arg(1, "bound"), call_arg(2, "real")],
            offset: 1,
            origin_cid: 12,
        }),
    };
    let created = builder.add_static_pag_call_edge(&callee, &call, 0, Some(4), &mut selector, &EmptyCallGraphQueries);
    assert_eq!(created.len(), 1);
    let node = builder.pag().get_node(created[0]).expect("argument node");
    assert_eq!(node.cid, Some(12), "the argument node belongs to the bind origin context");
    assert_eq!(node.value, local_value(2, "real"));
    assert!(selector.calls.is_empty(), "an explicit callee cid skips context selection");
}

#[test]
fn repeated_static_calls_do_not_queue_the_callee_twice() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut selector = FakeSelector { calls: Vec::new(), next_cid: 2 };
    let callee = callee_info(vec![param(11, 0)], Vec::new());
    let call = super::StaticCallSite {
        args: vec![call_arg(1, "a")],
        base: None,
        this_ref: None,
        foreach: None,
        call_stmt: 20,
        call_stmt_left: None,
        bind: None,
    };
    builder.add_static_pag_call_edge(&callee, &call, 0, Some(2), &mut selector, &EmptyCallGraphQueries);
    builder.add_static_pag_call_edge(&callee, &call, 0, Some(2), &mut selector, &EmptyCallGraphQueries);
    assert_eq!(builder.worklist().len(), 1);
    assert_eq!(builder.num_total_function(), 1);
}

fn this_ref(value_id: u32) -> super::PagValue {
    super::PagValue::ThisRef { value_id }
}

#[test]
fn this_ref_edge_connects_the_base_node_to_the_callee_this_node() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let base = local_value(1, "obj");
    let base_node = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
    let src = builder.add_this_ref_call_edge(0, &base, None, 5, &this_ref(2)).expect("this edge");
    assert_eq!(src, base_node);
    assert_eq!(builder.pag().edges().len(), 1);
    assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::This);
    let this_nodes = builder.pag().nodes().filter(|node| node.kind == super::PagNodeKind::ThisRef && node.cid == Some(5)).count();
    assert_eq!(this_nodes, 1, "the callee this node is created once");
}

#[test]
fn this_ref_edge_reports_a_missing_base_and_uses_the_fallback() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let missing = builder.add_this_ref_call_edge(0, &local_value(1, "obj"), None, 5, &this_ref(2));
    assert_eq!(missing, Err(super::PagError::MissingThisBase));
    let fallback = local_value(9, "external");
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, fallback.clone(), None);
    let src = builder.add_this_ref_call_edge(0, &local_value(1, "obj"), Some(&fallback), 5, &this_ref(2)).expect("fallback base");
    assert_eq!(builder.pag().get_node(src).expect("fallback node").value, fallback);
}

#[test]
fn sdk_return_values_are_cached_per_callee_context() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let left = (local_value(1, "result"), super::PagNodeKind::LocalVar);
    let first = builder.add_sdk_method_return_pag_edge(9, 0, 3, 20, Some(&left), true);
    let second = builder.add_sdk_method_return_pag_edge(9, 0, 3, 21, Some(&left), true);
    assert_eq!(first.len(), 1);
    assert_eq!(first, second, "the fake heap object is reused for the same callee context");
    assert_eq!(builder.pag().edges().len(), 1, "the repeated address edge is deduplicated by (src, dst, kind)");
    assert!(builder.pag().edges().iter().all(|edge| edge.kind == PagEdgeKind::Address));
    let other_context = builder.add_sdk_method_return_pag_edge(9, 0, 4, 22, Some(&left), true);
    assert_ne!(first, other_context);
}

#[test]
fn sdk_return_edges_need_a_class_type_and_a_left_operand() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let left = (local_value(1, "result"), super::PagNodeKind::LocalVar);
    assert!(builder.add_sdk_method_return_pag_edge(9, 0, 3, 20, Some(&left), false).is_empty());
    assert!(builder.add_sdk_method_return_pag_edge(9, 0, 3, 20, None, true).is_empty());
    assert_eq!(builder.pag().edges().len(), 0);
}

fn singleton_func_pag(with_static_field: bool) -> super::FuncPag {
    let mut func_pag = super::FuncPag::new();
    let heap = super::PagValue::NewExpr { value_id: 7 };
    let object = local_value(1, "obj");
    let returned = local_value(2, "ret");
    let static_field = super::PagValue::StaticField {
        value_id: 3,
        field_key: "Holder.value".to_string(),
    };
    func_pag.add_internal_edge(IntraProceduralEdge {
        src: heap,
        dst: object.clone(),
        src_kind: super::PagNodeKind::HeapObj,
        dst_kind: super::PagNodeKind::LocalVar,
        kind: PagEdgeKind::Address,
        stmt: 10,
        src_is_static_field: false,
        dst_is_static_field: false,
    });
    func_pag.add_internal_edge(IntraProceduralEdge {
        src: object,
        dst: static_field.clone(),
        src_kind: super::PagNodeKind::LocalVar,
        dst_kind: super::PagNodeKind::RefVar,
        kind: PagEdgeKind::Copy,
        stmt: 11,
        src_is_static_field: false,
        dst_is_static_field: with_static_field,
    });
    func_pag.add_internal_edge(IntraProceduralEdge {
        src: static_field,
        dst: returned,
        src_kind: super::PagNodeKind::RefVar,
        dst_kind: super::PagNodeKind::LocalVar,
        kind: PagEdgeKind::Copy,
        stmt: 12,
        src_is_static_field: with_static_field,
        dst_is_static_field: false,
    });
    func_pag
}

#[test]
fn singleton_functions_need_a_static_path_to_a_return_value() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let func_pag = singleton_func_pag(true);
    let returns = vec![local_value(2, "ret")];
    assert!(builder.is_singleton_function(1, true, &func_pag, &returns));

    let no_static = singleton_func_pag(false);
    assert!(!builder.is_singleton_function(2, true, &no_static, &returns));

    assert!(!builder.is_singleton_function(3, false, &func_pag, &returns));
}

#[test]
fn singleton_results_are_memoized() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let func_pag = singleton_func_pag(true);
    let returns = vec![local_value(2, "ret")];
    assert!(builder.is_singleton_function(1, true, &func_pag, &returns));
    let no_static = singleton_func_pag(false);
    assert!(builder.is_singleton_function(1, true, &no_static, &returns), "the cached answer wins");
}

struct FakeResolver {
    function_method: Option<u32>,
    class_of_new: Option<i32>,
    hierarchy_method: Option<u32>,
    signature_method: Option<u32>,
    arg_methods: Vec<u32>,
}

impl super::CalleeResolver for FakeResolver {
    fn method_of_function_node(&self, _node: &crate::graph::pta::pag::PagNode) -> Option<u32> {
        self.function_method
    }

    fn class_of_new_value(&self, _value: &super::PagValue) -> Option<i32> {
        self.class_of_new
    }

    fn method_in_class_hierarchy(&self, _class_id: i32, _method_name: &str) -> Option<u32> {
        self.hierarchy_method
    }

    fn method_of_signature(&self, _signature: u32) -> Option<u32> {
        self.signature_method
    }

    fn function_typed_arg_methods(&self, _call_site: &super::DynCallSiteKey) -> Vec<u32> {
        self.arg_methods.clone()
    }
}

fn default_resolver() -> FakeResolver {
    FakeResolver {
        function_method: None,
        class_of_new: None,
        hierarchy_method: None,
        signature_method: None,
        arg_methods: Vec::new(),
    }
}

fn dynamic_site(stmt: u32) -> super::DynCallSiteKey {
    super::DynCallSiteKey { caller: 1, stmt }
}

#[test]
fn function_nodes_resolve_through_their_method() {
    let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
    let node = pag.add_node(
        super::PagNodeKind::Function,
        Some(0),
        super::PagValue::Function {
            value_id: 1,
            signature_key: "f".to_string(),
        },
        None,
    );
    let mut resolver = default_resolver();
    resolver.function_method = Some(42);
    let callees = super::get_dynamic_callee(&resolver, pag.get_node(node).expect("node"), "call", 7, &dynamic_site(10));
    assert_eq!(callees, vec![42]);
}

#[test]
fn non_new_values_have_no_dynamic_callee() {
    let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
    let node = pag.add_node(super::PagNodeKind::LocalVar, Some(0), local_value(1, "obj"), None);
    let resolver = default_resolver();
    let callees = super::get_dynamic_callee(&resolver, pag.get_node(node).expect("node"), "call", 7, &dynamic_site(10));
    assert!(callees.is_empty());
}

#[test]
fn new_values_walk_the_hierarchy_then_the_invoke_signature_then_args() {
    let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
    let node = pag.add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 1 }, None);
    let pag_node = pag.get_node(node).expect("node").clone();

    let mut hierarchy = default_resolver();
    hierarchy.class_of_new = Some(3);
    hierarchy.hierarchy_method = Some(11);
    assert_eq!(super::get_dynamic_callee(&hierarchy, &pag_node, "call", 7, &dynamic_site(10)), vec![11]);

    let mut by_signature = default_resolver();
    by_signature.class_of_new = Some(3);
    by_signature.signature_method = Some(12);
    assert_eq!(super::get_dynamic_callee(&by_signature, &pag_node, "call", 7, &dynamic_site(10)), vec![12]);

    let mut by_args = default_resolver();
    by_args.class_of_new = Some(3);
    by_args.arg_methods = vec![13, 14];
    assert_eq!(super::get_dynamic_callee(&by_args, &pag_node, "call", 7, &dynamic_site(10)), vec![13, 14]);
}

#[test]
fn new_array_values_resolve_like_new_expressions() {
    let mut pag = super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
    let node = pag.add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewArrayExpr { value_id: 1 }, None);
    let mut resolver = default_resolver();
    resolver.class_of_new = Some(99);
    resolver.hierarchy_method = Some(21);
    assert_eq!(super::get_dynamic_callee(&resolver, pag.get_node(node).expect("node"), "push", 7, &dynamic_site(10)), vec![21]);
}

#[test]
fn dynamic_call_sites_attach_to_the_base_local_nodes() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let base = local_value(1, "obj");
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
    let key = dynamic_site(10);
    let sites = vec![super::DynCallSiteInfo {
        key,
        base: Some(base),
        left: Some((local_value(2, "result"), super::PagNodeKind::LocalVar)),
    }];
    let attached = builder.add_dynamic_call_site(&sites, 0, None);
    assert_eq!(attached, 1);
    let base_node = builder.pag().get_nodes_by_value(&local_value(1, "obj")).expect("base node");
    let node_id = base_node.values().next().copied().expect("node id");
    let node = builder.pag().get_node(node_id).expect("node");
    match &node.data {
        crate::graph::pta::pag::PagNodeData::Local(local) => assert!(local.related_dyn_call_sites.contains(&key)),
        _ => panic!("expected local node data"),
    }
    assert!(builder.pag().get_nodes_by_value(&local_value(2, "result")).is_some(), "the call left operand is materialized");
}

#[test]
fn external_base_fallback_attaches_dynamic_call_sites() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let external = local_value(5, "external");
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, external.clone(), None);
    let sites = vec![super::DynCallSiteInfo {
        key: dynamic_site(10),
        base: Some(local_value(1, "missing")),
        left: None,
    }];
    assert_eq!(builder.add_dynamic_call_site(&sites, 0, Some(&external)), 1);
    assert!(builder.unresolved_dyn_bases().is_empty());
}

#[test]
fn missing_bases_are_reported_and_field_pointer_bases_are_skipped() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let sites = vec![
        super::DynCallSiteInfo {
            key: dynamic_site(10),
            base: Some(local_value(1, "missing")),
            left: None,
        },
        super::DynCallSiteInfo {
            key: dynamic_site(11),
            base: None,
            left: None,
        },
    ];
    assert_eq!(builder.add_dynamic_call_site(&sites, 0, None), 0);
    assert_eq!(builder.unresolved_dyn_bases(), &[open_key()]);
}

fn open_key() -> super::DynCallSiteKey {
    super::DynCallSiteKey { caller: 1, stmt: 10 }
}

struct RecordingSink {
    edges: Vec<(i32, u32, u32)>,
    reachable: bool,
}

impl super::DynamicCallSink for RecordingSink {
    fn add_call_edge(&mut self, caller_id: i32, callee_id: u32, stmt: u32) {
        self.edges.push((caller_id, callee_id, stmt));
    }

    fn detect_reachable(&self, _from: u32, _to: i32) -> bool {
        self.reachable
    }
}

struct OneCallee {
    info: Option<super::CalleeInfo>,
}

impl super::StaticCalleeProvider for OneCallee {
    fn callee_info(&self, func_id: u32) -> Option<super::CalleeInfo> {
        self.info.clone().map(|mut info| {
            info.func_id = func_id;
            info
        })
    }
}

struct FakePlugin {
    nodes: Vec<super::PagNodeId>,
}

impl super::PluginDispatch for FakePlugin {
    fn process_call_site(&mut self, _callee_func_id: u32, _caller_cid: i32, _base_pt: super::PagNodeId) -> Option<Vec<super::PagNodeId>> {
        Some(self.nodes.clone())
    }
}

fn dynamic_input(base_pt: super::PagNodeId, left: Option<(super::PagValue, super::PagNodeKind)>) -> super::DynamicCallInput {
    super::DynamicCallInput {
        key: dynamic_site(20),
        caller_func_id: 1,
        caller_cid: 0,
        base_pt,
        method_name: "call".to_string(),
        invoke_signature: 7,
        call: super::StaticCallSite {
            args: Vec::new(),
            base: None,
            this_ref: None,
            foreach: None,
            call_stmt: 20,
            call_stmt_left: left,
            bind: None,
        },
        this_base: None,
        this_fallback: None,
        this_ref: None,
    }
}

#[test]
fn dynamic_edges_follow_the_normal_path() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
    let mut resolver = default_resolver();
    resolver.class_of_new = Some(3);
    resolver.hierarchy_method = Some(9);
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let provider = OneCallee {
        info: Some(callee_info(vec![param(11, 0)], Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let created = builder.add_dynamic_call_edge(
        &dynamic_input(heap, None),
        &resolver,
        &mut sink,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
        None,
    );
    assert_eq!(sink.edges, vec![(1, 9, 20)]);
    assert_eq!(ctx.calls.len(), 1, "the callee context is selected once");
    assert_eq!(builder.worklist().len(), 1);
    assert!(created.is_empty(), "no arguments means no parameter edges");
}

#[test]
fn reachable_callees_stop_the_dynamic_walk() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
    let mut resolver = default_resolver();
    resolver.class_of_new = Some(3);
    resolver.hierarchy_method = Some(9);
    let mut sink = RecordingSink { edges: Vec::new(), reachable: true };
    let provider = OneCallee {
        info: Some(callee_info(Vec::new(), Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let created = builder.add_dynamic_call_edge(
        &dynamic_input(heap, None),
        &resolver,
        &mut sink,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
        None,
    );
    assert!(created.is_empty());
    assert!(builder.worklist().is_empty(), "a reachable callee aborts before the FuncPag is queued");
}

#[test]
fn method_level_analysis_only_adds_the_sdk_return_edge() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::MethodLevel,
    );
    let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
    let mut resolver = default_resolver();
    resolver.class_of_new = Some(3);
    resolver.hierarchy_method = Some(9);
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let mut info = callee_info(vec![param(11, 0)], Vec::new());
    info.return_is_class_type = true;
    let provider = OneCallee { info: Some(info) };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let left = Some((local_value(2, "result"), super::PagNodeKind::LocalVar));
    let created = builder.add_dynamic_call_edge(
        &dynamic_input(heap, left),
        &resolver,
        &mut sink,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
        None,
    );
    assert_eq!(created.len(), 1);
    assert_eq!(builder.pag().edges().len(), 1);
    assert_eq!(builder.pag().edges()[0].kind, PagEdgeKind::Address);
    assert!(builder.worklist().is_empty(), "method level does not queue the callee");
}

#[test]
fn plugins_take_over_the_dynamic_call_edge() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
    let plugin_node = builder.pag_mut().add_node(super::PagNodeKind::LocalVar, Some(0), local_value(8, "plugin"), None);
    let mut resolver = default_resolver();
    resolver.class_of_new = Some(3);
    resolver.hierarchy_method = Some(9);
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let provider = OneCallee {
        info: Some(callee_info(vec![param(11, 0)], Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let mut plugin = FakePlugin { nodes: vec![plugin_node] };
    let created = builder.add_dynamic_call_edge(
        &dynamic_input(heap, None),
        &resolver,
        &mut sink,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
        Some(&mut plugin),
    );
    assert_eq!(created, vec![plugin_node]);
    assert!(ctx.calls.is_empty(), "the plugin path skips the normal call edge");
    assert!(builder.worklist().is_empty());
}

#[test]
fn normal_path_adds_the_this_edge_with_the_bound_base() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let heap = builder.pag_mut().add_node(super::PagNodeKind::HeapObj, Some(0), super::PagValue::NewExpr { value_id: 5 }, None);
    let this_base = local_value(1, "obj");
    let this_base_node = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, this_base.clone(), None);
    let mut input = dynamic_input(heap, None);
    input.this_base = Some(this_base);
    input.this_ref = Some(this_ref(2));
    let mut resolver = default_resolver();
    resolver.class_of_new = Some(3);
    resolver.hierarchy_method = Some(9);
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let provider = OneCallee {
        info: Some(callee_info(Vec::new(), Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let created = builder.add_dynamic_call_edge(
        &input,
        &resolver,
        &mut sink,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
        None,
    );
    assert_eq!(created, vec![this_base_node]);
    assert!(builder.pag().edges().iter().any(|edge| edge.kind == PagEdgeKind::This));
}

struct RecordingUnknownHandler {
    calls: Vec<(super::DynCallSiteKey, i32)>,
}

impl super::UnknownDynamicHandler for RecordingUnknownHandler {
    fn handle_unknown_dynamic_call(&mut self, _builder: &mut super::PagBuilder, call_site: &super::DynCallSiteKey, cid: i32) -> Vec<super::PagNodeId> {
        self.calls.push((*call_site, cid));
        vec![999]
    }
}

fn unknown_func_pag(site: super::CallSiteKey, dynamic_site_key: super::DynCallSiteKey) -> super::FuncPag {
    let mut func_pag = super::FuncPag::new();
    func_pag.add_unknown_call_site(site);
    func_pag.add_dynamic_call_site(dynamic_site_key);
    func_pag
}

#[test]
fn unknown_call_sites_attach_to_the_callee_named_local() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let site = super::CallSiteKey { caller: 1, callee: -1, stmt: 10 };
    let base = local_value(3, "cb");
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
    builder.func_pags.insert(1, unknown_func_pag(site, dynamic_site(20)));
    let resolver = |query: &super::CallSiteKey| if *query == site { Some(base.clone()) } else { None };
    assert_eq!(builder.add_unknown_call_site(1, true, &resolver), Ok(1));
    let node_id = builder.pag().get_nodes_by_value(&base).expect("base nodes").values().next().copied().expect("node");
    let node = builder.pag().get_node(node_id).expect("node");
    match &node.data {
        crate::graph::pta::pag::PagNodeData::Local(local) => assert!(local.related_unknown_call_sites.contains(&site)),
        _ => panic!("expected local data"),
    }
}

#[test]
fn unknown_call_sites_need_an_existing_method_and_a_local_base() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let site = super::CallSiteKey { caller: 1, callee: -1, stmt: 10 };
    builder.func_pags.insert(1, unknown_func_pag(site, dynamic_site(20)));
    assert_eq!(builder.add_unknown_call_site(1, false, &|_| None), Err(super::PagError::MissingMethod(1)));
    assert_eq!(builder.add_unknown_call_site(1, true, &|_| None), Ok(0));

    let heap = super::PagValue::NewExpr { value_id: 4 };
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::HeapObj, heap.clone(), None);
    assert_eq!(builder.add_unknown_call_site(1, true, &|_| Some(heap.clone())), Ok(0), "only local nodes are annotated");
}

#[test]
fn unprocessed_dynamic_sites_are_reanalyzed_for_every_base_context() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let site = dynamic_site(20);
    let base = local_value(3, "obj");
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
    builder.pag_mut().get_or_new_node(2, super::PagNodeKind::LocalVar, base.clone(), None);
    builder.func_pags.insert(1, unknown_func_pag(super::CallSiteKey { caller: 1, callee: 2, stmt: 7 }, site));
    builder.add_to_func_handled_list_this_round(1);
    let mut handler = RecordingUnknownHandler { calls: Vec::new() };
    let nodes = builder.handle_unprocessed_call_sites(&Default::default(), &|_| Some(base.clone()), &|value, _| value.clone(), &mut handler);
    assert_eq!(nodes, vec![999, 999]);
    assert_eq!(handler.calls, vec![(site, 0), (site, 2)]);
    assert_eq!(builder.func_handled_this_round().len(), 1);
    builder.clear_func_handled_this_round();
    assert!(builder.func_handled_this_round().is_empty());
}

#[test]
fn processed_or_baseless_dynamic_sites_are_skipped() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let site = dynamic_site(20);
    let base = local_value(3, "obj");
    builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, base.clone(), None);
    builder.func_pags.insert(1, unknown_func_pag(super::CallSiteKey { caller: 1, callee: 2, stmt: 7 }, site));
    builder.add_to_func_handled_list_this_round(1);

    let mut handler = RecordingUnknownHandler { calls: Vec::new() };
    let processed: std::collections::HashSet<super::DynCallSiteKey> = [site].into_iter().collect();
    assert!(
        builder
            .handle_unprocessed_call_sites(&processed, &|_| Some(base.clone()), &|value, _| value.clone(), &mut handler)
            .is_empty()
    );
    assert!(handler.calls.is_empty());

    assert!(
        builder
            .handle_unprocessed_call_sites(&Default::default(), &|_| None, &|value, _| value.clone(), &mut handler)
            .is_empty()
    );
    assert!(
        builder
            .handle_unprocessed_call_sites(&Default::default(), &|_| Some(local_value(4, "absent")), &|value, _| value.clone(), &mut handler)
            .is_empty()
    );
}

struct FakeUnknownResolver {
    signature_method: Option<u32>,
    arg_methods: Vec<u32>,
}

impl super::UnknownCalleeResolver for FakeUnknownResolver {
    fn method_by_invoke_signature(&self, _signature: u32) -> Option<u32> {
        self.signature_method
    }

    fn function_typed_arg_methods(&self, _call_site: &super::DynCallSiteKey) -> Vec<u32> {
        self.arg_methods.clone()
    }
}

fn unknown_input() -> super::UnknownDynamicCallInput {
    super::UnknownDynamicCallInput {
        key: dynamic_site(20),
        caller_func_id: 1,
        caller_cid: 0,
        invoke_signature: 7,
    }
}

fn clone_call(key: &super::DynCallSiteKey, _callee: u32) -> super::StaticCallSite {
    super::StaticCallSite {
        args: Vec::new(),
        base: None,
        this_ref: None,
        foreach: None,
        call_stmt: key.stmt,
        call_stmt_left: None,
        bind: None,
    }
}

#[test]
fn unknown_dynamic_calls_resolve_through_the_invoke_signature() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let resolver = FakeUnknownResolver {
        signature_method: Some(9),
        arg_methods: vec![11, 12],
    };
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let provider = OneCallee {
        info: Some(callee_info(vec![param(11, 0)], Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    builder.handle_unknown_dynamic_call(
        &unknown_input(),
        &resolver,
        &mut sink,
        &clone_call,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    assert_eq!(sink.edges, vec![(1, 9, 20)], "the signature callee wins over function-typed arguments");
    assert_eq!(ctx.calls.len(), 1);
    assert_eq!(builder.worklist().len(), 1);
}

#[test]
fn unknown_dynamic_calls_fall_back_to_function_typed_arguments() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let resolver = FakeUnknownResolver {
        signature_method: None,
        arg_methods: vec![11, 12],
    };
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let provider = OneCallee {
        info: Some(callee_info(Vec::new(), Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    builder.handle_unknown_dynamic_call(
        &unknown_input(),
        &resolver,
        &mut sink,
        &clone_call,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    assert_eq!(sink.edges, vec![(1, 11, 20), (1, 12, 20)]);
    assert_eq!(builder.worklist().len(), 2);
}

#[test]
fn reachable_unknown_callees_skip_static_edges() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let resolver = FakeUnknownResolver {
        signature_method: Some(9),
        arg_methods: Vec::new(),
    };
    let mut sink = RecordingSink { edges: Vec::new(), reachable: true };
    let provider = OneCallee {
        info: Some(callee_info(Vec::new(), Vec::new())),
    };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    let created = builder.handle_unknown_dynamic_call(
        &unknown_input(),
        &resolver,
        &mut sink,
        &clone_call,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    assert!(created.is_empty());
    assert!(ctx.calls.is_empty());
    assert!(builder.worklist().is_empty());
}

#[test]
fn unknown_dynamic_calls_without_callees_do_nothing() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let resolver = FakeUnknownResolver {
        signature_method: None,
        arg_methods: Vec::new(),
    };
    let mut sink = RecordingSink { edges: Vec::new(), reachable: false };
    let provider = OneCallee { info: None };
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 4 };
    builder.handle_unknown_dynamic_call(
        &unknown_input(),
        &resolver,
        &mut sink,
        &clone_call,
        &provider,
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    assert!(sink.edges.is_empty());
    assert!(builder.worklist().is_empty());
}

fn singleton_statements() -> Vec<FuncStmt> {
    let object = local_value(1, "obj");
    let static_field = super::PagValue::StaticField {
        value_id: 3,
        field_key: "Holder.value".to_string(),
    };
    let returned = local_value(2, "ret");
    vec![
        FuncStmt::Assign(super::AssignStmtInfo::new(
            1,
            object.clone(),
            super::PagValue::NewExpr { value_id: 7 },
            super::PagNodeKind::LocalVar,
            super::PagNodeKind::HeapObj,
            AssignStmtShape::new(StmtOperand::local("obj"), StmtOperand::NewExpr),
        )),
        FuncStmt::Assign(super::AssignStmtInfo::new(
            2,
            static_field.clone(),
            object,
            super::PagNodeKind::RefVar,
            super::PagNodeKind::LocalVar,
            AssignStmtShape::new(StmtOperand::StaticField { is_function_type: false }, StmtOperand::local("obj")),
        )),
        FuncStmt::Assign(super::AssignStmtInfo::new(
            3,
            returned,
            static_field,
            super::PagNodeKind::LocalVar,
            super::PagNodeKind::RefVar,
            AssignStmtShape::new(StmtOperand::local("ret"), StmtOperand::StaticField { is_function_type: false }),
        )),
    ]
}

#[test]
fn singleton_functions_are_queued_in_the_dummy_context() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let returns = vec![local_value(2, "ret")];
    let cs = builder.build_func_pag_and_add_to_worklist(super::CSFuncID::new(5, 7), &singleton_statements(), &EmptyCallGraphQueries, true, &returns);
    assert_eq!(cs, super::CSFuncID::new(super::DUMMY_CID, 7));
    assert_eq!(builder.worklist(), &[super::CSFuncID::new(super::DUMMY_CID, 7)]);
}

#[test]
fn non_static_functions_keep_their_context() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let returns = vec![local_value(2, "ret")];
    let cs = builder.build_func_pag_and_add_to_worklist(super::CSFuncID::new(5, 7), &singleton_statements(), &EmptyCallGraphQueries, false, &returns);
    assert_eq!(cs, super::CSFuncID::new(5, 7));
}

#[test]
fn real_this_local_replaces_the_placeholder_this() {
    let this_local = local_value(1, "this");
    let concrete = local_value(9, "this");
    assert_eq!(super::real_this_local(&this_local, Some(&concrete)), concrete);
    assert_eq!(super::real_this_local(&this_local, None), this_local);
    let other = local_value(2, "obj");
    assert_eq!(super::real_this_local(&other, Some(&concrete)), other);
}

#[test]
fn arrow_functions_get_their_this_from_the_outer_node() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let arrow_obj = builder.pag_mut().add_node(
        super::PagNodeKind::Function,
        Some(0),
        super::PagValue::Function {
            value_id: 1,
            signature_key: "arrow".to_string(),
        },
        None,
    );
    let outer = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, local_value(2, "this"), None);
    let this_ref = this_ref(3);
    assert!(builder.setup_arrow_function_this("%AM0", 4, &this_ref, Some(arrow_obj), Some(outer)));
    assert!(builder.pag().edges().iter().any(|edge| edge.kind == PagEdgeKind::This && edge.src == outer));
    assert_eq!(builder.retrigger_nodes().collect::<Vec<_>>(), vec![outer]);
    let arrow_node = builder.pag().get_node(arrow_obj).expect("arrow node");
    match &arrow_node.data {
        crate::graph::pta::pag::PagNodeData::Func(func) => assert!(func.this_pt.is_some()),
        _ => panic!("expected function data"),
    }
}

#[test]
fn arrow_function_this_setup_requires_the_arrow_name_and_an_outer_node() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    assert!(!builder.setup_arrow_function_this("regular", 4, &this_ref(3), None, None));
    assert!(!builder.setup_arrow_function_this("%AM0", 4, &this_ref(3), None, None));
    assert!(builder.pag().edges().is_empty());
}

#[test]
fn find_this_node_for_method_honors_the_context() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let this_local = local_value(1, "this");
    let zero = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, this_local.clone(), None);
    let two = builder.pag_mut().get_or_new_node(2, super::PagNodeKind::LocalVar, this_local.clone(), None);
    assert_eq!(builder.find_this_node_for_method(&this_local, Some(2)), Some(two));
    assert_eq!(builder.find_this_node_for_method(&this_local, None), Some(zero));
    assert_eq!(builder.find_this_node_for_method(&local_value(9, "absent"), None), None);
}

struct FakeExternalResolver {
    default_source: Option<(super::PagValue, super::PagValue)>,
    export_source: Option<(super::PagValue, super::PagValue)>,
}

impl super::ExternalScopeResolver for FakeExternalResolver {
    fn default_method_source(&self, value: &super::PagValue, _func_id: u32) -> Option<super::PagValue> {
        self.default_source.as_ref().and_then(|(key, source)| if key == value { Some(source.clone()) } else { None })
    }

    fn export_source(&self, value: &super::PagValue, _func_id: u32) -> Option<super::PagValue> {
        self.export_source.as_ref().and_then(|(key, source)| if key == value { Some(source.clone()) } else { None })
    }
}

fn external_local(value_id: u32, name: &str) -> super::ExternalScopeValue {
    super::ExternalScopeValue::Local {
        value: local_value(value_id, name),
        has_declaring_stmt: false,
        is_this: false,
        has_type: true,
    }
}

fn empty_ctx() -> FakeSelector {
    FakeSelector { calls: Vec::new(), next_cid: 6 }
}

#[test]
fn external_locals_get_inter_procedural_edges_and_queue_the_source_function() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let external = local_value(9, "exported");
    let source = local_value(8, "source");
    let resolver = FakeExternalResolver {
        default_source: Some((external.clone(), source.clone())),
        export_source: None,
    };
    let mut ctx = empty_ctx();
    builder.handle_value_from_external_scope(
        &external_local(9, "exported"),
        7,
        None,
        &resolver,
        &FuncQuery {
            src_func_of: &|value: &super::PagValue| if *value == source { Some(9) } else { None },
            stmts_for: &|_| Vec::new(),
        },
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    let inter = builder.inter_func_pag(7).expect("inter func pag");
    assert_eq!(inter.get_inter_procedural_edges().len(), 1);
    let edge = inter.get_inter_procedural_edges().iter().next().expect("edge");
    assert_eq!(edge.kind, PagEdgeKind::InterProceduralCopy);
    assert_eq!(edge.src, source);
    assert_eq!(builder.get_export_variable_map(&source), std::slice::from_ref(&external));
    assert_eq!(builder.worklist(), &[super::CSFuncID::new(6, 9)]);
}

#[test]
fn external_scope_skips_locals_with_declaring_statements_this_and_untyped_values() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let resolver = FakeExternalResolver {
        default_source: Some((local_value(9, "x"), local_value(8, "src"))),
        export_source: None,
    };
    let mut ctx = empty_ctx();
    let mut declared = external_local(9, "x");
    if let super::ExternalScopeValue::Local { has_declaring_stmt, .. } = &mut declared {
        *has_declaring_stmt = true;
    }
    builder.handle_value_from_external_scope(
        &declared,
        7,
        None,
        &resolver,
        &FuncQuery {
            src_func_of: &|_| None,
            stmts_for: &|_| Vec::new(),
        },
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    let mut this = external_local(9, "this");
    if let super::ExternalScopeValue::Local { is_this, .. } = &mut this {
        *is_this = true;
    }
    builder.handle_value_from_external_scope(
        &this,
        7,
        None,
        &resolver,
        &FuncQuery {
            src_func_of: &|_| None,
            stmts_for: &|_| Vec::new(),
        },
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    let mut untyped = external_local(9, "x");
    if let super::ExternalScopeValue::Local { has_type, .. } = &mut untyped {
        *has_type = false;
    }
    builder.handle_value_from_external_scope(
        &untyped,
        7,
        None,
        &resolver,
        &FuncQuery {
            src_func_of: &|_| None,
            stmts_for: &|_| Vec::new(),
        },
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    assert!(builder.inter_func_pag(7).is_none());
}

#[test]
fn external_field_refs_recurse_on_the_base_with_the_field_as_origin() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let field = super::PagValue::InstanceField {
        value_id: 2,
        base_value_id: 1,
        field_key: "obj.f".to_string(),
    };
    let base = local_value(9, "obj");
    let source = local_value(8, "source");
    let resolver = FakeExternalResolver {
        default_source: None,
        export_source: Some((base.clone(), source.clone())),
    };
    let mut ctx = empty_ctx();
    let value = super::ExternalScopeValue::InstanceField {
        field: field.clone(),
        base: Box::new(external_local(9, "obj")),
    };
    builder.handle_value_from_external_scope(
        &value,
        7,
        None,
        &resolver,
        &FuncQuery {
            src_func_of: &|_| None,
            stmts_for: &|_| Vec::new(),
        },
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    let inter = builder.inter_func_pag(7).expect("inter func pag");
    assert!(inter.get_inter_procedural_edges().is_empty(), "field destinations only record the export-base use");
    let base_local = super::PagValue::Local { value_id: 1, name: String::new() };
    assert_eq!(builder.get_export_variable_map(&source), &[base_local]);
}

#[test]
fn inter_func_edges_connect_all_exported_nodes_and_retrigger_them() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let external = local_value(9, "exported");
    let source = local_value(8, "source");
    let mut ctx = empty_ctx();
    builder.handle_value_from_external_scope(
        &external_local(9, "exported"),
        7,
        None,
        &FakeExternalResolver {
            default_source: Some((external.clone(), source.clone())),
            export_source: None,
        },
        &FuncQuery {
            src_func_of: &|_| None,
            stmts_for: &|_| Vec::new(),
        },
        &mut CallContext {
            ctx: &mut ctx,
            queries: &EmptyCallGraphQueries,
        },
    );
    let zero = builder.pag_mut().get_or_new_node(0, super::PagNodeKind::LocalVar, source.clone(), None);
    let two = builder.pag_mut().get_or_new_node(2, super::PagNodeKind::LocalVar, source.clone(), None);
    assert!(builder.add_edges_from_inter_func_pag(7, 5));
    assert_eq!(builder.pag().edges().len(), 2);
    assert!(builder.pag().edges().iter().all(|edge| edge.kind == PagEdgeKind::InterProceduralCopy));
    let mut retriggered = builder.take_retrigger_nodes();
    retriggered.sort_unstable();
    assert_eq!(retriggered, vec![zero, two]);
    assert!(!builder.add_edges_from_inter_func_pag(8, 0), "no inter-procedural edges means nothing to do");
}

#[test]
fn updated_nodes_union_and_reset() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut first = super::PtsData::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
    first.insert(1);
    let mut second = super::PtsData::new(crate::graph::pta::pts_ds::PtsCollectionType::Set);
    second.insert(2);
    builder.add_updated_node(5, &first);
    builder.add_updated_node(5, &second);
    let updated = builder.get_updated_nodes().get(&5).expect("updated node");
    assert_eq!(updated.iter_items(), vec![1, 2]);
    builder.reset_updated_nodes();
    assert!(builder.get_updated_nodes().is_empty());
}

#[test]
fn build_for_entries_lowers_every_entry_once() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    let mut ctx = FakeSelector { calls: Vec::new(), next_cid: 0 };
    let statements = |func_id: u32| {
        vec![FuncStmt::Assign(assign_info(
            func_id * 10,
            local_value(func_id, "b"),
            local_value(func_id + 100, "a"),
            AssignStmtShape::new(StmtOperand::local("b"), StmtOperand::local("a")),
        ))]
    };
    assert!(builder.build_for_entries(&[1, 2], &statements, &EmptyCallGraphQueries, &mut ctx, &|_| false, &|_| Vec::new()));
    assert_eq!(builder.handled_count(), 2);
    assert_eq!(builder.num_total_function(), 2);
    assert!(builder.worklist().is_empty());
    assert_eq!(builder.pag().node_count(), 4, "each entry copies two locals");
    assert_eq!(builder.func_handled_this_round().len(), 2);
}

#[test]
fn handle_reachable_without_worklist_is_a_no_op() {
    let mut builder = super::PagBuilder::new(
        super::Pag::new(crate::graph::pta::pts_ds::PtsCollectionType::Set),
        crate::graph::pta::config::PtaAnalysisScale::WholeProgram,
    );
    assert!(!builder.handle_reachable());
}
