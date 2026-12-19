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

use arkanalyzer_core::base::constant::Constant;
use arkanalyzer_core::base::decorator::Decorator;
use arkanalyzer_core::base::ir::StringIntern;
use arkanalyzer_core::registry::Registry;

fn strings() -> StringIntern {
    StringIntern::default()
}

#[test]
fn constant_stores_value_and_type() {
    let mut r = Registry::new();
    let mut strings = strings();
    let num = r.number_type_id();
    let c = Constant::new(&mut strings, "42", num);
    assert_eq!(c.get_value(&strings), "42");
    assert_eq!(c.get_type_id(), num);
}

#[test]
fn constant_to_string_quotes_string_type() {
    let mut r = Registry::new();
    let mut strings = strings();
    let str_id = r.string_type_id();
    let num = r.number_type_id();
    let bool_id = r.boolean_type_id();
    assert_eq!(Constant::new(&mut strings, "hi", str_id).to_string_with(&strings, str_id), "'hi'");
    assert_eq!(Constant::new(&mut strings, "42", num).to_string_with(&strings, str_id), "42");
    assert_eq!(Constant::new(&mut strings, "true", bool_id).to_string_with(&strings, str_id), "true");
}

#[test]
fn boolean_constant_string_form() {
    let mut r = Registry::new();
    let mut strings = strings();
    let bool_id = r.boolean_type_id();
    assert_eq!(Constant::boolean(&mut strings, true, bool_id).get_value(&strings), "true");
    assert_eq!(Constant::boolean(&mut strings, false, bool_id).get_value(&strings), "false");
    assert_eq!(Constant::boolean(&mut strings, true, bool_id).get_type_id(), bool_id);
}

#[test]
fn number_constant_verbatim() {
    let mut r = Registry::new();
    let mut strings = strings();
    let num = r.number_type_id();
    for v in ["3.14", "0", "-5", "1e10"] {
        assert_eq!(Constant::number(&mut strings, v, num).get_value(&strings), v);
    }
    assert_eq!(Constant::number(&mut strings, "3.14", num).to_string_with(&strings, r.string_type_id()), "3.14");
}

#[test]
fn big_int_constant_suffix() {
    let mut r = Registry::new();
    let mut strings = strings();
    let bigint = r.type_canonicalizer.get_or_create_id(&arkanalyzer_core::base::r#type::TypeData::BigInt, false);
    assert_eq!(Constant::big_int(&mut strings, "0", bigint).get_value(&strings), "0n");
    assert_eq!(Constant::big_int(&mut strings, "42", bigint).get_value(&strings), "42n");
    assert_eq!(Constant::big_int(&mut strings, "-7", bigint).get_value(&strings), "-7n");
    assert_eq!(Constant::big_int(&mut strings, "100", bigint).to_string_with(&strings, r.string_type_id()), "100n");
}

#[test]
fn string_constant_quotes_no_escape() {
    let mut r = Registry::new();
    let mut strings = strings();
    let str_id = r.string_type_id();
    assert_eq!(Constant::string(&mut strings, "hello", str_id).to_string_with(&strings, str_id), "'hello'");
    assert_eq!(Constant::string(&mut strings, "", str_id).to_string_with(&strings, str_id), "''");
    assert_eq!(Constant::string(&mut strings, "方舟", str_id).to_string_with(&strings, str_id), "'方舟'");
    assert_eq!(Constant::string(&mut strings, "a'b", str_id).to_string_with(&strings, str_id), "'a'b'");
}

#[test]
fn null_undefined_constants() {
    let mut r = Registry::new();
    let mut strings = strings();
    let null_id = r.type_canonicalizer.get_or_create_id(&arkanalyzer_core::base::r#type::TypeData::Null, false);
    let undef_id = r.type_canonicalizer.get_or_create_id(&arkanalyzer_core::base::r#type::TypeData::Undefined, false);
    let str_id = r.string_type_id();
    let n = Constant::new(&mut strings, "null", null_id);
    assert_eq!(n.get_value(&strings), "null");
    assert_eq!(n.to_string_with(&strings, str_id), "null");
    let u = Constant::new(&mut strings, "undefined", undef_id);
    assert_eq!(u.get_value(&strings), "undefined");
    assert_eq!(u.to_string_with(&strings, str_id), "undefined");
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
