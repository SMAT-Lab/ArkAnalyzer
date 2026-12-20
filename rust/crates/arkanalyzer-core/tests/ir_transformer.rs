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

use arkanalyzer_core::base::ir::{IrArena, StmtKind, ValueData};
use arkanalyzer_core::frontend::arkts::lowering::ir_transformer::IrTransformer;
use arkanalyzer_core::registry::Registry;

fn transform_stmts(src: &str) -> (Registry, IrArena, Vec<arkanalyzer_core::base::ir::StmtId>) {
    let mut reg = Registry::new();
    let mut arena = IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let mut it = IrTransformer::new(&mut arena, 0);
    let stmts = it.ts_node_to_stmts(&mut arena, &mut reg, &ast, stmt, &utf16);
    (reg, arena, stmts)
}

#[test]
fn return_expression_materializes() {
    let (_reg, arena, stmts) = transform_stmts("return a + b;");
    assert_eq!(stmts.len(), 2);
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[1]).kind, StmtKind::Return { .. }));
}

#[test]
fn return_void() {
    let (_reg, arena, stmts) = transform_stmts("return;");
    assert_eq!(stmts.len(), 1);
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::ReturnVoid));
}

#[test]
fn return_local_no_materialize() {
    let (_reg, arena, stmts) = transform_stmts("return x;");
    assert_eq!(stmts.len(), 1);
    if let StmtKind::Return { op } = arena.stmt(stmts[0]).kind {
        assert!(matches!(arena.value(op), ValueData::Local(_)));
    } else {
        panic!("expected return");
    }
}

#[test]
fn expression_statement_call_invoke() {
    let (_reg, arena, stmts) = transform_stmts("foo();");
    assert_eq!(stmts.len(), 1);
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Invoke { .. }));
}

#[test]
fn expression_statement_binop_materializes() {
    let (_reg, arena, stmts) = transform_stmts("a + b;");
    assert_eq!(stmts.len(), 1);
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }));
}

#[test]
fn expression_statement_assignment_no_extra() {
    let (_reg, arena, stmts) = transform_stmts("a = b;");
    assert_eq!(stmts.len(), 1);
    if let StmtKind::Assign { left, right } = arena.stmt(stmts[0]).kind {
        assert!(matches!(arena.value(left), ValueData::Local(_)));
        assert!(matches!(arena.value(right), ValueData::Local(_)));
    } else {
        panic!("expected assign");
    }
}

#[test]
fn variable_statement_const_flag() {
    let (_reg, arena, stmts) = transform_stmts("const x = 5;");
    assert_eq!(stmts.len(), 1);
    if let StmtKind::Assign { left, right } = arena.stmt(stmts[0]).kind {
        if let ValueData::Local(l) = arena.value(left) {
            let name_id = l.name_id;
            assert_eq!(arena.strings.get(name_id), "x");
            assert!(l.get_const_flag());
        } else {
            panic!("expected local");
        }
        assert!(matches!(arena.value(right), ValueData::Constant(_)));
    } else {
        panic!("expected assign");
    }
}

#[test]
fn variable_statement_let_not_const() {
    let (_reg, arena, stmts) = transform_stmts("let y = 6;");
    assert_eq!(stmts.len(), 1);
    if let StmtKind::Assign { left, .. } = arena.stmt(stmts[0]).kind {
        if let ValueData::Local(l) = arena.value(left) {
            assert!(!l.get_const_flag());
        } else {
            panic!("expected local");
        }
    } else {
        panic!("expected assign");
    }
}

#[test]
fn block_multiple_statements() {
    let (_reg, arena, stmts) = transform_stmts("{ a = b; foo(); }");
    assert_eq!(stmts.len(), 2);
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Assign { .. }));
    assert!(matches!(arena.stmt(stmts[1]).kind, StmtKind::Invoke { .. }));
}

#[test]
fn throw_statement() {
    let (_reg, arena, stmts) = transform_stmts("throw e;");
    assert_eq!(stmts.len(), 1);
    assert!(matches!(arena.stmt(stmts[0]).kind, StmtKind::Throw { .. }));
}
