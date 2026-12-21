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

use crate::utils::canonicalizer::{CanonBufferBytes, CanonKey, Canonicalizer};

pub struct SignatureCanonicalizer<S: CanonKey + Clone> {
    canonicalizer: Canonicalizer<S>,
}

impl<S: CanonKey + Clone> SignatureCanonicalizer<S> {
    pub fn new() -> Self {
        Self { canonicalizer: Canonicalizer::new() }
    }
    #[doc(alias = "getOrCreateID")]
    pub fn get_or_create_id(&mut self, sig: &S) -> usize {
        self.canonicalizer.get_id(sig)
    }
    #[doc(alias = "getExistingID")]
    pub fn get_existing_id(&mut self, sig: &S) -> i64 {
        self.canonicalizer.get_existing_id(sig)
    }
    pub fn find_existing_id(&self, sig: &S) -> i64 {
        self.canonicalizer.find_existing_id(sig)
    }
    pub fn get(&self, id: usize) -> Option<S> {
        self.canonicalizer.get(id)
    }
    #[doc(alias = "getRef")]
    pub fn get_ref(&self, id: usize) -> Option<&S> {
        self.canonicalizer.get_ref(id)
    }
    #[doc(alias = "getMut")]
    pub fn get_mut(&mut self, id: usize) -> Option<&mut S> {
        self.canonicalizer.get_mut(id)
    }
    pub fn size(&self) -> usize {
        self.canonicalizer.size()
    }
    pub fn list_span(&self) -> (usize, usize) {
        self.canonicalizer.list_span()
    }
    pub fn buffer_bytes(&self) -> CanonBufferBytes {
        self.canonicalizer.buffer_bytes()
    }
    pub fn for_each(&self, visit: impl FnMut(&S)) {
        self.canonicalizer.for_each(visit);
    }
    pub fn clear(&mut self) {
        self.canonicalizer.clear();
    }
    pub fn shrink_to_fit(&mut self) {
        self.canonicalizer.shrink_to_fit();
    }
}

impl<S: CanonKey + Clone> Default for SignatureCanonicalizer<S> {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SignatureModelCanonicalizer<S: CanonKey + Clone, M> {
    pub sig: SignatureCanonicalizer<S>,
    live: Vec<M>,
    live_ids: Vec<u32>,
    live_slots: Vec<u32>,
    archived: Vec<Option<M>>,
}

impl<S: CanonKey + Clone, M> SignatureModelCanonicalizer<S, M> {
    pub fn new() -> Self {
        Self {
            sig: SignatureCanonicalizer::new(),
            live: Vec::new(),
            live_ids: Vec::new(),
            live_slots: Vec::new(),
            archived: Vec::new(),
        }
    }
    #[doc(alias = "getOrCreateID")]
    pub fn get_or_create_id(&mut self, sig: &S) -> usize {
        self.sig.get_or_create_id(sig)
    }
    #[doc(alias = "getExistingID")]
    pub fn get_existing_id(&mut self, sig: &S) -> i64 {
        self.sig.get_existing_id(sig)
    }
    pub fn find_existing_id(&self, sig: &S) -> i64 {
        self.sig.find_existing_id(sig)
    }
    pub fn get(&self, id: usize) -> Option<S> {
        self.sig.get(id)
    }
    #[doc(alias = "getRef")]
    pub fn get_ref(&self, id: usize) -> Option<&S> {
        self.sig.get_ref(id)
    }
    #[doc(alias = "getMut")]
    pub fn get_mut(&mut self, id: usize) -> Option<&mut S> {
        self.sig.get_mut(id)
    }
    pub fn size(&self) -> usize {
        self.sig.size()
    }
    pub fn buffer_bytes(&self) -> CanonBufferBytes {
        self.sig.buffer_bytes()
    }
    /// Bytes of the compact live model list and its id-to-slot map.
    pub fn model_buffer_bytes(&self) -> u64 {
        let live = self.live.capacity() as u64 * std::mem::size_of::<M>() as u64;
        let ids = self.live_ids.capacity() as u64 * std::mem::size_of::<u32>() as u64;
        let slots = self.live_slots.capacity() as u64 * std::mem::size_of::<u32>() as u64;
        live + ids + slots
    }
    pub fn model_id_map_bytes(&self) -> u64 {
        let ids = self.live_ids.capacity() as u64 * std::mem::size_of::<u32>() as u64;
        let slots = self.live_slots.capacity() as u64 * std::mem::size_of::<u32>() as u64;
        ids + slots
    }
    /// `(len, capacity)` of the compact live model list.
    pub fn model_span(&self) -> (usize, usize) {
        (self.live.len(), self.live.capacity())
    }
    pub fn signature_span(&self) -> (usize, usize) {
        self.sig.list_span()
    }
    pub fn for_each_signature(&self, visit: impl FnMut(&S)) {
        self.sig.for_each(visit);
    }
    pub fn for_each_model(&self, mut visit: impl FnMut(&M)) {
        for model in &self.live {
            visit(model);
        }
    }
    #[doc(alias = "setModel")]
    pub fn set_model(&mut self, id: usize, model: M) {
        if id >= self.live_slots.len() {
            self.live_slots.resize(id + 1, 0);
        }
        let slot = self.live_slots[id];
        if slot == 0 {
            let index = self.live.len();
            self.live.push(model);
            self.live_ids.push(id as u32);
            self.live_slots[id] = (index + 1) as u32;
        } else {
            self.live[(slot - 1) as usize] = model;
        }
    }
    #[doc(alias = "getModel")]
    pub fn get_model(&self, id: usize) -> Option<&M> {
        self.get_live_model(id).or_else(|| self.archived.get(id).and_then(|m| m.as_ref()))
    }
    #[doc(alias = "getModelMut")]
    pub fn get_model_mut(&mut self, id: usize) -> Option<&mut M> {
        let slot = *self.live_slots.get(id)?;
        if slot == 0 { None } else { self.live.get_mut((slot - 1) as usize) }
    }
    #[doc(alias = "getLiveModel")]
    pub fn get_live_model(&self, id: usize) -> Option<&M> {
        let slot = *self.live_slots.get(id)?;
        if slot == 0 { None } else { self.live.get((slot - 1) as usize) }
    }
    pub fn remove_model(&mut self, id: usize) {
        self.take_live(id);
    }
    fn take_live(&mut self, id: usize) -> Option<M> {
        let slot = *self.live_slots.get(id)?;
        if slot == 0 {
            return None;
        }
        self.live_slots[id] = 0;
        let index = (slot - 1) as usize;
        let model = self.live.swap_remove(index);
        self.live_ids.swap_remove(index);
        if index < self.live_ids.len() {
            let moved = self.live_ids[index] as usize;
            self.live_slots[moved] = (index + 1) as u32;
        }
        Some(model)
    }
    /// Moves a live model into the archive, where `get_model` keeps resolving it by id while
    /// live-model listings and slot accounting leave it out.
    pub fn archive_model(&mut self, id: usize) -> bool {
        let Some(model) = self.take_live(id) else {
            return false;
        };
        if id >= self.archived.len() {
            self.archived.resize_with(id + 1, || None);
        }
        self.archived[id] = Some(model);
        true
    }
    pub fn for_each_archived_model(&self, mut visit: impl FnMut(&M)) {
        for model in self.archived.iter().flatten() {
            visit(model);
        }
    }
    /// Archived model count and `(len, capacity)` of the id-addressed archive slot list.
    pub fn archived_count(&self) -> usize {
        self.archived.iter().filter(|slot| slot.is_some()).count()
    }
    pub fn archived_span(&self) -> (usize, usize) {
        (self.archived.len(), self.archived.capacity())
    }
    pub fn archived_buffer_bytes(&self) -> u64 {
        self.archived.capacity() as u64 * std::mem::size_of::<Option<M>>() as u64
    }
    pub fn shrink_to_fit(&mut self) {
        self.sig.shrink_to_fit();
        self.live.shrink_to_fit();
        self.live_ids.shrink_to_fit();
        self.live_slots.shrink_to_fit();
        self.archived.shrink_to_fit();
    }
    pub fn clear_models(&mut self) {
        self.live.clear();
        self.live_ids.clear();
        self.live_slots.clear();
        self.archived.clear();
    }
    pub fn clear(&mut self) {
        self.sig.clear();
        self.live.clear();
        self.live_ids.clear();
        self.live_slots.clear();
        self.archived.clear();
    }
}

impl<S: CanonKey + Clone, M> Default for SignatureModelCanonicalizer<S, M> {
    fn default() -> Self {
        Self::new()
    }
}
