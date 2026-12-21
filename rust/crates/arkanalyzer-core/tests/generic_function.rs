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

use arkanalyzer_core::base::r#type::{TypeData, type_to_string};
use arkanalyzer_core::model::ark_signature::{ClassSignature, MethodParameter, MethodSignature, MethodSubSignature};
use arkanalyzer_core::registry::Registry;
use arkanalyzer_core::utils::canonicalizer::CanonKey;

fn param(name: &str, type_id: u32) -> MethodParameter {
    MethodParameter {
        name: name.to_string(),
        type_id,
        optional: false,
        rest_flag: false,
        ..Default::default()
    }
}

#[test]
fn generic_always_unclear_and_idempotent() {
    let mut reg = Registry::new();
    let a = reg.generic_type_id("T", None, None, 0);
    let b = reg.generic_type_id("T", None, None, 0);
    assert_eq!(a, b);
    assert!(reg.type_canonicalizer.get(a).unwrap().is_unclear(&reg));
    assert_eq!(type_to_string(&reg, a), "T");
}

#[test]
fn generic_constraint_default_to_string() {
    let mut reg = Registry::new();
    let num = reg.number_type_id();
    let str_id = reg.string_type_id();
    let w = reg.generic_type_id("W", Some(num), Some(str_id), 2);
    assert_eq!(type_to_string(&reg, w), "W extends string = number");
    let v = reg.generic_type_id("V", None, Some(str_id), 0);
    assert_eq!(type_to_string(&reg, v), "V extends string");
    let u = reg.generic_type_id("U", Some(num), None, 1);
    assert_eq!(type_to_string(&reg, u), "U = number");
}

#[test]
fn generic_index_is_identity() {
    let mut reg = Registry::new();
    let a = reg.generic_type_id("T", None, None, 0);
    let b = reg.generic_type_id("T", None, None, 1);
    assert_ne!(a, b);
    assert_ne!(reg.type_canonicalizer.get(a).unwrap().get_hash_code(), reg.type_canonicalizer.get(b).unwrap().get_hash_code());
}

#[test]
fn function_clear_is_formal_and_idempotent() {
    let mut reg = Registry::new();
    let num = reg.number_type_id();
    let str_id = reg.string_type_id();
    let sig_list = ClassSignature::new("List", 1, None);
    reg.class_sig_canonicalizer.get_or_create_id(&sig_list);
    let list_id = reg.class_sig_canonicalizer.get_existing_id(&sig_list) as i32;
    let sub = MethodSubSignature::new("add", vec![param("x", num)], str_id, false);
    let msig = MethodSignature::new(list_id, sub, None);
    reg.method_sig_canonicalizer.get_or_create_id(&msig);
    let f1 = reg.function_type_id(&msig, None);
    let f2 = reg.function_type_id(&msig, None);
    assert_eq!(f1, f2);
    assert!(!reg.type_canonicalizer.get(f1).unwrap().is_unclear(&reg));
    assert_eq!(type_to_string(&reg, f1), "@%unk/%unk: List.add(number)");
}

#[test]
fn function_static_prefix() {
    let mut reg = Registry::new();
    let num = reg.number_type_id();
    let sig_list = ClassSignature::new("List", 1, None);
    reg.class_sig_canonicalizer.get_or_create_id(&sig_list);
    let list_id = reg.class_sig_canonicalizer.get_existing_id(&sig_list) as i32;
    let sub = MethodSubSignature::new("create", vec![], num, true);
    let msig = MethodSignature::new(list_id, sub, None);
    reg.method_sig_canonicalizer.get_or_create_id(&msig);
    let f = reg.function_type_id(&msig, None);
    assert_eq!(type_to_string(&reg, f), "@%unk/%unk: List.[static]create()");
}

#[test]
fn function_unclear_fresh_id_per_call_but_clear() {
    let mut reg = Registry::new();
    let num = reg.number_type_id();
    let str_id = reg.string_type_id();
    let mk = |reg: &mut Registry| -> MethodSignature {
        let stub = ClassSignature::new("Stub", 0, None);
        let tcid = reg.temp_class_sig_canonicalizer.register(stub) as u32;
        let sub = MethodSubSignature::new("m", vec![param("a", str_id)], num, false);
        MethodSignature::new(-1, sub, Some(tcid))
    };
    let m1 = mk(&mut reg);
    let f1 = reg.function_type_id(&m1, None);
    let m2 = mk(&mut reg);
    let f2 = reg.function_type_id(&m2, None);
    assert_ne!(f1, f2);
    assert!(!reg.type_canonicalizer.get(f1).unwrap().is_unclear(&reg));
    assert!(!reg.type_canonicalizer.get(f2).unwrap().is_unclear(&reg));
    assert_eq!(type_to_string(&reg, f1), "@%unk/%unk: Stub.m(string)");
}

#[test]
fn function_real_generics_change_identity() {
    let mut reg = Registry::new();
    let num = reg.number_type_id();
    let str_id = reg.string_type_id();
    let gt = reg.generic_type_id("T", None, None, 0);
    let sig_list = ClassSignature::new("List", 1, None);
    reg.class_sig_canonicalizer.get_or_create_id(&sig_list);
    let list_id = reg.class_sig_canonicalizer.get_existing_id(&sig_list) as i32;
    let sub = MethodSubSignature::new("add", vec![param("x", num)], str_id, false);
    let msig = MethodSignature::new(list_id, sub, None);
    reg.method_sig_canonicalizer.get_or_create_id(&msig);
    let bare = reg.function_type_id(&msig, None);
    let generic = reg.function_type_id(&msig, Some(vec![gt]));
    assert_ne!(bare, generic);
    assert!(matches!(reg.type_canonicalizer.get(generic).unwrap(), TypeData::Function { .. }));
}
