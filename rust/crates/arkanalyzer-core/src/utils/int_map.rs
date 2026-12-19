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

pub struct IntMap {
    heads: Vec<i32>,
    values: Vec<i32>,
    nexts: Vec<i32>,
    count: usize,
    capacity: usize,
    key_range: usize,
}

impl IntMap {
    pub fn new(key_range: usize, initial_capacity: usize) -> Self {
        Self {
            heads: vec![-1; key_range],
            values: vec![0; initial_capacity],
            nexts: vec![0; initial_capacity],
            count: 0,
            capacity: initial_capacity,
            key_range,
        }
    }

    pub fn add(&mut self, key: usize, value: i32) {
        if key >= self.key_range {
            self.resize_heads(key + 1);
        }
        if self.count >= self.capacity {
            self.resize_capacity();
        }
        let idx = self.count;
        self.count += 1;
        self.values[idx] = value;
        self.nexts[idx] = self.heads[key];
        self.heads[key] = idx as i32;
    }

    pub fn contains(&self, key: usize, value: i32) -> bool {
        if key >= self.key_range {
            return false;
        }
        let mut curr = self.heads[key];
        while curr != -1 {
            if self.values[curr as usize] == value {
                return true;
            }
            curr = self.nexts[curr as usize];
        }
        false
    }

    pub fn add_unique(&mut self, key: usize, value: i32) -> bool {
        if self.contains(key, value) {
            return false;
        }
        self.add(key, value);
        true
    }

    #[doc(alias = "getAsArray")]
    pub fn get_as_array(&self, key: usize) -> Vec<i32> {
        let mut result = Vec::new();
        if key >= self.key_range {
            return result;
        }
        let mut curr = self.heads[key];
        while curr != -1 {
            result.push(self.values[curr as usize]);
            curr = self.nexts[curr as usize];
        }
        result
    }

    pub fn has(&self, key: usize) -> bool {
        if key >= self.key_range {
            return false;
        }
        self.heads[key] != -1
    }

    fn resize_heads(&mut self, new_range: usize) {
        let mut new_heads = vec![-1; new_range * 2];
        new_heads[..self.heads.len()].copy_from_slice(&self.heads);
        self.heads = new_heads;
        self.key_range = self.heads.len();
    }

    fn resize_capacity(&mut self) {
        let new_capacity = self.capacity * 2;
        let mut new_values = vec![0; new_capacity];
        let mut new_nexts = vec![0; new_capacity];
        new_values[..self.values.len()].copy_from_slice(&self.values);
        new_nexts[..self.nexts.len()].copy_from_slice(&self.nexts);
        self.values = new_values;
        self.nexts = new_nexts;
        self.capacity = new_capacity;
    }
}
