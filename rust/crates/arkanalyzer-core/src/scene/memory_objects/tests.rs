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

use super::model::VecLenBound;
use super::size::vec_buf;
use crate::scene::Scene;

#[test]
fn counts_value_slab_and_constant_bytes() {
    let mut scene = Scene::new();
    scene.ir_arena.add_constant("hello-memory", 1);
    let objects = scene.memory_objects();
    let values = objects.rows.iter().find(|row| row.name == "ir.values").expect("value row");
    assert_eq!(values.count, 1);
    assert_eq!(values.slab_bytes, vec_buf(&scene.ir_arena.values));
    assert!(values.heap_bytes >= "hello-memory".len() as u64);
    assert_eq!(objects.accounted_bytes(), objects.rows.iter().map(|row| row.slab_bytes + row.heap_bytes).sum::<u64>());
    let text = objects.report_text();
    assert!(text.contains("rss peak"), "{text}");
    assert!(text.contains("ir.values"), "{text}");
    assert!(text.contains("LocalData"), "{text}");
}

#[test]
fn reports_unused_vec_tail() {
    let mut scene = Scene::new();
    for i in 0..5 {
        scene.ir_arena.add_constant(&i.to_string(), 1);
    }
    let objects = scene.memory_objects();
    let values = objects.vec_holes.iter().find(|hole| hole.name == "ir.values").expect("value hole");
    assert_eq!(values.len, 5);
    assert!(values.capacity > values.len, "cap {} len {}", values.capacity, values.len);
    assert!(values.spare_bytes > 0);
    assert_eq!(values.bound, VecLenBound::Open);
    let text = objects.report_text();
    assert!(text.contains("vec holes"), "{text}");
    assert!(text.contains("open"), "{text}");
    scene.ir_arena.values.shrink_to_fit();
    let tight = scene.memory_objects().vec_holes.into_iter().find(|hole| hole.name == "ir.values").expect("value hole");
    assert_eq!(tight.capacity, tight.len);
    assert_eq!(tight.spare_bytes, 0);
}
