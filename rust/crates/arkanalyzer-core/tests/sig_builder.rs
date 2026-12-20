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

use arkanalyzer_core::frontend::arkts::builder::ark_signature_builder::ArkSignatureBuilder;
use arkanalyzer_core::registry::Registry;
use std::collections::HashSet;

#[test]
fn method_sub_signature_stub() {
    let sub = ArkSignatureBuilder::build_method_sub_signature_from_method_name("foo", false);
    assert_eq!(sub.method_name, "foo");
    assert!(sub.parameters.is_empty());
    assert_eq!(sub.return_type_id, 0);
    assert!(!sub.static_flag);
    let sub_static = ArkSignatureBuilder::build_method_sub_signature_from_method_name("bar", true);
    assert!(sub_static.static_flag);
}

#[test]
fn method_signature_from_method_name_declaring0() {
    let sig = ArkSignatureBuilder::build_method_signature_from_method_name("foo", false);
    assert_eq!(sig.declaring_class_sig_id, 0);
    assert_eq!(sig.method_sub_signature.method_name, "foo");
    assert!(sig.is_unclear());
}

#[test]
fn class_signature_stub_unclear() {
    let mut b = ArkSignatureBuilder::new(HashSet::new());
    let sig = b.build_class_signature_from_class_name("MyClass");
    assert_eq!(sig.class_name, "MyClass");
    assert_eq!(sig.declaring_file_sig_id, 0);
    assert!(sig.is_unclear());
}

#[test]
fn class_signature_component_cache() {
    let mut comps = HashSet::new();
    comps.insert("Text".to_string());
    let mut b = ArkSignatureBuilder::new(comps);
    let s1 = b.build_class_signature_from_class_name("Text");
    let s2 = b.build_class_signature_from_class_name("Text");
    assert_eq!(s1.get_hash_code(), s2.get_hash_code());
    assert!(b.component_stub_cache.contains_key("Text"));
    let v1 = b.build_class_signature_from_class_name("View");
    let v2 = b.build_class_signature_from_class_name("View");
    assert_eq!(v1.get_hash_code(), v2.get_hash_code());
    assert!(b.component_stub_cache.contains_key("View"));
    let other = b.build_class_signature_from_class_name("NotComponent");
    assert!(!b.component_stub_cache.contains_key("NotComponent"));
    assert_eq!(other.class_name, "NotComponent");
}

#[test]
fn field_signature_stub() {
    let sig = ArkSignatureBuilder::build_field_signature_from_field_name("x", true);
    assert_eq!(sig.field_name, "x");
    assert_eq!(sig.type_id, 0);
    assert!(sig.static_flag);
    assert_eq!(sig.declaring_class_sig_id, Some(0));
    assert!(sig.is_unclear());
}

#[test]
fn method_signature_from_class_name_routes_temp() {
    let mut reg = Registry::new();
    let mut b = ArkSignatureBuilder::new(HashSet::new());
    let sig = b.build_method_signature_from_class_name_and_method_name(&mut reg, "Stub", "m", false);
    assert_eq!(sig.declaring_class_sig_id, -1);
    assert!(sig.declaring_class_temp_sig_id.is_some());
    assert!(sig.is_unclear());
}

use arkanalyzer_core::utils::canonicalizer::CanonKey;
