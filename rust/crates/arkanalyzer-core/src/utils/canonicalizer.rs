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

const MIN_TABLE_CAPACITY: usize = 16;
const DEFAULT_LOAD_FACTOR: f64 = 0.7;
const MAX_TABLE_CAPACITY: usize = 0x40000000;

pub trait CanonKey {
    fn get_hash_code(&self) -> u32;
    fn equals(&self, other: &Self) -> bool;
}

fn vec_buffer_bytes<T>(values: &Vec<T>) -> u64 {
    values.capacity() as u64 * std::mem::size_of::<T>() as u64
}

fn next_power_of_two_at_least(value: usize) -> usize {
    let mut capacity = MIN_TABLE_CAPACITY;
    while capacity < value {
        capacity *= 2;
        if capacity > MAX_TABLE_CAPACITY {
            panic!("Canonicalizer table capacity {value} exceeds supported capacity");
        }
    }
    capacity
}

fn mix_number(value: u32) -> u32 {
    let mut hash = (value ^ 0x9e3779b9).wrapping_mul(0x85ebca6b);
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb352d);
    hash ^= hash >> 15;
    hash
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    Uninitialized,
    NumberWithEquality,
}

pub struct CanonicalizerStats {
    pub size: usize,
    pub bucket_count: usize,
    pub collision_count: usize,
    pub max_chain_length: usize,
}

/// Bytes of the id list and the open-addressing side tables.
///
/// `list_bytes` is `Vec<Option<T>>` capacity times the element size. The heap inside `T`
/// (strings, nested vectors) is not included. `table_bytes` is the key, head, occupied
/// and next-id arrays.
pub struct CanonBufferBytes {
    pub list_bytes: u64,
    pub table_bytes: u64,
}

impl CanonBufferBytes {
    pub fn total(&self) -> u64 {
        self.list_bytes + self.table_bytes
    }
}

pub struct Canonicalizer<T: CanonKey + Clone> {
    list: Vec<Option<T>>,
    strategy: Strategy,
    number_keys: Vec<i32>,
    number_heads: Vec<i32>,
    number_occupied: Vec<u8>,
    next_by_id: Vec<i32>,
    bucket_count: usize,
    threshold: usize,
    mask: usize,
    collision_count: usize,
    max_chain_length: usize,
}

impl<T: CanonKey + Clone> Canonicalizer<T> {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            strategy: Strategy::Uninitialized,
            number_keys: Vec::new(),
            number_heads: Vec::new(),
            number_occupied: Vec::new(),
            next_by_id: Vec::new(),
            bucket_count: 0,
            threshold: 0,
            mask: 0,
            collision_count: 0,
            max_chain_length: 0,
        }
    }

    #[doc(alias = "getID")]
    pub fn get_id(&mut self, item: &T) -> usize {
        self.ensure_strategy();
        let key = item.get_hash_code() as i32;
        self.get_number_key_id(key, item)
    }

    #[doc(alias = "getExistingID")]
    pub fn get_existing_id(&mut self, item: &T) -> i64 {
        self.ensure_strategy();
        let key = item.get_hash_code() as i32;
        self.get_existing_number_key_id(key, item)
    }

    /// Read-only variant of [`Canonicalizer::get_existing_id`] for lookups through a shared reference.
    pub fn find_existing_id(&self, item: &T) -> i64 {
        if self.strategy == Strategy::Uninitialized {
            return -1;
        }
        self.get_existing_number_key_id(item.get_hash_code() as i32, item)
    }

    pub fn get(&self, id: usize) -> Option<T> {
        self.list.get(id).cloned().flatten()
    }

    #[doc(alias = "getRef")]
    pub fn get_ref(&self, id: usize) -> Option<&T> {
        self.list.get(id).and_then(|o| o.as_ref())
    }

    #[doc(alias = "getMut")]
    pub fn get_mut(&mut self, id: usize) -> Option<&mut T> {
        self.list.get_mut(id).and_then(|o| o.as_mut())
    }

    pub fn remove_at(&mut self, id: usize) {
        if id < self.list.len() {
            self.list[id] = None;
        }
    }

    pub fn size(&self) -> usize {
        self.list.len()
    }

    /// `(len, capacity)` of the id list. The tail `capacity - len` is unused doubling space.
    pub fn list_span(&self) -> (usize, usize) {
        (self.list.len(), self.list.capacity())
    }

    pub fn buffer_bytes(&self) -> CanonBufferBytes {
        CanonBufferBytes {
            list_bytes: vec_buffer_bytes(&self.list),
            table_bytes: vec_buffer_bytes(&self.number_keys) + vec_buffer_bytes(&self.number_heads) + vec_buffer_bytes(&self.number_occupied) + vec_buffer_bytes(&self.next_by_id),
        }
    }

    pub fn for_each(&self, mut visit: impl FnMut(&T)) {
        for item in self.list.iter().flatten() {
            visit(item);
        }
    }

    pub fn shrink_to_fit(&mut self) {
        self.list.shrink_to_fit();
    }

    #[doc(alias = "getStats")]
    pub fn get_stats(&self) -> CanonicalizerStats {
        CanonicalizerStats {
            size: self.list.len(),
            bucket_count: self.bucket_count,
            collision_count: self.collision_count,
            max_chain_length: self.max_chain_length,
        }
    }

    pub fn clear(&mut self) {
        self.list = Vec::new();
        self.strategy = Strategy::Uninitialized;
        self.number_keys = Vec::new();
        self.number_heads = Vec::new();
        self.number_occupied = Vec::new();
        self.next_by_id = Vec::new();
        self.bucket_count = 0;
        self.threshold = 0;
        self.mask = 0;
        self.collision_count = 0;
        self.max_chain_length = 0;
    }

    fn ensure_strategy(&mut self) {
        if self.strategy != Strategy::Uninitialized {
            return;
        }
        self.strategy = Strategy::NumberWithEquality;
        self.initialize_number_table(1024);
    }

    fn get_number_key_id(&mut self, key: i32, item: &T) -> usize {
        let slot = self.find_number_slot(key);
        if self.number_occupied[slot] == 0 {
            return self.append_number_bucket(slot, key, item.clone());
        }
        let mut chain_length = 0;
        let mut id = self.number_heads[slot];
        while id != -1 {
            let idx = id as usize;
            if let Some(found) = self.try_match_number_entry(idx, item, &mut chain_length) {
                return found;
            }
            id = self.next_by_id[idx];
        }
        self.collision_count += 1;
        self.update_max_chain_length(chain_length + 1);
        self.append_number_id(slot, item.clone())
    }

    fn try_match_number_entry(&mut self, idx: usize, item: &T, chain_length: &mut usize) -> Option<usize> {
        let Some(stored) = &self.list[idx] else {
            return None;
        };
        *chain_length += 1;
        if item.equals(stored) {
            self.update_max_chain_length(*chain_length);
            return Some(idx);
        }
        None
    }

    fn get_existing_number_key_id(&self, key: i32, item: &T) -> i64 {
        let slot = self.find_existing_number_slot(key);
        if slot < 0 {
            return -1;
        }
        let mut id = self.number_heads[slot as usize];
        while id != -1 {
            let idx = id as usize;
            if let Some(stored) = &self.list[idx]
                && item.equals(stored)
            {
                return idx as i64;
            }
            id = self.next_by_id[idx];
        }
        -1
    }

    fn append_number_bucket(&mut self, _slot: usize, key: i32, item: T) -> usize {
        self.ensure_bucket_capacity_for_insert();
        let insert_slot = self.find_number_slot(key);
        let id = self.list.len();
        self.ensure_next_capacity(id + 1);
        self.number_keys[insert_slot] = key;
        self.number_heads[insert_slot] = id as i32;
        self.number_occupied[insert_slot] = 1;
        self.next_by_id[id] = -1;
        self.bucket_count += 1;
        self.update_max_chain_length(1);
        self.list.push(Some(item));
        id
    }

    fn append_number_id(&mut self, slot: usize, item: T) -> usize {
        let id = self.list.len();
        self.ensure_next_capacity(id + 1);
        self.next_by_id[id] = self.number_heads[slot];
        self.number_heads[slot] = id as i32;
        self.list.push(Some(item));
        id
    }

    fn initialize_number_table(&mut self, expected_entries: usize) {
        let capacity = next_power_of_two_at_least((expected_entries as f64 / DEFAULT_LOAD_FACTOR).ceil() as usize);
        self.number_keys = vec![0; capacity];
        self.number_heads = vec![-1; capacity];
        self.number_occupied = vec![0; capacity];
        self.next_by_id = vec![-1; expected_entries.max(16)];
        self.mask = capacity - 1;
        self.threshold = ((capacity as f64 * DEFAULT_LOAD_FACTOR).floor() as usize).max(1);
    }

    fn ensure_bucket_capacity_for_insert(&mut self) {
        if self.bucket_count < self.threshold {
            return;
        }
        let new_capacity = self.number_keys.len() * 2;
        self.rehash_number_table(new_capacity);
    }

    fn ensure_next_capacity(&mut self, required: usize) {
        if required <= self.next_by_id.len() {
            return;
        }
        let mut new_capacity = if self.next_by_id.is_empty() { 16 } else { self.next_by_id.len() };
        while new_capacity < required {
            new_capacity *= 2;
        }
        let mut next = vec![-1; new_capacity];
        next[..self.next_by_id.len()].copy_from_slice(&self.next_by_id);
        self.next_by_id = next;
    }

    fn find_number_slot(&self, key: i32) -> usize {
        let mut slot = (mix_number(key as u32) & self.mask as u32) as usize;
        while self.number_occupied[slot] != 0 && self.number_keys[slot] != key {
            slot = (slot + 1) & self.mask;
        }
        slot
    }

    fn find_existing_number_slot(&self, key: i32) -> i64 {
        let mut slot = (mix_number(key as u32) & self.mask as u32) as usize;
        while self.number_occupied[slot] != 0 {
            if self.number_keys[slot] == key {
                return slot as i64;
            }
            slot = (slot + 1) & self.mask;
        }
        -1
    }

    fn rehash_number_table(&mut self, new_capacity: usize) {
        self.initialize_number_table_with_capacity(new_capacity);
        let items = std::mem::take(&mut self.list);
        for item in items.into_iter().flatten() {
            let key = item.get_hash_code() as i32;
            let slot = self.find_number_slot(key);
            if self.number_occupied[slot] == 0 {
                self.append_number_bucket(slot, key, item);
            } else {
                self.append_number_id(slot, item);
            }
        }
    }

    fn initialize_number_table_with_capacity(&mut self, capacity: usize) {
        if capacity > MAX_TABLE_CAPACITY {
            panic!("Canonicalizer number table capacity {capacity} exceeds supported capacity");
        }
        self.number_keys = vec![0; capacity];
        self.number_heads = vec![-1; capacity];
        self.number_occupied = vec![0; capacity];
        self.next_by_id = vec![-1; (self.list.len() * 2).max(16)];
        self.mask = capacity - 1;
        self.threshold = ((capacity as f64 * DEFAULT_LOAD_FACTOR).floor() as usize).max(1);
        self.bucket_count = 0;
    }

    fn update_max_chain_length(&mut self, length: usize) {
        if length > self.max_chain_length {
            self.max_chain_length = length;
        }
    }
}

impl<T: CanonKey + Clone> Default for Canonicalizer<T> {
    fn default() -> Self {
        Self::new()
    }
}
