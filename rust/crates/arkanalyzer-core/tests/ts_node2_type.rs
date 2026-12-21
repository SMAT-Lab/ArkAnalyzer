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

use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::frontend::arkts::builder::ts_node2_type::{TypeBuildContext, ts_node2_type};
use arkanalyzer_core::registry::Registry;

fn annot_type(reg: &mut Registry, annot: &str, ctx: &TypeBuildContext) -> u32 {
    let src = format!("type __X = {};", annot);
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", &src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    let node = arena.get(stmt).node_field("type").unwrap();
    ts_node2_type(reg, &arena, node, &utf16, ctx, None)
}

fn str_of(reg: &Registry, id: u32) -> String {
    type_to_string(reg, id)
}

#[test]
fn keyword_types() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    for (annot, expect) in [
        ("number", "number"),
        ("string", "string"),
        ("any", "any"),
        ("void", "void"),
        ("never", "never"),
        ("bigint", "bigint"),
        ("undefined", "undefined"),
        ("boolean", "boolean"),
    ] {
        let id = annot_type(&mut reg, annot, &ctx);
        assert_eq!(str_of(&reg, id), expect, "annot {}", annot);
    }
}

#[test]
fn literal_types() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    for (annot, expect) in [("'foo'", "'foo'"), ("42", "42"), ("-1", "-1"), ("true", "true"), ("false", "false"), ("null", "null"), ("3.14", "3.14")] {
        let id = annot_type(&mut reg, annot, &ctx);
        assert_eq!(str_of(&reg, id), expect, "annot {}", annot);
    }
}

#[test]
fn string_literal_type_keeps_source_quotes() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "'a\\nb'", &ctx);
    assert_eq!(str_of(&reg, id), "'a\\nb'");
}

#[test]
fn object_unknown_symbol_this() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "object", &ctx);
    assert_eq!(str_of(&reg, id), "object");
    let id = annot_type(&mut reg, "unknown", &ctx);
    assert_eq!(str_of(&reg, id), "UnknownKeyword");
    let id = annot_type(&mut reg, "symbol", &ctx);
    assert_eq!(str_of(&reg, id), "SymbolKeyword");
    let id = annot_type(&mut reg, "this", &ctx);
    assert_eq!(str_of(&reg, id), "ThisType");
}

#[test]
fn builtin_object_is_cached() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let a = annot_type(&mut reg, "Object", &ctx);
    let b = annot_type(&mut reg, "Object", &ctx);
    assert_eq!(a, b);
    assert_eq!(str_of(&reg, a), "@%unk/%unk: Object");
}

#[test]
fn type_reference_and_generics() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "Foo", &ctx);
    assert_eq!(str_of(&reg, id), "Foo");
    let id = annot_type(&mut reg, "ns.Bar", &ctx);
    assert_eq!(str_of(&reg, id), "ns.Bar");
    let id = annot_type(&mut reg, "Foo<string, number>", &ctx);
    assert_eq!(str_of(&reg, id), "Foo<string,number>");
}

#[test]
fn array_union_intersection_tuple_paren() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "number[]", &ctx);
    assert_eq!(str_of(&reg, id), "number[]");
    let id = annot_type(&mut reg, "number[][]", &ctx);
    assert_eq!(str_of(&reg, id), "number[][]");
    let id = annot_type(&mut reg, "string|number", &ctx);
    assert_eq!(str_of(&reg, id), "number|string");
    let id = annot_type(&mut reg, "[number,string]", &ctx);
    assert_eq!(str_of(&reg, id), "[number, string]");
    let id = annot_type(&mut reg, "(number)", &ctx);
    assert_eq!(str_of(&reg, id), "number");
}

#[test]
fn generic_lookup_class_and_method() {
    let mut reg = Registry::new();
    let gt = reg.generic_type_id("T", None, None, 0);
    let gu = reg.generic_type_id("U", None, None, 0);
    let class_generics = [gt];
    let method_generics = [gu];
    let cls_ctx = TypeBuildContext::class(&class_generics);
    assert_eq!(annot_type(&mut reg, "T", &cls_ctx), gt);
    let id = annot_type(&mut reg, "Foo<T>", &cls_ctx);
    assert_eq!(str_of(&reg, id), "Foo<T>");
    let mtd_ctx = TypeBuildContext::method(&method_generics, &class_generics);
    assert_eq!(annot_type(&mut reg, "U", &mtd_ctx), gu);
    assert_eq!(annot_type(&mut reg, "T", &mtd_ctx), gt);
}

#[test]
fn type_parameter_declaration() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let src = "class __C<T extends string = number> {}";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    let tp = arena.get(stmt).nodes_field("typeParameters")[0];
    let id = ts_node2_type(&mut reg, &arena, tp, &utf16, &ctx, Some(0));
    assert_eq!(str_of(&reg, id), "T extends string = number");
    assert!(reg.type_canonicalizer.get(id).unwrap().is_unclear(&reg));
}

#[test]
fn readonly_array_type() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "readonly number[]", &ctx);
    assert_eq!(str_of(&reg, id), "readonly number[]");
}

#[test]
fn readonly_tuple_type() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "readonly [number, string]", &ctx);
    assert_eq!(str_of(&reg, id), "readonly [number, string]");
}

#[test]
fn unique_symbol_type() {
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::class(&[]);
    let id = annot_type(&mut reg, "unique symbol", &ctx);
    assert_eq!(str_of(&reg, id), "unknown");
}

#[test]
fn type_literal_anonymous_class() {
    use arkanalyzer_core::base::r#type::TypeData;
    use arkanalyzer_core::model::ark_file::{ArkFile, language};
    use arkanalyzer_core::model::ark_signature::FileSignature;
    let mut reg = Registry::new();
    let mut file = ArkFile::new(language::TYPESCRIPT);
    file.set_file_signature(&mut reg, &FileSignature::new("P", "f.ts"));
    let file_id = file.get_file_sig_id();
    let ctx = TypeBuildContext::field(&[]).with_declaring(file_id, None);
    let id = annot_type(&mut reg, "{ a: number }", &ctx);
    assert!(matches!(reg.type_canonicalizer.get(id), Some(TypeData::Class { .. })));
    assert_eq!(str_of(&reg, id), "@P/f.ts: %AC0");
}

#[test]
fn function_type_basic() {
    use arkanalyzer_core::base::r#type::TypeData;
    use arkanalyzer_core::model::ark_class::ArkClass;
    use arkanalyzer_core::model::ark_signature::ClassSignature;
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &ClassSignature::new("C", 1, None));
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    let ctx = TypeBuildContext::field(&[]).with_declaring(1, None).with_class_sig_id(cls.get_class_sig_id());
    let id = annot_type(&mut reg, "() => number", &ctx);
    assert!(matches!(reg.type_canonicalizer.get(id), Some(TypeData::Function { .. })));
}

#[test]
fn keyof_type_basic() {
    use arkanalyzer_core::base::r#type::TypeData;
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::field(&[]);
    let id = annot_type(&mut reg, "keyof string", &ctx);
    assert!(matches!(reg.type_canonicalizer.get(id), Some(TypeData::Keyof { .. })));
    assert_eq!(str_of(&reg, id), "keyof string");
}

#[test]
fn type_query_basic() {
    use arkanalyzer_core::base::r#type::TypeData;
    let mut reg = Registry::new();
    let ctx = TypeBuildContext::field(&[]);
    let id = annot_type(&mut reg, "typeof globalThis", &ctx);
    assert!(matches!(reg.type_canonicalizer.get(id), Some(TypeData::TypeQuery { op_is_local: true, .. })));
    assert_eq!(str_of(&reg, id), "typeof globalThis");
}
