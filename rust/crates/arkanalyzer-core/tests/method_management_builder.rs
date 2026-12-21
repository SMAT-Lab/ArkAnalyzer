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

use arkanalyzer_core::base::position::FullPosition;
use arkanalyzer_core::frontend::arkts::builder::method_builder::check_and_update_method;
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_method::ArkMethod;
use arkanalyzer_core::model::ark_signature::{ClassSignature, MethodSignature, MethodSubSignature};
use arkanalyzer_core::registry::Registry;

fn make_cls(reg: &mut Registry) -> ArkClass {
    let mut c = ArkClass::new(1, None);
    c.set_signature(reg, &ClassSignature::new("C", 1, None));
    c
}

fn sig_foo(reg: &mut Registry, cls_id: i32) -> MethodSignature {
    MethodSignature::new(cls_id, MethodSubSignature::new("foo", Vec::new(), reg.unknown_type_id(), false), None)
}

#[test]
fn merge_declare_into_impl() {
    let mut reg = Registry::new();
    let mut cls = make_cls(&mut reg);
    let cid = cls.get_class_sig_id();
    let sig = sig_foo(&mut reg, cid);
    let mut present = ArkMethod::new(cid);
    present.set_declare_signatures(&mut reg, vec![sig.clone()]);
    present.set_declare_origin_full_positions(vec![FullPosition::DEFAULT]);
    cls.add_method(&mut reg, &present);
    let mut new = ArkMethod::new(cid);
    new.set_implementation_signature(&mut reg, sig.clone());
    new.set_impl_origin_full_position(FullPosition::DEFAULT);
    check_and_update_method(&mut reg, &mut new, &cls);
    assert!(new.get_declare_signatures(&reg).is_some());
    assert_eq!(new.get_declare_signatures(&reg).unwrap().len(), 1);
    assert!(new.get_implementation_signature(&reg).is_some());
    assert_eq!(new.get_declare_signatures(&reg).unwrap()[0].method_sub_signature.method_name, "foo");
}

#[test]
fn merge_impl_into_declare() {
    let mut reg = Registry::new();
    let mut cls = make_cls(&mut reg);
    let cid = cls.get_class_sig_id();
    let sig = sig_foo(&mut reg, cid);
    let mut present = ArkMethod::new(cid);
    present.set_implementation_signature(&mut reg, sig.clone());
    present.set_impl_origin_full_position(FullPosition::DEFAULT);
    cls.add_method(&mut reg, &present);
    let mut new = ArkMethod::new(cid);
    new.set_declare_signatures(&mut reg, vec![sig.clone()]);
    new.set_declare_origin_full_positions(vec![FullPosition::DEFAULT]);
    check_and_update_method(&mut reg, &mut new, &cls);
    assert!(new.get_implementation_signature(&reg).is_some());
    assert!(new.get_declare_signatures(&reg).is_some());
    assert_eq!(new.get_implementation_signature(&reg).unwrap().method_sub_signature.method_name, "foo");
}

#[test]
fn validate_and_declare_index() {
    let mut reg = Registry::new();
    let cls = make_cls(&mut reg);
    let cid = cls.get_class_sig_id();
    let sig_a = MethodSignature::new(cid, MethodSubSignature::new("a", Vec::new(), reg.unknown_type_id(), false), None);
    let sig_b = MethodSignature::new(cid, MethodSubSignature::new("b", Vec::new(), reg.unknown_type_id(), false), None);
    let mut m = ArkMethod::new(cid);
    m.set_declare_signatures(&mut reg, vec![sig_a.clone(), sig_b.clone()]);
    m.set_declare_origin_full_positions(vec![FullPosition::DEFAULT, FullPosition::DEFAULT]);
    assert!(m.validate(&reg));
    assert_eq!(m.get_declare_signature_index(&reg, &sig_a), 0);
    assert_eq!(m.get_declare_signature_index(&reg, &sig_b), 1);
    let sig_c = MethodSignature::new(cid, MethodSubSignature::new("c", Vec::new(), reg.unknown_type_id(), false), None);
    assert_eq!(m.get_declare_signature_index(&reg, &sig_c), -1);
    assert!(sig_a.is_match(&sig_a));
    assert!(!sig_a.is_match(&sig_b));
    let mut bad = ArkMethod::new(cid);
    bad.set_declare_signatures(&mut reg, vec![sig_a.clone()]);
    assert!(!bad.validate(&reg));
    let empty = ArkMethod::new(cid);
    assert!(!empty.validate(&reg));
}
