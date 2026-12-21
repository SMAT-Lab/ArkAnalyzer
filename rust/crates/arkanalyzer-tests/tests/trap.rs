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

use arkanalyzer_core::base::trap::Trap;

#[test]
fn exposes_the_try_and_catch_blocks_passed_at_construction() {
    let trap = Trap::new(vec![1, 2], vec![3]);
    assert_eq!(trap.get_try_blocks(), &[1, 2]);
    assert_eq!(trap.get_catch_blocks(), &[3]);
    assert_eq!(trap.get_try_blocks().len(), 2);
    assert_eq!(trap.get_catch_blocks().len(), 1);
}

#[test]
fn accepts_empty_try_and_catch_lists() {
    let trap = Trap::new(Vec::new(), Vec::new());
    assert!(trap.get_try_blocks().is_empty());
    assert!(trap.get_catch_blocks().is_empty());
}

#[test]
fn preserves_block_order() {
    let trap = Trap::new(vec![10, 20, 30], vec![40]);
    assert_eq!(trap.get_try_blocks(), &[10, 20, 30]);
    assert_eq!(trap.get_catch_blocks(), &[40]);
}

#[test]
fn instances_hold_independent_block_lists() {
    let first = Trap::new(vec![1], vec![2]);
    let second = Trap::new(vec![3], vec![4]);
    assert_ne!(first.get_try_blocks(), second.get_try_blocks());
    assert_ne!(first.get_catch_blocks(), second.get_catch_blocks());
    assert_eq!(first.get_try_blocks().len(), 1);
}
