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

pub struct PackedSparseMap {
    offsets: Vec<i32>,
    lengths: Vec<i32>,
    capacities: Vec<i32>,
    keys: Vec<i32>,
    values: Vec<i32>,
    pool_size: usize,
    pool_capacity: usize,
}

impl PackedSparseMap {
    pub fn new(initial_owner_capacity: usize, initial_pool_capacity: usize) -> Self {
        let owner_size = initial_owner_capacity.max(1);
        let pool_capacity = initial_pool_capacity.max(1024);
        Self {
            offsets: vec![0; owner_size],
            lengths: vec![0; owner_size],
            capacities: vec![0; owner_size],
            keys: vec![0; pool_capacity],
            values: vec![0; pool_capacity],
            pool_size: 0,
            pool_capacity,
        }
    }

    #[doc(alias = "getOrInsert")]
    pub fn get_or_insert(&mut self, owner: usize, key: i32, create_value: impl FnOnce() -> i32) -> i32 {
        self.ensure_owner_capacity(owner);
        let offset = self.offsets[owner] as usize;
        let length = self.lengths[owner] as usize;
        let (found, index) = self.binary_search(offset, length, key);
        if found {
            return self.values[offset + index];
        }
        self.ensure_owner_list_capacity(owner, length + 1);
        let updated_offset = self.offsets[owner] as usize;
        let updated_length = self.lengths[owner] as usize;
        let insert_pos = self.binary_search(updated_offset, updated_length, key).1;
        let mut i = updated_length;
        while i > insert_pos {
            self.keys[updated_offset + i] = self.keys[updated_offset + i - 1];
            self.values[updated_offset + i] = self.values[updated_offset + i - 1];
            i -= 1;
        }
        let value = create_value();
        self.keys[updated_offset + insert_pos] = key;
        self.values[updated_offset + insert_pos] = value;
        self.lengths[owner] = (updated_length + 1) as i32;
        value
    }

    pub fn get(&self, owner: usize, key: i32) -> Option<i32> {
        if owner >= self.offsets.len() {
            return None;
        }
        let offset = self.offsets[owner] as usize;
        let length = self.lengths[owner] as usize;
        let (found, index) = self.binary_search(offset, length, key);
        if found { Some(self.values[offset + index]) } else { None }
    }

    fn binary_search(&self, offset: usize, length: usize, key: i32) -> (bool, usize) {
        let mut low: i64 = 0;
        let mut high: i64 = length as i64 - 1;
        while low <= high {
            let mid = ((low + high) >> 1) as usize;
            let current = self.keys[offset + mid];
            if current == key {
                return (true, mid);
            }
            if current < key {
                low = mid as i64 + 1;
            } else {
                high = mid as i64 - 1;
            }
        }
        (false, low as usize)
    }

    fn ensure_owner_capacity(&mut self, owner: usize) {
        if owner < self.offsets.len() {
            return;
        }
        let mut new_size = self.offsets.len();
        if new_size == 0 {
            new_size = 1;
        }
        while new_size <= owner {
            new_size <<= 1;
        }
        self.resize_owners(new_size);
    }

    fn ensure_owner_list_capacity(&mut self, owner: usize, required: usize) {
        let cap = self.capacities[owner] as usize;
        if cap >= required {
            return;
        }
        let new_cap = if cap == 0 { required.max(4) } else { (cap << 1).max(required) };
        self.ensure_pool_capacity(new_cap);
        let old_offset = self.offsets[owner] as usize;
        let len = self.lengths[owner] as usize;
        let new_offset = self.pool_size;
        for i in 0..len {
            self.keys[new_offset + i] = self.keys[old_offset + i];
            self.values[new_offset + i] = self.values[old_offset + i];
        }
        self.offsets[owner] = new_offset as i32;
        self.capacities[owner] = new_cap as i32;
        self.pool_size += new_cap;
    }

    fn ensure_pool_capacity(&mut self, additional: usize) {
        let required = self.pool_size + additional;
        if required <= self.pool_capacity {
            return;
        }
        let mut new_capacity = (self.pool_capacity << 1).max(1024);
        while new_capacity < required {
            new_capacity <<= 1;
        }
        let mut new_keys = vec![0; new_capacity];
        let mut new_values = vec![0; new_capacity];
        new_keys[..self.keys.len()].copy_from_slice(&self.keys);
        new_values[..self.values.len()].copy_from_slice(&self.values);
        self.keys = new_keys;
        self.values = new_values;
        self.pool_capacity = new_capacity;
    }

    fn resize_owners(&mut self, new_size: usize) {
        let mut new_offsets = vec![0; new_size];
        let mut new_lengths = vec![0; new_size];
        let mut new_caps = vec![0; new_size];
        new_offsets[..self.offsets.len()].copy_from_slice(&self.offsets);
        new_lengths[..self.lengths.len()].copy_from_slice(&self.lengths);
        new_caps[..self.capacities.len()].copy_from_slice(&self.capacities);
        self.offsets = new_offsets;
        self.lengths = new_lengths;
        self.capacities = new_caps;
    }
}
