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

use arkanalyzer_core::model::ark_method::ArkMethod;
use arkanalyzer_core::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature};
use arkanalyzer_core::registry::Registry;

fn setup() -> (Registry, u32) {
    let mut reg = Registry::new();
    let num = reg.number_type_id();
    let class_sig = ClassSignature::new("C", 1, None);
    let class_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
    let sub = MethodSubSignature::new("foo", Vec::new(), num, false);
    let method_sig = MethodSignature::new(class_sig_id, sub, None);
    let id = reg.method_sig_canonicalizer.get_or_create_id(&method_sig) as u32;
    (reg, id)
}

#[test]
fn method_name_and_return_type() {
    let (mut reg, id) = setup();
    let mut m = ArkMethod::new(1);
    m.implement_sig_id = Some(id);
    assert_eq!(m.get_name(&reg), "foo");
    assert_eq!(m.get_return_type_id(&reg), reg.number_type_id());
    assert_eq!(m.get_method_sig_id(), Some(id));
    assert!(m.get_signature(&reg).is_some());
}

#[test]
fn method_declare_only_fallback() {
    let (reg, id) = setup();
    let mut m = ArkMethod::new(1);
    m.declare_sig_ids = Some(Box::new(vec![id]));
    assert_eq!(m.get_method_sig_id(), Some(id));
    assert_eq!(m.get_name(&reg), "foo");
    assert!(m.get_signature(&reg).is_some());
}

#[test]
fn method_no_signature() {
    let (reg, _id) = setup();
    let m = ArkMethod::new(1);
    assert_eq!(m.get_method_sig_id(), None);
    assert!(m.get_signature(&reg).is_none());
    assert_eq!(m.get_name(&reg), "");
    assert_eq!(m.get_return_type_id(&reg), 0);
}

#[test]
fn method_tags() {
    let mut m = ArkMethod::default();
    assert!(!m.is_generated());
    m.set_generated(true);
    assert!(m.is_generated());
    m.set_asterisk_token(true);
    m.set_question_token(true);
    assert!(m.get_asterisk_token());
    assert!(m.get_question_token());
    assert!(m.is_generated());
    m.set_question_token(false);
    assert!(!m.get_question_token());
    assert!(m.get_asterisk_token());
    m.set_generated(false);
    assert!(!m.is_generated());
}

#[test]
fn method_register_and_resolve() {
    let (mut reg, id) = setup();
    let mut m = ArkMethod::new(1);
    m.implement_sig_id = Some(id);
    m.set_generated(true);
    reg.register_method(id, m);
    let resolved = reg.method_sig_canonicalizer.get_model(id as usize).unwrap();
    assert!(resolved.is_generated());
    assert_eq!(resolved.get_name(&reg), "foo");
}
