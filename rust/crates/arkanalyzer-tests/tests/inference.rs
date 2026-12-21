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

use arkanalyzer::{ValueData, type_to_string};
use common::{any_method, build_scene};

#[test]
fn inference_keeps_declared_return_types() {
    let mut scene = build_scene();
    scene.infer_types(1);
    let registry = &scene.registry;
    assert_eq!(type_to_string(registry, any_method(&scene, "compute").get_return_type_id(registry)), "number");
    assert_eq!(type_to_string(registry, any_method(&scene, "greet").get_return_type_id(registry)), "string");
    assert_eq!(type_to_string(registry, any_method(&scene, "main").get_return_type_id(registry)), "void");
}

#[test]
fn inference_types_local_values() {
    let mut scene = build_scene();
    scene.infer_types(1);
    let compute = any_method(&scene, "compute");
    let body = compute.get_body().expect("body");
    let local_id = *body.get_locals().get(&scene.ir_arena.strings, "y").expect("y local");
    let ValueData::Local(local) = scene.ir_arena.value(local_id.into()) else {
        panic!("y is not a local value");
    };
    assert_eq!(type_to_string(&scene.registry, local.type_id), "number");
}
