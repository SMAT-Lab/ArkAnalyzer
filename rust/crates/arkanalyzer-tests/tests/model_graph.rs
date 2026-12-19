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

use common::{build_scene, class, method};

#[test]
fn ids_roundtrip_through_scene() {
    let scene = build_scene();
    for file in scene.get_files() {
        let by_id = scene.get_file(file.get_file_sig_id()).expect("file by id");
        assert_eq!(by_id.get_file_sig_id(), file.get_file_sig_id());
    }
    for class in scene.get_classes() {
        let by_id = scene.get_class(class.get_class_sig_id()).expect("class by id");
        assert_eq!(by_id.get_class_sig_id(), class.get_class_sig_id());
    }
    for method in scene.get_methods() {
        let id = method.get_method_sig_id().expect("method signature");
        let by_id = scene.get_method(id).expect("method by id");
        assert_eq!(by_id.get_method_sig_id(), Some(id));
    }
}

#[test]
fn declaring_ids_link_back_to_models() {
    let scene = build_scene();
    for class in scene.get_classes() {
        assert!(
            scene.get_file(class.get_declaring_file_id()).is_some(),
            "class {} has no declaring file",
            class.get_name(&scene.registry)
        );
        if let Some(namespace_id) = class.get_declaring_namespace_sig_id() {
            assert!(scene.get_namespace(namespace_id).is_some());
        }
    }
    for method in scene.get_methods() {
        let declaring = scene.get_class(method.get_declaring_class_id()).expect("declaring class");
        assert!(
            declaring
                .get_methods(&scene.registry, true)
                .iter()
                .any(|candidate| candidate.get_method_sig_id() == method.get_method_sig_id())
        );
    }
    for field in scene.get_fields() {
        let declaring = scene.get_class(field.get_declaring_class_id()).expect("declaring class");
        assert!(declaring.get_fields(&scene.registry).iter().any(|candidate| candidate.get_field_sig_id() == field.get_field_sig_id()));
    }
}

#[test]
fn default_class_ids_point_to_default_classes() {
    let scene = build_scene();
    for file in scene.get_files() {
        let default_class = scene.get_class(file.get_default_class_id()).expect("default class by id");
        assert!(default_class.is_default_ark_class(&scene.registry));
    }
}

#[test]
fn bodies_point_to_existing_cfgs() {
    let scene = build_scene();
    let mut checked = 0usize;
    for method in scene.get_methods() {
        let Some(body) = method.get_body() else { continue };
        let cfg_id = body.get_cfg().expect("body cfg");
        assert!((cfg_id as usize) < scene.cfgs.len());
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn signatures_resolve_from_model_ids() {
    let scene = build_scene();
    for file in scene.get_files() {
        let signature = file.get_file_signature(&scene.registry);
        assert_eq!(file.get_name(&scene.registry), signature.file_name);
        assert_eq!(signature.project_name, scene.project_name);
    }
    let derived = class(&scene, "Derived");
    assert_eq!(derived.get_signature(&scene.registry).get_class_name(), "Derived");
    let area = method(&scene, "Derived", "area");
    let signature = area.get_signature(&scene.registry).expect("method signature");
    assert_eq!(signature.method_sub_signature.method_name, "area");
}

#[test]
fn class_membership_covers_methods_and_fields() {
    let scene = build_scene();
    let derived = class(&scene, "Derived");
    let methods: Vec<String> = derived.get_methods(&scene.registry, true).iter().map(|method| method.get_name(&scene.registry)).collect();
    for expected in ["constructor", "area", "greet"] {
        assert!(methods.contains(&expected.to_string()), "missing method {expected}");
    }
    let fields: Vec<String> = derived.get_fields(&scene.registry).iter().map(|field| field.get_name(&scene.registry)).collect();
    for expected in ["count", "name"] {
        assert!(fields.contains(&expected.to_string()), "missing field {expected}");
    }
    assert!(derived.get_fields(&scene.registry).iter().any(|field| field.is_static()));
}
