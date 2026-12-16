use arkanalyzer_core::base::constant::Constant;
use arkanalyzer_core::base::decorator::Decorator;
use arkanalyzer_core::common::registry::Registry;

#[test]
fn constant_stores_value_and_type() {
    let mut r = Registry::new();
    let num = r.number_type_id();
    let c = Constant::new("42", num);
    assert_eq!(c.get_value(), "42");
    assert_eq!(c.get_type_id(), num);
}

#[test]
fn constant_to_string_quotes_string_type() {
    let mut r = Registry::new();
    let str_id = r.string_type_id();
    let num = r.number_type_id();
    let bool_id = r.boolean_type_id();
    assert_eq!(Constant::new("hi", str_id).to_string_with(str_id), "'hi'");
    assert_eq!(Constant::new("42", num).to_string_with(str_id), "42");
    assert_eq!(Constant::new("true", bool_id).to_string_with(str_id), "true");
}

#[test]
fn boolean_constant_string_form() {
    let mut r = Registry::new();
    let bool_id = r.boolean_type_id();
    assert_eq!(Constant::boolean(true, bool_id).get_value(), "true");
    assert_eq!(Constant::boolean(false, bool_id).get_value(), "false");
    assert_eq!(Constant::boolean(true, bool_id).get_type_id(), bool_id);
}

#[test]
fn number_constant_verbatim() {
    let mut r = Registry::new();
    let num = r.number_type_id();
    for v in ["3.14", "0", "-5", "1e10"] {
        assert_eq!(Constant::number(v, num).get_value(), v);
    }
    assert_eq!(Constant::number("3.14", num).to_string_with(r.string_type_id()), "3.14");
}

#[test]
fn big_int_constant_suffix() {
    let mut r = Registry::new();
    let bigint = r.type_canonicalizer.get_or_create_id(&arkanalyzer_core::base::r#type::TypeData::BigInt, false);
    assert_eq!(Constant::big_int("0", bigint).get_value(), "0n");
    assert_eq!(Constant::big_int("42", bigint).get_value(), "42n");
    assert_eq!(Constant::big_int("-7", bigint).get_value(), "-7n");
    assert_eq!(Constant::big_int("100", bigint).to_string_with(r.string_type_id()), "100n");
}

#[test]
fn string_constant_quotes_no_escape() {
    let mut r = Registry::new();
    let str_id = r.string_type_id();
    assert_eq!(Constant::string("hello", str_id).to_string_with(str_id), "'hello'");
    assert_eq!(Constant::string("", str_id).to_string_with(str_id), "''");
    assert_eq!(Constant::string("方舟", str_id).to_string_with(str_id), "'方舟'");
    assert_eq!(Constant::string("a'b", str_id).to_string_with(str_id), "'a'b'");
}

#[test]
fn null_undefined_constants() {
    let mut r = Registry::new();
    let null_id = r.type_canonicalizer.get_or_create_id(&arkanalyzer_core::base::r#type::TypeData::Null, false);
    let undef_id = r.type_canonicalizer.get_or_create_id(&arkanalyzer_core::base::r#type::TypeData::Undefined, false);
    let str_id = r.string_type_id();
    let n = Constant::new("null", null_id);
    assert_eq!(n.get_value(), "null");
    assert_eq!(n.to_string_with(str_id), "null");
    let u = Constant::new("undefined", undef_id);
    assert_eq!(u.get_value(), "undefined");
    assert_eq!(u.to_string_with(str_id), "undefined");
}

#[test]
fn decorator_kind_content_param() {
    let mut d = Decorator::new("Component");
    assert_eq!(d.get_kind(), "Component");
    assert_eq!(d.get_content(), "");
    assert_eq!(d.get_param(), "");
    d.set_content("Component");
    d.set_param("x");
    assert_eq!(d.get_content(), "Component");
    assert_eq!(d.get_param(), "x");
    assert_eq!(d.to_string_repr(), "@Component");
}
