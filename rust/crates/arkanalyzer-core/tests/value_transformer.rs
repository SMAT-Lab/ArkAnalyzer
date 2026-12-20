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

use arkanalyzer_core::base::ir::StringIntern;
use arkanalyzer_core::base::r#type::TypeData;
use arkanalyzer_core::frontend::arkts::lowering::value_transformer::literal_node_to_value;
use arkanalyzer_core::registry::Registry;

fn lit_const(src: &str) -> (Registry, StringIntern, arkanalyzer_core::base::constant::Constant) {
    let mut reg = Registry::new();
    let mut strings = StringIntern::default();
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    let decl_list = arena.get(stmt).node_field("declarationList").unwrap();
    let decl = arena.get(decl_list).nodes_field("declarations")[0];
    let expr = arena.get(decl).node_field("initializer").unwrap();
    let c = literal_node_to_value(&mut strings, &mut reg, &arena, expr, &utf16).unwrap();
    (reg, strings, c)
}

#[test]
fn number_literal_keeps_source_text() {
    let (mut reg, strings, c) = lit_const("const x = 42;");
    assert_eq!(c.get_value(&strings), "42");
    assert_eq!(c.get_type_id(), reg.number_type_id());
    let (mut reg2, strings2, c2) = lit_const("const x = 0x10;");
    assert_eq!(c2.get_value(&strings2), "0x10");
    assert_eq!(c2.get_type_id(), reg2.number_type_id());
}

#[test]
fn string_literal_decoded() {
    let (mut reg, strings, c) = lit_const("const x = 'foo';");
    assert_eq!(c.get_value(&strings), "foo");
    assert_eq!(c.get_type_id(), reg.string_type_id());
}

#[test]
fn boolean_null() {
    let (mut reg, strings, c) = lit_const("const x = true;");
    assert_eq!(c.get_value(&strings), "true");
    assert_eq!(c.get_type_id(), reg.boolean_type_id());
    let (mut reg, strings, c) = lit_const("const x = false;");
    assert_eq!(c.get_value(&strings), "false");
    assert_eq!(c.get_type_id(), reg.boolean_type_id());
    let (mut reg, strings, c) = lit_const("const x = null;");
    assert_eq!(c.get_value(&strings), "null");
    assert_eq!(c.get_type_id(), reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false));
}

#[test]
fn bigint_literal() {
    let (mut reg, strings, c) = lit_const("const x = 123n;");
    assert_eq!(c.get_value(&strings), "123n");
    assert_eq!(c.get_type_id(), reg.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false));
}

#[test]
fn non_literal_returns_none() {
    let mut reg = Registry::new();
    let src = "const x = y;";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    let decl_list = arena.get(stmt).node_field("declarationList").unwrap();
    let decl = arena.get(decl_list).nodes_field("declarations")[0];
    let expr = arena.get(decl).node_field("initializer").unwrap();
    let mut strings = arkanalyzer_core::base::ir::StringIntern::default();
    assert!(literal_node_to_value(&mut strings, &mut reg, &arena, expr, &utf16).is_none());
}

fn transform_expr(src: &str) -> (Registry, arkanalyzer_core::base::ir::IrArena, arkanalyzer_core::base::ir::ValueId) {
    let mut reg = Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let decl_list = ast.get(stmt).node_field("declarationList").unwrap();
    let decl = ast.get(decl_list).nodes_field("declarations")[0];
    let expr = ast.get(decl).node_field("initializer").unwrap();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, 0);
    let result = vt.ts_node_to_value_and_stmts(&mut arena, &mut reg, &ast, expr, &utf16);
    (reg, arena, result.value)
}

#[test]
fn binary_normal_and_condition() {
    let (mut reg, arena, v) = transform_expr("const x = a + b;");
    let str_id = reg.string_type_id();
    assert_eq!(arena.value_to_string(&reg, v, str_id), "a + b");
    assert!(matches!(arena.value(v), arkanalyzer_core::base::ir::ValueData::NormalBinopExpr { .. }));
    let (mut reg2, arena2, v2) = transform_expr("const x = a < b;");
    let str_id2 = reg2.string_type_id();
    assert_eq!(arena2.value_to_string(&reg2, v2, str_id2), "a < b");
    assert!(matches!(arena2.value(v2), arkanalyzer_core::base::ir::ValueData::ConditionExpr { .. }));
}

#[test]
fn binary_instanceof() {
    let (mut reg, arena, r) = transform_full("const x = a instanceof Foo;");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(r.stmts.len(), 1);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        let str_id = reg.string_type_id();
        assert_eq!(arena.value_to_string(&reg, right, str_id), "a instanceof Foo");
    } else {
        panic!("expected instanceof assign");
    }
}

#[test]
fn identifier_and_this() {
    let (reg, arena, v) = transform_expr("const x = y;");
    assert!(matches!(arena.value(v), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(arena.value_to_string(&reg, v, 0), "y");
    let (reg2, arena2, v2) = transform_expr("const x = this;");
    assert_eq!(arena2.value_to_string(&reg2, v2, 0), "this");
}

#[test]
fn prebuild_stmts_parameters_and_this() {
    let mut reg = Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let num = reg.number_type_id();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, num);
    let params = vec![("a".to_string(), num), ("b".to_string(), num)];
    let stmts = vt.prebuild_stmts(&mut arena, &params, &indexmap::IndexMap::new());
    assert_eq!(stmts.len(), 3);
    assert_eq!(arena.stmt_to_string(&reg, stmts[0], 0), "a = parameter0: number");
    assert_eq!(arena.stmt_to_string(&reg, stmts[1], 0), "b = parameter1: number");
    assert_eq!(arena.stmt_to_string(&reg, stmts[2], 0), "this = this: number");
}

fn transform_full(
    src: &str,
) -> (
    Registry,
    arkanalyzer_core::base::ir::IrArena,
    arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueAndStmts,
) {
    let mut reg = Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let decl_list = ast.get(stmt).node_field("declarationList").unwrap();
    let decl = ast.get(decl_list).nodes_field("declarations")[0];
    let expr = ast.get(decl).node_field("initializer").unwrap();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, 0);
    let result = vt.ts_node_to_value_and_stmts(&mut arena, &mut reg, &ast, expr, &utf16);
    (reg, arena, result)
}

#[test]
fn property_access_simple_base() {
    let (_reg, arena, result) = transform_full("const x = obj.field;");
    assert!(matches!(arena.value(result.value), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }));
    assert!(result.stmts.is_empty());
    if let arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { base, .. } = arena.value(result.value) {
        assert!(matches!(arena.value(*base), arkanalyzer_core::base::ir::ValueData::Local(_)));
    }
}

#[test]
fn property_access_complex_base_generates_temp() {
    let (_reg, arena, result) = transform_full("const x = (a + b).field;");
    assert!(matches!(arena.value(result.value), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }));
    assert!(!result.stmts.is_empty());
    if let arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { base, .. } = arena.value(result.value) {
        if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(*base) {
            assert_eq!(arena.strings.get(l.name_id), "%0");
        } else {
            panic!("base should be temp local");
        }
    }
}

#[test]
fn more_than_one_address_classification() {
    use arkanalyzer_core::base::ir::{LocalData, ValueData};
    use arkanalyzer_core::frontend::arkts::lowering::value_transformer::more_than_one_address;
    let mut strings = arkanalyzer_core::base::ir::StringIntern::default();
    let local = ValueData::Local(LocalData::new(strings.intern("x"), 0));
    assert!(!more_than_one_address(&local));
    assert!(more_than_one_address(&ValueData::NormalBinopExpr {
        binop: Box::new(arkanalyzer_core::base::ir::BinopExprData::new(
            arkanalyzer_core::base::ir::ValueId::from(0),
            arkanalyzer_core::base::ir::ValueId::from(0),
            0,
            arkanalyzer_core::base::operators::BinaryOperator::Addition
        ))
    }));
}

#[test]
fn call_static_invoke() {
    let (_reg, arena, result) = transform_full("const x = foo();");
    assert!(matches!(arena.value(result.value), arkanalyzer_core::base::ir::ValueData::StaticInvokeExpr { .. }));
}

#[test]
fn call_instance_invoke() {
    let (_reg, arena, result) = transform_full("const x = obj.method();");
    assert!(matches!(arena.value(result.value), arkanalyzer_core::base::ir::ValueData::InstanceInvokeExpr { .. }));
    assert!(result.stmts.is_empty());
}

#[test]
fn call_with_args_and_spread() {
    let (_reg, arena, result) = transform_full("const x = foo(a, ...arr);");
    if let arkanalyzer_core::base::ir::ValueData::StaticInvokeExpr { invoke } = arena.value(result.value) {
        assert_eq!(arena.invoke_args_of(invoke).len(), 2);
        assert_eq!(invoke.spread_flags, Some(Box::new(vec![false, true])));
    } else {
        panic!("expected static invoke");
    }
}

#[test]
fn call_complex_arg_generates_temp() {
    let (_reg, arena, result) = transform_full("const x = foo(a + b);");
    assert!(!result.stmts.is_empty());
    if let arkanalyzer_core::base::ir::ValueData::StaticInvokeExpr { invoke } = arena.value(result.value) {
        assert_eq!(arena.invoke_args_of(invoke).len(), 1);
        if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(arena.invoke_args_of(invoke)[0]) {
            assert_eq!(arena.strings.get(l.name_id), "%0");
        } else {
            panic!("arg should be temp local");
        }
    }
}

#[test]
fn prefix_unary_neg_not_plus() {
    let (mut reg, arena, r) = transform_full("const x = -y;");
    let str_id = reg.string_type_id();
    assert_eq!(arena.value_to_string(&reg, r.value, str_id), "-y");
    let (mut reg2, arena2, r2) = transform_full("const x = !y;");
    let str_id2 = reg2.string_type_id();
    assert_eq!(arena2.value_to_string(&reg2, r2.value, str_id2), "!y");
    let (_reg3, arena3, r3) = transform_full("const x = +y;");
    assert!(matches!(arena3.value(r3.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
}

#[test]
fn prefix_unary_complex_operand_generates_temp() {
    let (_reg, arena, r) = transform_full("const x = -(a + b);");
    assert!(!r.stmts.is_empty());
    if let arkanalyzer_core::base::ir::ValueData::UnopExpr { op, .. } = arena.value(r.value) {
        if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(*op) {
            assert_eq!(arena.strings.get(l.name_id), "%0");
        } else {
            panic!("operand should be temp local");
        }
    } else {
        panic!("expected unop");
    }
}

#[test]
fn typeof_delete_void() {
    let (mut reg, arena, r) = transform_full("const x = typeof y;");
    let str_id = reg.string_type_id();
    assert_eq!(arena.value_to_string(&reg, r.value, str_id), "typeof y");
    let (_reg2, arena2, r2) = transform_full("const x = delete obj.field;");
    assert!(matches!(arena2.value(r2.value), arkanalyzer_core::base::ir::ValueData::DeleteExpr { .. }));
    let (_reg3, arena3, r3) = transform_full("const x = void y;");
    assert!(matches!(arena3.value(r3.value), arkanalyzer_core::base::ir::ValueData::Constant(_)));
    assert!(!r3.stmts.is_empty());
}

#[test]
fn as_cast_and_non_null() {
    let (mut reg, arena, r) = transform_full("const x = y as number;");
    let str_id = reg.string_type_id();
    assert_eq!(arena.value_to_string(&reg, r.value, str_id), "<number>y");
    let (_reg2, arena2, r2) = transform_full("const x = y!;");
    assert!(matches!(arena2.value(r2.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
}

#[test]
fn await_and_yield() {
    let (_reg, arena, r) = transform_full("const x = await foo();");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::AwaitExpr { .. }));
    assert!(!r.stmts.is_empty());
    let (mut reg2, arena2, r2) = transform_full("const x = yield y;");
    let str_id2 = reg2.string_type_id();
    assert_eq!(arena2.value_to_string(&reg2, r2.value, str_id2), "yield y");
}

#[test]
fn new_expression_basic() {
    let (_reg, arena, r) = transform_full("const x = new Foo();");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(r.stmts.len(), 2);
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(r.value) {
        assert_eq!(arena.strings.get(l.name_id), "%0");
    }
}

#[test]
fn new_expression_with_args() {
    let (_reg, arena, r) = transform_full("const x = new Foo(a, b);");
    assert_eq!(r.stmts.len(), 2);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[1]).kind {
        if let arkanalyzer_core::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } = arena.value(right) {
            assert_eq!(arena.invoke_args_of(invoke).len(), 2);
        } else {
            panic!("expected instance invoke for constructor");
        }
    } else {
        panic!("expected assign stmt");
    }
}

#[test]
fn new_expression_object_builtin() {
    let (_reg, arena, r) = transform_full("const x = new Object();");
    assert_eq!(r.stmts.len(), 2);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::NewExpr { .. }));
    } else {
        panic!("expected new expr assign");
    }
}

#[test]
fn element_access_dynamic_field() {
    let (_reg, arena, r) = transform_full("const x = obj[key];");
    if let arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { field, .. } = arena.value(r.value) {
        assert!(field.is_dynamic());
    } else {
        panic!("expected dynamic instance field ref");
    }
    assert!(r.stmts.is_empty());
}

#[test]
fn element_access_complex_base_generates_temp() {
    let (_reg, arena, r) = transform_full("const x = (a + b)[key];");
    assert!(!r.stmts.is_empty());
    if let arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { base, .. } = arena.value(r.value) {
        if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(*base) {
            assert_eq!(arena.strings.get(l.name_id), "%0");
        } else {
            panic!("base should be temp local");
        }
    } else {
        panic!("expected instance field ref");
    }
}

#[test]
fn element_access_complex_index_generates_temp() {
    let (_reg, arena, r) = transform_full("const x = obj[a + b];");
    assert!(!r.stmts.is_empty());
    if let arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. } = arena.value(r.value) {
    } else {
        panic!("expected instance field ref");
    }
}

#[test]
fn assignment_simple() {
    let (mut reg, arena, r) = transform_full("const x = (a = b);");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(r.stmts.len(), 1);
    let str_id = reg.string_type_id();
    assert_eq!(arena.stmt_to_string(&reg, r.stmts[0], str_id), "a = b");
}

#[test]
fn assignment_both_multi_address_materializes_right() {
    let (_reg, arena, r) = transform_full("const x = (obj.f = a + b);");
    assert!(!r.stmts.is_empty());
    let last = r.stmts[r.stmts.len() - 1];
    if let arkanalyzer_core::base::ir::StmtKind::Assign { left, right } = arena.stmt(last).kind {
        assert!(matches!(arena.value(left), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }));
        if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(right) {
            assert_eq!(arena.strings.get(l.name_id), "%0");
        } else {
            panic!("right should be temp local");
        }
    } else {
        panic!("expected assign");
    }
}

#[test]
fn compound_assignment_local() {
    let (mut reg, arena, r) = transform_full("const x = (a += b);");
    assert_eq!(r.stmts.len(), 1);
    let str_id = reg.string_type_id();
    assert_eq!(arena.stmt_to_string(&reg, r.stmts[0], str_id), "a = a + b");
}

#[test]
fn compound_assignment_field_ref_reads_to_temp() {
    let (_reg, arena, r) = transform_full("const x = (obj.f += b);");
    assert_eq!(r.stmts.len(), 2);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { left, right } = arena.stmt(r.stmts[0]).kind {
        if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(left) {
            assert_eq!(arena.strings.get(l.name_id), "%0");
        } else {
            panic!("read target should be temp");
        }
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }));
    } else {
        panic!("expected read assign");
    }
    if let arkanalyzer_core::base::ir::StmtKind::Assign { left, .. } = arena.stmt(r.stmts[1]).kind {
        assert!(matches!(arena.value(left), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }));
    } else {
        panic!("expected write assign");
    }
}

#[test]
fn array_literal_homogeneous() {
    let (_reg, arena, result) = transform_full("const x = [1, 2, 3];");
    assert!(matches!(arena.value(result.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(result.stmts.len(), 4);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(result.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::NewArrayExpr { .. }));
    } else {
        panic!("expected array creation assign");
    }
    if let arkanalyzer_core::base::ir::StmtKind::Assign { left, .. } = arena.stmt(result.stmts[1]).kind {
        assert!(matches!(arena.value(left), arkanalyzer_core::base::ir::ValueData::ArrayRef { .. }));
    } else {
        panic!("expected element assign");
    }
}

#[test]
fn array_literal_empty() {
    let (_reg, arena, result) = transform_full("const x = [];");
    assert_eq!(result.stmts.len(), 1);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(result.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::NewArrayExpr { .. }));
    } else {
        panic!("expected array creation assign");
    }
}

#[test]
fn array_literal_complex_element_temp() {
    let (_reg, arena, result) = transform_full("const x = [a + b];");
    assert_eq!(result.stmts.len(), 3);
    assert!(matches!(arena.stmt(result.stmts[0]).kind, arkanalyzer_core::base::ir::StmtKind::Assign { .. }));
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(result.stmts[1]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::NewArrayExpr { .. }));
    } else {
        panic!("expected array creation assign");
    }
    if let arkanalyzer_core::base::ir::StmtKind::Assign { left, .. } = arena.stmt(result.stmts[2]).kind {
        assert!(matches!(arena.value(left), arkanalyzer_core::base::ir::ValueData::ArrayRef { .. }));
    } else {
        panic!("expected element assign");
    }
}

fn transform_stmt_expr(
    src: &str,
) -> (
    arkanalyzer_core::registry::Registry,
    arkanalyzer_core::base::ir::IrArena,
    arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueAndStmts,
) {
    let mut reg = arkanalyzer_core::registry::Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let expr = ast.get(stmt).node_field("expression").unwrap();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, 0);
    let result = vt.ts_node_to_value_and_stmts(&mut arena, &mut reg, &ast, expr, &utf16);
    (reg, arena, result)
}

#[test]
fn postfix_increment_expression_context() {
    let (_reg, arena, r) = transform_full("const x = a++;");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(r.stmts.len(), 2);
    let mut found_binop = false;
    let mut op2_is_one = false;
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*s).kind
            && let arkanalyzer_core::base::ir::ValueData::NormalBinopExpr { binop } = arena.value(right)
            && binop.operator == "+"
        {
            found_binop = true;
            if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(binop.op2)
                && c.get_value(&arena.strings) == "1"
            {
                op2_is_one = true;
            }
        }
    }
    assert!(found_binop);
    assert!(op2_is_one);
}

#[test]
fn postfix_decrement_expression_context() {
    let (_reg, arena, r) = transform_full("const x = a--;");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    let mut found_binop = false;
    let mut op2_is_one = false;
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*s).kind
            && let arkanalyzer_core::base::ir::ValueData::NormalBinopExpr { binop } = arena.value(right)
            && binop.operator == "-"
        {
            found_binop = true;
            if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(binop.op2)
                && c.get_value(&arena.strings) == "1"
            {
                op2_is_one = true;
            }
        }
    }
    assert!(found_binop);
    assert!(op2_is_one);
}

#[test]
fn postfix_increment_statement_context() {
    let (_reg, arena, r) = transform_stmt_expr("a++;");
    assert_eq!(r.stmts.len(), 1);
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(r.value) {
        assert_eq!(arena.strings.get(l.name_id), "a");
    } else {
        panic!("expected local");
    }
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        if let arkanalyzer_core::base::ir::ValueData::NormalBinopExpr { binop } = arena.value(right) {
            assert_eq!(binop.operator, "+");
        } else {
            panic!("expected normal binop");
        }
    } else {
        panic!("expected assign");
    }
}

#[test]
fn conditional_linear_ir() {
    let (_reg, arena, r) = transform_full("const x = a ? b : c;");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert!(r.stmts.iter().any(|&s| matches!(arena.stmt(s).kind, arkanalyzer_core::base::ir::StmtKind::If { .. })));
    let mut if_true = 0;
    let mut if_false = 0;
    let mut end = 0;
    let mut result_assigns = 0;
    for s in &r.stmts {
        match &arena.stmt(*s).kind {
            arkanalyzer_core::base::ir::StmtKind::Dummy { .. } => {
                let marker = arena.stmt_dummy_marker(*s).unwrap_or_default();
                if marker.starts_with("ConditionalOperatorIfTrue") {
                    if_true += 1;
                }
                if marker.starts_with("ConditionalOperatorIfFalse") {
                    if_false += 1;
                }
                if marker.starts_with("ConditionalOperatorEnd") {
                    end += 1;
                }
            }
            arkanalyzer_core::base::ir::StmtKind::Assign { left, .. } if *left == r.value => {
                result_assigns += 1;
            }
            _ => {}
        }
    }
    assert_eq!(if_true, 1);
    assert_eq!(if_false, 1);
    assert_eq!(end, 1);
    assert_eq!(result_assigns, 2);
}

fn transform_with_class(
    src: &str,
) -> (
    arkanalyzer_core::registry::Registry,
    arkanalyzer_core::base::ir::IrArena,
    arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueAndStmts,
    arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer,
) {
    let mut reg = arkanalyzer_core::registry::Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let decl_list = ast.get(stmt).node_field("declarationList").unwrap();
    let decl = ast.get(decl_list).nodes_field("declarations")[0];
    let expr = ast.get(decl).node_field("initializer").unwrap();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, 0);
    let mut cls = arkanalyzer_core::model::ark_class::ArkClass::new(1, None);
    cls.set_signature(&mut reg, &arkanalyzer_core::model::ark_signature::ClassSignature::new("C", 1, None));
    cls.set_category(arkanalyzer_core::model::ark_class::class_category::CLASS);
    vt.set_model_context(cls, None);
    let result = vt.ts_node_to_value_and_stmts(&mut arena, &mut reg, &ast, expr, &utf16);
    (reg, arena, result, vt)
}

#[test]
fn arrow_function_type() {
    let (reg, arena, r, vt) = transform_with_class("const f = () => { return 1; };");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    let type_id = if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(r.value) {
        l.type_id
    } else {
        panic!("expected local");
    };
    assert!(matches!(reg.type_canonicalizer.get(type_id), Some(arkanalyzer_core::base::r#type::TypeData::Function { .. })));
    assert_eq!(vt.pending_nested.len(), 1);
    assert!(!vt.pending_nested[0].1.blocks.is_empty());
    assert!(r.stmts.is_empty());
}

#[test]
fn function_expression_type() {
    let (reg, arena, r, vt) = transform_with_class("const f = function() { return 1; };");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    let type_id = if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(r.value) {
        l.type_id
    } else {
        panic!("expected local");
    };
    assert!(matches!(reg.type_canonicalizer.get(type_id), Some(arkanalyzer_core::base::r#type::TypeData::Function { .. })));
    assert_eq!(vt.pending_nested.len(), 1);
    assert!(!vt.pending_nested[0].1.blocks.is_empty());
}

#[test]
fn object_literal_properties() {
    let (mut reg, arena, r, vt) = transform_with_class("const o = { x: 1, y: 2 };");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::NewExpr { .. }));
    } else {
        panic!("expected new expr assign");
    }
    let mut has_constructor_invoke = false;
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*s).kind {
            if matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::InstanceInvokeExpr { .. }) {
                has_constructor_invoke = true;
            }
        }
    }
    assert!(has_constructor_invoke);
    let field_writes = r
        .stmts
        .iter()
        .filter(|&&s| match &arena.stmt(s).kind {
            arkanalyzer_core::base::ir::StmtKind::Assign { left, .. } => matches!(arena.value(*left), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }),
            _ => false,
        })
        .count();
    assert_eq!(field_writes, 2);
    assert_eq!(vt.pending_nested_classes.len(), 1);
    let anon = &vt.pending_nested_classes[0].0;
    assert_eq!(anon.get_category(), arkanalyzer_core::model::ark_class::class_category::OBJECT);
    assert!(anon.get_field_with_name(&mut reg, "x").is_some());
    assert!(anon.get_field_with_name(&mut reg, "y").is_some());
    assert!(anon.get_method_with_name(&reg, "constructor").is_some());
    assert!(!vt.pending_nested_classes[0].1.is_empty());
    assert!(!vt.pending_nested_classes[0].1[0].blocks.is_empty());
}

#[test]
fn object_literal_shorthand() {
    let (mut reg, arena, r, vt) = transform_with_class("const o = { a };");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    let field_writes = r
        .stmts
        .iter()
        .filter(|&&s| match &arena.stmt(s).kind {
            arkanalyzer_core::base::ir::StmtKind::Assign { left, .. } => matches!(arena.value(*left), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }),
            _ => false,
        })
        .count();
    assert_eq!(field_writes, 1);
    assert_eq!(vt.pending_nested_classes.len(), 1);
    let anon = &vt.pending_nested_classes[0].0;
    assert!(anon.get_field_with_name(&mut reg, "a").is_some());
}

#[test]
fn template_with_substitution() {
    let (_reg, arena, r) = transform_full("const x = `hello ${name} world`;");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(r.stmts.len(), 3);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::InstanceInvokeExpr { .. }));
    } else {
        panic!("expected toString assign");
    }
    for s in [r.stmts[1], r.stmts[2]] {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(s).kind {
            if let arkanalyzer_core::base::ir::ValueData::NormalBinopExpr { binop } = arena.value(right) {
                assert_eq!(binop.operator, "+");
            } else {
                panic!("expected normal binop");
            }
        } else {
            panic!("expected concat assign");
        }
    }
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[1]).kind {
        if let arkanalyzer_core::base::ir::ValueData::NormalBinopExpr { binop } = arena.value(right) {
            if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(binop.op1) {
                assert_eq!(c.get_value(&arena.strings), "hello ");
            } else {
                panic!("expected constant hello");
            }
        }
    }
}

#[test]
fn template_no_substitution() {
    let (_reg, arena, r) = transform_full("const x = `hello`;");
    assert!(matches!(arena.value(r.value), arkanalyzer_core::base::ir::ValueData::Constant(_)));
    if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(r.value) {
        assert_eq!(c.get_value(&arena.strings), "hello");
    } else {
        panic!("expected constant");
    }
    assert!(r.stmts.is_empty());
}

fn transform_decl_list(
    src: &str,
) -> (
    arkanalyzer_core::registry::Registry,
    arkanalyzer_core::base::ir::IrArena,
    arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueAndStmts,
) {
    let mut reg = arkanalyzer_core::registry::Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let decl_list = ast.get(stmt).node_field("declarationList").unwrap();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, 0);
    let result = vt.ts_node_to_value_and_stmts(&mut arena, &mut reg, &ast, decl_list, &utf16);
    (reg, arena, result)
}

#[test]
fn array_binding_basic() {
    let (_reg, arena, r) = transform_decl_list("const [a, b] = arr;");
    if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(r.value) {
        assert_eq!(c.get_value(&arena.strings), "undefined");
    } else {
        panic!("expected undefined const for declaration list value");
    }
    assert_eq!(r.stmts.len(), 3);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::Local(_)));
    } else {
        panic!("expected temp assign");
    }
    let mut array_ref_count = 0;
    let mut indices: Vec<String> = Vec::new();
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*s).kind
            && let arkanalyzer_core::base::ir::ValueData::ArrayRef { index, .. } = arena.value(right)
        {
            array_ref_count += 1;
            let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(*index) else {
                panic!("expected constant index");
            };
            indices.push(c.get_value(&arena.strings).to_string());
        }
    }
    assert_eq!(array_ref_count, 2);
    indices.sort();
    assert_eq!(indices, vec!["0".to_string(), "1".to_string()]);
}

#[test]
fn array_rest() {
    let (_reg, arena, r) = transform_decl_list("const [a, ...rest] = arr;");
    assert_eq!(r.stmts.len(), 3);
    let mut array_ref_count = 0;
    let mut slice_count = 0;
    let mut slice_args_ok = false;
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*s).kind {
            match arena.value(right) {
                arkanalyzer_core::base::ir::ValueData::ArrayRef { .. } => array_ref_count += 1,
                arkanalyzer_core::base::ir::ValueData::InstanceInvokeExpr { invoke, .. } => {
                    slice_count += 1;
                    let args = arena.invoke_args_of(invoke);
                    slice_args_ok = args.len() == 1 && matches!(arena.value(args[0]), arkanalyzer_core::base::ir::ValueData::Constant(c) if c.get_value(&arena.strings) == "1");
                }
                _ => {}
            }
        }
    }
    assert_eq!(array_ref_count, 1);
    assert_eq!(slice_count, 1);
    assert!(slice_args_ok);
}

#[test]
fn array_elision() {
    let (_reg, arena, r) = transform_decl_list("const [, second] = arr;");
    assert_eq!(r.stmts.len(), 2);
    let mut array_ref_count = 0;
    let mut index_ok = false;
    let mut left_name_ok = false;
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { left, right } = arena.stmt(*s).kind
            && let arkanalyzer_core::base::ir::ValueData::ArrayRef { index, .. } = arena.value(right)
        {
            array_ref_count += 1;
            if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(*index)
                && c.get_value(&arena.strings) == "1"
            {
                index_ok = true;
            }
            if let arkanalyzer_core::base::ir::ValueData::Local(l) = arena.value(left)
                && arena.strings.get(l.name_id) == "second"
            {
                left_name_ok = true;
            }
        }
    }
    assert_eq!(array_ref_count, 1);
    assert!(index_ok);
    assert!(left_name_ok);
}

#[test]
fn object_binding() {
    let (_reg, arena, r) = transform_decl_list("const {x, y: z} = obj;");
    if let arkanalyzer_core::base::ir::ValueData::Constant(c) = arena.value(r.value) {
        assert_eq!(c.get_value(&arena.strings), "undefined");
    } else {
        panic!("expected undefined const for declaration list value");
    }
    assert_eq!(r.stmts.len(), 3);
    if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(r.stmts[0]).kind {
        assert!(matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::Local(_)));
    } else {
        panic!("expected temp assign");
    }
    let mut field_ref_count = 0;
    for s in &r.stmts {
        if let arkanalyzer_core::base::ir::StmtKind::Assign { right, .. } = arena.stmt(*s).kind {
            if matches!(arena.value(right), arkanalyzer_core::base::ir::ValueData::InstanceFieldRef { .. }) {
                field_ref_count += 1;
            }
        }
    }
    assert_eq!(field_ref_count, 2);
}

#[test]
fn arrow_function_without_model_context_falls_back() {
    let mut reg = Registry::new();
    let mut arena = arkanalyzer_core::base::ir::IrArena::new();
    let src = "const f = () => { return 1; };";
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = ast.children(root)[0];
    let decl_list = ast.get(stmt).node_field("declarationList").unwrap();
    let decl = ast.get(decl_list).nodes_field("declarations")[0];
    let expr = ast.get(decl).node_field("initializer").unwrap();
    let mut vt = arkanalyzer_core::frontend::arkts::lowering::value_transformer::ValueTransformer::new(&mut arena, 0);
    let result = vt.ts_node_to_value_and_stmts(&mut arena, &mut reg, &ast, expr, &utf16);
    assert!(matches!(arena.value(result.value), arkanalyzer_core::base::ir::ValueData::Local(_)));
    assert_eq!(vt.pending_nested.len(), 1);
    assert!(!vt.pending_nested[0].1.blocks.is_empty());
}
