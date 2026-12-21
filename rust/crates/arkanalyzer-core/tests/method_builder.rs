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

use arkanalyzer_core::base::position::build_line_starts;
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::frontend::arkts::builder::method_builder::{build_method_name, build_nested_method_name, build_parameters, build_return_type};
use arkanalyzer_core::frontend::arkts::builder::ts_node2_type::TypeBuildContext;
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::registry::Registry;
use indexmap::IndexMap;

fn parse_class(src: &str) -> (arkanalyzer_parser::ast::Arena, arkanalyzer_parser::ast::NodeId, Vec<u16>) {
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    (arena, stmt, utf16)
}

#[test]
fn nested_method_name() {
    assert_eq!(build_nested_method_name("foo", "outer"), "%foo$outer");
    assert_eq!(build_nested_method_name("%AM0", "outer"), "%AM0$outer");
    assert_eq!(build_nested_method_name("%foo", "bar"), "%foo$bar");
}

#[test]
fn method_name_kinds() {
    let src = "class C { foo() {} constructor() {} get x() { return 0; } set x(v: number) {} }";
    let (arena, stmt, utf16) = parse_class(src);
    let members = arena.get(stmt).nodes_field("members");
    let mut counter = 0u32;
    let names: Vec<String> = members.iter().map(|&m| build_method_name(&arena, m, &utf16, &mut counter, None)).collect();
    assert_eq!(names, vec!["foo", "constructor", "Get-x", "Set-x"]);
}

#[test]
fn method_name_anonymous_counter() {
    let src = "class C { m() { const f = () => 1; const g = () => 2; } }";
    let (arena, stmt, utf16) = parse_class(src);
    let members = arena.get(stmt).nodes_field("members");
    let method = members[0];
    let body = arena.get(method).node_field("body").unwrap();
    let mut counter = 0u32;
    let mut arrows = Vec::new();
    fn collect_arrows(arena: &arkanalyzer_parser::ast::Arena, node: arkanalyzer_parser::ast::NodeId, out: &mut Vec<arkanalyzer_parser::ast::NodeId>) {
        if arena.get(node).kind == 219 {
            out.push(node);
        }
        for c in arena.children(node) {
            collect_arrows(arena, c, out);
        }
    }
    collect_arrows(&arena, body, &mut arrows);
    let names: Vec<String> = arrows.iter().map(|&a| build_method_name(&arena, a, &utf16, &mut counter, None)).collect();
    assert_eq!(names, vec!["%AM0", "%AM1"]);
    assert_eq!(counter, 2);
}

#[test]
fn method_name_nested() {
    let src = "class C { foo() {} }";
    let (arena, stmt, utf16) = parse_class(src);
    let members = arena.get(stmt).nodes_field("members");
    let mut counter = 0u32;
    let name = build_method_name(&arena, members[0], &utf16, &mut counter, Some("outer"));
    assert_eq!(name, "%foo$outer");
}

#[test]
fn return_type_this_and_normal() {
    let mut reg = Registry::new();
    let gt = reg.generic_type_id("T", None, None, 0);
    let class_generics = [gt];
    let ctx = TypeBuildContext::method(&[], &class_generics);
    let cls_sig = ClassSignature::new("C", 1, None);
    let src = "class C { r1(): number { return 0; } r2(): this { return this; } r3(): T { return null; } }";
    let (arena, stmt, utf16) = parse_class(src);
    let members = arena.get(stmt).nodes_field("members");
    let id1 = build_return_type(&mut reg, &arena, arena.get(members[0]).node_field("type"), &utf16, &ctx, Some(&cls_sig), Some(class_generics.to_vec()));
    assert_eq!(type_to_string(&reg, id1), "number");
    let id2 = build_return_type(&mut reg, &arena, arena.get(members[1]).node_field("type"), &utf16, &ctx, Some(&cls_sig), Some(class_generics.to_vec()));
    assert_eq!(type_to_string(&reg, id2), "@%unk/%unk: C<T>");
    let id3 = build_return_type(&mut reg, &arena, arena.get(members[2]).node_field("type"), &utf16, &ctx, Some(&cls_sig), Some(class_generics.to_vec()));
    assert_eq!(type_to_string(&reg, id3), "T");
}

#[test]
fn parameters_flags_and_binding() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::method(&[], &[]);
    let src = "class C { m(a: number, b?: string, ...rest: number[], d = 5) {} }";
    let (arena, stmt, utf16) = parse_class(src);
    let line_starts = build_line_starts(&utf16);
    let members = arena.get(stmt).nodes_field("members");
    let params = arena.get(members[0]).nodes_field("parameters");
    let mut positions = IndexMap::new();
    let result = build_parameters(&mut reg, &arena, &params, &utf16, &ctx, &line_starts, &mut positions);
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].name, "a");
    assert_eq!(type_to_string(&reg, result[0].type_id), "number");
    assert!(!result[0].optional);
    assert_eq!(result[1].name, "b");
    assert!(result[1].optional);
    assert_eq!(result[2].name, "rest");
    assert!(result[2].rest_flag);
    assert_eq!(result[3].name, "d");
    assert!(result[3].optional);
    assert!(positions.contains_key("a"));
}
