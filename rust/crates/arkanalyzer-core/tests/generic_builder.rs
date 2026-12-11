use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::builder::ts_node2_type::{TypeBuildContext, build_generic_type, build_type_parameters, ts_node2_type};

fn parse_class(src: &str) -> (arkanalyzer_parser::ast::Arena, arkanalyzer_parser::ast::NodeId, Vec<u16>) {
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    (arena, stmt, utf16)
}

fn annot_id(reg: &mut Registry, annot: &str, ctx: &TypeBuildContext) -> u32 {
    let src = format!("type __X = {};", annot);
    let (arena, stmt, utf16) = parse_class(&src);
    let node = arena.get(stmt).node_field("type").unwrap();
    ts_node2_type(reg, &arena, node, &utf16, ctx, None)
}

#[test]
fn type_parameters_class_context() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let (arena, stmt, utf16) = parse_class("class C<T, U extends string, V = number> {}");
    let tps = arena.get(stmt).nodes_field("typeParameters");
    let generics = build_type_parameters(&mut reg, &arena, &tps, &utf16, &ctx);
    let strs: Vec<String> = generics.iter().map(|&id| type_to_string(&reg, id)).collect();
    assert_eq!(strs, vec!["T", "U extends string", "V = number"]);
}

#[test]
fn type_parameters_method_index_offset() {
    let mut reg = Registry::new();
    let gt = reg.generic_type_id("T", None, None, 0);
    let class_generics = [gt];
    let ctx = TypeBuildContext::method(&[], &class_generics);
    let (arena, stmt, utf16) = parse_class("class C<T> { m<U, V extends T>() {} }");
    let members = arena.get(stmt).nodes_field("members");
    let method = members[0];
    let tps = arena.get(method).nodes_field("typeParameters");
    let generics = build_type_parameters(&mut reg, &arena, &tps, &utf16, &ctx);
    let strs: Vec<String> = generics.iter().map(|&id| type_to_string(&reg, id)).collect();
    assert_eq!(strs, vec!["U", "V extends T"]);
    if let Some(arkanalyzer_core::base::r#type::TypeData::Generic { index, .. }) = reg.type_canonicalizer.get(generics[0]) {
        assert_eq!(index, 1);
    } else {
        panic!("expected generic");
    }
}

#[test]
fn generic_type_resolves_unclear_reference() {
    let mut reg = Registry::new();
    let gt = reg.generic_type_id("T", None, None, 0);
    let class_generics = [gt];
    let ctx = TypeBuildContext::field(&class_generics);
    let id = annot_id(&mut reg, "T", &ctx);
    let result = build_generic_type(&mut reg, id, &ctx);
    assert_eq!(result, gt);
}

#[test]
fn generic_type_non_generic_unchanged() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::field(&[]);
    let id = annot_id(&mut reg, "Foo", &ctx);
    let result = build_generic_type(&mut reg, id, &ctx);
    assert_eq!(type_to_string(&reg, result), "Foo");
}

#[test]
fn generic_type_array_union_tuple() {
    let mut reg = Registry::new();
    let gt = reg.generic_type_id("T", None, None, 0);
    let class_generics = [gt];
    let ctx = TypeBuildContext::field(&class_generics);
    let id = annot_id(&mut reg, "T[]", &ctx);
    let result = build_generic_type(&mut reg, id, &ctx);
    assert_eq!(type_to_string(&reg, result), "T[]");
    let id = annot_id(&mut reg, "T|number", &ctx);
    let result = build_generic_type(&mut reg, id, &ctx);
    assert_eq!(type_to_string(&reg, result), "T|number");
    let id = annot_id(&mut reg, "[T,string]", &ctx);
    let result = build_generic_type(&mut reg, id, &ctx);
    assert_eq!(type_to_string(&reg, result), "[T, string]");
}

#[test]
fn generic_type_nested_real_generics() {
    let mut reg = Registry::new();
    let gt = reg.generic_type_id("T", None, None, 0);
    let class_generics = [gt];
    let ctx = TypeBuildContext::field(&class_generics);
    let id = annot_id(&mut reg, "Foo<Bar<T>>", &ctx);
    let result = build_generic_type(&mut reg, id, &ctx);
    assert_eq!(type_to_string(&reg, result), "Foo<Bar<T>>");
}
