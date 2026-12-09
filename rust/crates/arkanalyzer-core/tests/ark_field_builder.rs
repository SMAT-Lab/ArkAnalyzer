use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_base_model::modifier_type;
use arkanalyzer_core::model::ark_class::{class_category, ArkClass};
use arkanalyzer_core::model::ark_field::field_category;
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::model::builder::ark_field_builder::{build_index_signature_to_ark_field, build_property_to_ark_field};

#[test]
fn class_fields() {
    let src = "class C { x: number; static y: string; private z: boolean; w?: number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let members = arena.get(class_node).nodes_field("members");
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &ClassSignature::new("C", 1, None));
    cls.set_category(class_category::CLASS);
    for &member in &members {
        build_property_to_ark_field(&mut reg, &arena, member, &utf16, &mut cls);
    }
    assert_eq!(cls.get_fields(&reg).len(), 4);
    assert_eq!(cls.get_top_field_sig_ids().len(), 3);
    assert_eq!(cls.get_top_static_field_sig_ids().len(), 1);
    let fx = cls.get_field_with_name(&mut reg, "x").unwrap();
    assert_eq!(type_to_string(&reg, fx.get_type_id(&reg)), "number");
    assert_eq!(fx.get_category(), field_category::PROPERTY_DECLARATION);
    assert!(!fx.is_static());
    let fy = cls.get_static_field_with_name(&mut reg, "y").unwrap();
    assert_eq!(type_to_string(&reg, fy.get_type_id(&reg)), "string");
    assert!(fy.is_static());
    let fz = cls.get_field_with_name(&mut reg, "z").unwrap();
    assert!(fz.base.contains_modifier(modifier_type::PRIVATE));
    assert_eq!(type_to_string(&reg, fz.get_type_id(&reg)), "boolean");
    let fw = cls.get_field_with_name(&mut reg, "w").unwrap();
    assert_eq!(fw.get_question_token(), true);
    assert!(cls.get_field_with_name(&mut reg, "y").is_none());
}

#[test]
fn index_signature() {
    let src = "interface I { [key: string]: number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let members = arena.get(class_node).nodes_field("members");
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &ClassSignature::new("I", 1, None));
    cls.set_category(class_category::INTERFACE);
    build_index_signature_to_ark_field(&mut reg, &arena, members[0], &utf16, &mut cls);
    assert_eq!(cls.get_fields(&reg).len(), 1);
    let f = cls.get_field_with_name(&mut reg, "[key: string]").unwrap();
    assert_eq!(f.get_category(), field_category::INDEX_SIGNATURE);
    assert_eq!(type_to_string(&reg, f.get_type_id(&reg)), "number");
}
