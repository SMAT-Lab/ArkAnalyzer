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

use arkanalyzer_core::utils::int_map::IntMap;

#[test]
fn a_new_map_contains_no_keys() {
    let map = IntMap::new(8, 16);
    for key in 0..8 {
        assert!(!map.has(key));
        assert!(!map.contains(key, 0));
        assert!(map.get_as_array(key).is_empty());
    }
}

#[test]
fn add_prepends_values() {
    let mut map = IntMap::new(4, 8);
    map.add(1, 10);
    map.add(1, 20);
    map.add(1, 30);
    assert!(map.has(1));
    assert_eq!(map.get_as_array(1), vec![30, 20, 10]);
}

#[test]
fn contains_reports_membership() {
    let mut map = IntMap::new(4, 8);
    map.add(2, 100);
    map.add(2, 200);
    assert!(map.contains(2, 100));
    assert!(map.contains(2, 200));
    assert!(!map.contains(2, 300));
    assert!(!map.contains(3, 100));
}

#[test]
fn add_unique_skips_duplicates() {
    let mut map = IntMap::new(4, 8);
    assert!(map.add_unique(0, 7));
    assert!(!map.add_unique(0, 7));
    assert!(map.add_unique(0, 8));
    let mut values = map.get_as_array(0);
    values.sort_unstable();
    assert_eq!(values, vec![7, 8]);
}

#[test]
fn keys_are_isolated() {
    let mut map = IntMap::new(4, 8);
    map.add(0, 1);
    map.add(1, 2);
    map.add(2, 3);
    assert_eq!(map.get_as_array(0), vec![1]);
    assert_eq!(map.get_as_array(1), vec![2]);
    assert_eq!(map.get_as_array(2), vec![3]);
    assert!(!map.has(3));
}

#[test]
fn grows_beyond_the_initial_capacity() {
    let mut map = IntMap::new(2, 2);
    for value in 0..100 {
        map.add(0, value);
    }
    let values = map.get_as_array(0);
    assert_eq!(values.len(), 100);
    assert_eq!(values[0], 99);
    assert_eq!(values[99], 0);
}
