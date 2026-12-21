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

use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_method::ArkMethod;
use arkanalyzer_core::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature};
use arkanalyzer_core::registry::Registry;

fn mk_method(reg: &mut Registry, class_id: i32, name: &str, static_flag: bool) -> ArkMethod {
    let mut m = ArkMethod::new(class_id);
    if static_flag {
        m.set_modifiers(arkanalyzer_core::model::ark_base_model::modifier_type::STATIC);
    }
    let sub = MethodSubSignature::new(name, vec![], 0, static_flag);
    let sig = MethodSignature::new(class_id, sub, None);
    m.set_implementation_signature(reg, sig);
    m
}

#[test]
fn impl_signature_interns_and_registers() {
    let mut reg = Registry::new();
    let cls_sig = ClassSignature::new("C", 1, None);
    let cls_id = reg.class_sig_canonicalizer.get_or_create_id(&cls_sig) as i32;
    let m = mk_method(&mut reg, cls_id, "foo", false);
    let id = m.get_implement_sig_id().unwrap();
    assert!(reg.method_sig_canonicalizer.get_model(id as usize).is_some());
    assert_eq!(m.get_name(&reg), "foo");
}

#[test]
fn add_method_indexes_instance_and_static() {
    let mut reg = Registry::new();
    let cls_sig = ClassSignature::new("C", 1, None);
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &cls_sig);
    let cls_id = cls.get_class_sig_id();
    let inst = mk_method(&mut reg, cls_id, "inst", false);
    let stat = mk_method(&mut reg, cls_id, "stat", true);
    cls.add_method(&mut reg, &inst);
    cls.add_method(&mut reg, &stat);
    assert!(cls.get_method_with_name(&reg, "inst").is_some());
    assert!(cls.get_method_with_name(&reg, "stat").is_none());
    assert!(cls.get_static_method_with_name(&reg, "stat").is_some());
    assert!(cls.get_static_method_with_name(&reg, "inst").is_none());
}

#[test]
fn sibling_protection_keeps_first() {
    let mut reg = Registry::new();
    let cls_sig = ClassSignature::new("C", 1, None);
    let cls_id = reg.class_sig_canonicalizer.get_or_create_id(&cls_sig) as i32;
    let m1 = mk_method(&mut reg, cls_id, "foo", false);
    let id = m1.get_implement_sig_id().unwrap();
    let mut m2 = ArkMethod::new(cls_id);
    m2.base.set_modifiers(arkanalyzer_core::model::ark_base_model::modifier_type::PUBLIC);
    let sub = MethodSubSignature::new("foo", vec![], 0, false);
    let sig = MethodSignature::new(cls_id, sub, None);
    m2.set_implementation_signature(&mut reg, sig);
    let stored = reg.method_sig_canonicalizer.get_model(id as usize).unwrap();
    assert_eq!(stored.get_modifiers(), m1.get_modifiers());
}

#[test]
fn declare_signatures_intern() {
    let mut reg = Registry::new();
    let cls_sig = ClassSignature::new("C", 1, None);
    let cls_id = reg.class_sig_canonicalizer.get_or_create_id(&cls_sig) as i32;
    let mut m = ArkMethod::new(cls_id);
    let s1 = MethodSignature::new(cls_id, MethodSubSignature::new("d", vec![], 0, false), None);
    let s2 = MethodSignature::new(cls_id, MethodSubSignature::new("d", vec![], 3, false), None);
    m.set_declare_signatures(&mut reg, vec![s1, s2]);
    assert_eq!(m.get_declare_sig_ids().unwrap().len(), 2);
}

#[test]
fn anonymous_method_number_increments() {
    let mut cls = ArkClass::new(1, None);
    assert_eq!(cls.get_anonymous_method_number(), 0);
    assert_eq!(cls.get_anonymous_method_number(), 1);
    assert_eq!(cls.get_anonymous_method_number(), 2);
}
