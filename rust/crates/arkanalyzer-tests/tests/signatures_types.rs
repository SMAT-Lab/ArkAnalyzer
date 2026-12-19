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

mod common;

use arkanalyzer::{MethodSubSignature, TypeData, type_to_string};
use common::{any_method, build_scene, class, file, method};

#[test]
fn file_signature_canonicalization_roundtrips() {
    let mut scene = build_scene();
    let main = file(&scene, "main.ts");
    let project_name = scene.project_name.clone();
    let signature = arkanalyzer::FileSignature::new(&project_name, "main.ts");
    let existing = scene.registry.file_sig_canonicalizer.get_existing_id(&signature);
    assert_eq!(existing, main.get_file_sig_id() as i64);
}

#[test]
fn class_and_method_signatures_render_fully_qualified_names() {
    let scene = build_scene();
    let derived = class(&scene, "Derived");
    assert_eq!(derived.get_signature(&scene.registry).to_string_repr(&scene.registry), "@scene/main.ts: Derived");
    let area = method(&scene, "Derived", "area");
    let signature = area.get_signature(&scene.registry).expect("method signature");
    assert_eq!(signature.to_string_repr(&scene.registry), "@scene/main.ts: Derived.area()");
    assert_eq!(signature.method_sub_signature.to_string_repr(&scene.registry, None), "area()");
}

#[test]
fn method_sub_signatures_compare_by_value() {
    let scene = build_scene();
    let area = method(&scene, "Derived", "area");
    let return_type = area.get_return_type_id(&scene.registry);
    let left = MethodSubSignature::new("area", Vec::new(), return_type, false);
    let right = MethodSubSignature::new("area", Vec::new(), return_type, false);
    let other = MethodSubSignature::new("greet", Vec::new(), return_type, false);
    assert!(left.value_equals(&right));
    assert!(!left.value_equals(&other));
}

#[test]
fn types_render_for_returns_and_fields() {
    let scene = build_scene();
    let registry = &scene.registry;
    assert_eq!(type_to_string(registry, any_method(&scene, "compute").get_return_type_id(registry)), "number");
    assert_eq!(type_to_string(registry, any_method(&scene, "greet").get_return_type_id(registry)), "string");
    assert_eq!(type_to_string(registry, any_method(&scene, "main").get_return_type_id(registry)), "void");
    let derived = class(&scene, "Derived");
    let fields = derived.get_fields(registry);
    let name_field = fields.iter().find(|field| field.get_name(registry) == "name").expect("name field");
    assert_eq!(type_to_string(registry, name_field.get_type_id(registry)), "string");
    let count_field = fields.iter().find(|field| field.get_name(registry) == "count").expect("count field");
    assert_eq!(type_to_string(registry, count_field.get_type_id(registry)), "number");
}

#[test]
fn clarity_flags_follow_type_identity() {
    let scene = build_scene();
    let registry = &scene.registry;
    assert!(TypeData::Unknown.is_unclear(registry));
    let number_id = any_method(&scene, "compute").get_return_type_id(registry);
    let number = registry.type_canonicalizer.get(number_id).expect("number type");
    assert!(!number.is_unclear(registry));
}
