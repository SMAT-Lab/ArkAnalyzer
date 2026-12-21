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

use std::collections::{HashMap, HashSet};

/// Largest extra tail `register` will leave on `live`. Growth adds at most this many
/// slots (and at least 1,024 while the list is still small), so a 1.5M-entry table
/// does not double to a half-empty buffer.
pub const TEMP_LIST_BATCH: usize = 65_536;

/// Content identity for [`TempSignatureCanonicalizer::register_shared`].
///
/// `register` still hands out a fresh id on every call. `register_shared` returns an
/// existing live id when `share_eq` matches, so repeated field-signature routing during
/// inference does not append another row.
pub trait TempShare: Clone {
    fn share_hash(&self) -> u64;
    fn share_eq(&self, other: &Self) -> bool;
}

/// Temporary signature table addressed by a monotonic id.
///
/// Registered ids stay stable for the life of the table. Only live rows keep their payload:
/// retired ids are `None` through every accessor, keep their replacement mapping, and are never
/// handed out again. The payload list itself is compact, so a table with mostly retired rows
/// does not pay for one slot per issued id; the id space is a narrow `u32` map.
pub struct TempSignatureCanonicalizer<S: Clone> {
    live: Vec<S>,
    live_ids: Vec<u32>,
    live_slots: Vec<u32>,
    replacements: HashMap<usize, i32>,
    pinned: HashSet<usize>,
    shared: HashMap<u64, Vec<usize>>,
}

impl<S: Clone> TempSignatureCanonicalizer<S> {
    pub fn new() -> Self {
        Self {
            live: Vec::new(),
            live_ids: Vec::new(),
            live_slots: Vec::new(),
            replacements: HashMap::new(),
            pinned: HashSet::new(),
            shared: HashMap::new(),
        }
    }

    /// Returns the id of a live row equal to `sig`, or appends one.
    ///
    /// Retired rows are not reused. Already issued ids stay put; only this call can
    /// observe the new id.
    pub fn register_shared(&mut self, sig: &S) -> usize
    where
        S: TempShare,
    {
        let hash = sig.share_hash();
        if let Some(id) = self.shared.get(&hash).and_then(|ids| self.find_shared(sig, ids)) {
            return id;
        }
        let id = self.register(sig.clone());
        self.shared.entry(hash).or_default().push(id);
        id
    }

    fn find_shared(&self, sig: &S, ids: &[usize]) -> Option<usize>
    where
        S: TempShare,
    {
        for &id in ids {
            let Some(&slot) = self.live_slots.get(id) else {
                continue;
            };
            if slot == 0 {
                continue;
            }
            if self.live[(slot - 1) as usize].share_eq(sig) {
                return Some(id);
            }
        }
        None
    }

    pub fn register(&mut self, sig: S) -> usize {
        if self.live.len() == self.live.capacity() {
            let batch = (self.live.len() / 8).clamp(1_024, TEMP_LIST_BATCH);
            self.live.reserve_exact(batch);
        }
        let id = self.live_slots.len();
        self.live.push(sig);
        self.live_ids.push(id as u32);
        self.live_slots.push((self.live.len()) as u32);
        id
    }

    /// Total issued id space. Retired ids stay inside this range but resolve to `None`.
    pub fn len(&self) -> usize {
        self.live_slots.len()
    }

    /// `(len, capacity)` of the compact live signature list.
    pub fn list_span(&self) -> (usize, usize) {
        (self.live.len(), self.live.capacity())
    }

    /// Bytes of the live signature list, the id-slot map and the retire/pin/shared side tables.
    ///
    /// The heap inside each live signature is not included.
    pub fn buffer_bytes(&self) -> u64 {
        let mut bytes = self.live.capacity() as u64 * std::mem::size_of::<S>() as u64;
        bytes += self.live_ids.capacity() as u64 * std::mem::size_of::<u32>() as u64;
        bytes += self.live_slots.capacity() as u64 * std::mem::size_of::<u32>() as u64;
        bytes += hash_map_bytes(&self.replacements);
        bytes += hash_set_bytes(&self.pinned);
        bytes += hash_map_bytes(&self.shared);
        for ids in self.shared.values() {
            bytes += ids.capacity() as u64 * std::mem::size_of::<usize>() as u64;
        }
        bytes
    }

    pub fn for_each_live(&self, mut visit: impl FnMut(&S)) {
        for item in &self.live {
            visit(item);
        }
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.live_slots.is_empty()
    }

    pub fn shrink_to_fit(&mut self) {
        self.live.shrink_to_fit();
        self.live_ids.shrink_to_fit();
        self.live_slots.shrink_to_fit();
        self.replacements.shrink_to_fit();
        self.pinned.shrink_to_fit();
        self.shared.shrink_to_fit();
    }

    fn slot_of(&self, id: usize) -> Option<usize> {
        let slot = *self.live_slots.get(id)?;
        if slot == 0 { None } else { Some((slot - 1) as usize) }
    }

    pub fn get(&self, id: usize) -> Option<S> {
        self.slot_of(id).and_then(|index| self.live.get(index).cloned())
    }

    #[doc(alias = "getRef")]
    pub fn get_ref(&self, id: usize) -> Option<&S> {
        self.slot_of(id).and_then(|index| self.live.get(index))
    }

    #[doc(alias = "getMut")]
    pub fn get_mut(&mut self, id: usize) -> Option<&mut S> {
        let index = self.slot_of(id)?;
        self.live.get_mut(index)
    }

    pub fn retire(&mut self, id: usize) {
        let Some(slot) = self.live_slots.get(id).copied() else {
            return;
        };
        if slot == 0 {
            return;
        }
        self.live_slots[id] = 0;
        let index = (slot - 1) as usize;
        self.live.swap_remove(index);
        self.live_ids.swap_remove(index);
        if index < self.live_ids.len() {
            let moved = self.live_ids[index] as usize;
            self.live_slots[moved] = (index + 1) as u32;
        }
        self.pinned.remove(&id);
    }

    pub fn retire_with_replacement(&mut self, id: usize, formal_id: i32) {
        self.retire(id);
        if self.live_slots.get(id).is_some() && !self.replacements.contains_key(&id) {
            self.replacements.insert(id, formal_id);
        }
    }

    #[doc(alias = "getReplacement")]
    pub fn get_replacement(&self, id: usize) -> i32 {
        self.replacements.get(&id).copied().filter(|&replacement| replacement > 0).unwrap_or(-1)
    }

    pub fn pin(&mut self, id: usize) {
        if self.slot_of(id).is_some() {
            self.pinned.insert(id);
        }
    }

    #[doc(alias = "isPinned")]
    pub fn is_pinned(&self, id: usize) -> bool {
        self.slot_of(id).is_some() && self.pinned.contains(&id)
    }

    pub fn total_registered(&self) -> usize {
        self.live_slots.len()
    }

    pub fn retired_count(&self) -> usize {
        self.live_slots.len().saturating_sub(self.live.len())
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// Retires every live row whose id `keep` rejects, then shrinks the payload buffers.
    /// Issued ids stay valid; retired rows resolve to `None` and can never be reused.
    pub fn retire_unreferenced(&mut self, keep: impl Fn(usize) -> bool) -> usize {
        let mut removed = 0usize;
        let mut index = 0usize;
        while index < self.live.len() {
            let id = self.live_ids[index] as usize;
            if keep(id) {
                index += 1;
                continue;
            }
            self.live.swap_remove(index);
            self.live_ids.swap_remove(index);
            if index < self.live_ids.len() {
                let moved = self.live_ids[index] as usize;
                self.live_slots[moved] = (index + 1) as u32;
            }
            self.live_slots[id] = 0;
            self.pinned.remove(&id);
            removed += 1;
        }
        if removed > 0 {
            self.live.shrink_to_fit();
            self.live_ids.shrink_to_fit();
            self.replacements.shrink_to_fit();
        }
        removed
    }

    pub fn clear(&mut self) {
        self.live.clear();
        self.live_ids.clear();
        self.live_slots.clear();
        self.replacements.clear();
        self.pinned.clear();
        self.shared.clear();
    }
}

fn hash_map_bytes<K, V>(map: &HashMap<K, V>) -> u64 {
    hash_buckets(map.capacity()) * (std::mem::size_of::<(K, V)>() as u64 + 1)
}

fn hash_set_bytes<T>(set: &HashSet<T>) -> u64 {
    hash_buckets(set.capacity()) * (std::mem::size_of::<T>() as u64 + 1)
}

fn hash_buckets(capacity: usize) -> u64 {
    (capacity * 8).div_ceil(7).next_power_of_two() as u64
}

impl<S: Clone> Default for TempSignatureCanonicalizer<S> {
    fn default() -> Self {
        Self::new()
    }
}
