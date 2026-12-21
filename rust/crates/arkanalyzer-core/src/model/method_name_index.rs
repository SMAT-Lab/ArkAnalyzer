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

use crate::base::ids::MethodId;
use std::sync::Arc;

#[derive(Clone, Debug)]
struct MethodNameEntry {
    name: Box<str>,
    start: u32,
    len: u32,
}

/// Order-preserving method-name to method-id index for one class side.
///
/// Entries stay in a flat vector and all ids share one pool, so a name with a single method
/// needs no separate allocation for its ids. Per-class indexes are small, so lookups scan
/// linearly instead of carrying a hash table.
#[derive(Clone, Debug, Default)]
pub struct MethodNameIndex {
    entries: Vec<MethodNameEntry>,
    ids: Vec<MethodId>,
}

impl MethodNameIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shares one immutable empty index across classes; the first write clones it via `Arc::make_mut`.
    pub fn shared_empty() -> Arc<Self> {
        static EMPTY: std::sync::OnceLock<Arc<MethodNameIndex>> = std::sync::OnceLock::new();
        Arc::clone(EMPTY.get_or_init(|| Arc::new(MethodNameIndex::new())))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.ids.clear();
    }

    pub fn get(&self, name: &str) -> Option<&[MethodId]> {
        self.position(name).map(|index| self.slice(index))
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.position(name).is_some()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        self.entries.iter().map(|entry| entry.name.as_ref())
    }

    pub fn values(&self) -> impl Iterator<Item = &[MethodId]> + '_ {
        (0..self.entries.len()).map(|index| self.slice(index))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &[MethodId])> + '_ {
        (0..self.entries.len()).map(|index| (self.entries[index].name.as_ref(), self.slice(index)))
    }

    /// Replaces the ids of `name` with the single `id`, keeping an existing key's position.
    pub fn insert(&mut self, name: impl Into<Box<str>>, id: MethodId) {
        let name = name.into();
        match self.position(&name) {
            Some(index) => self.replace_span(index, id),
            None => {
                let start = self.ids.len() as u32;
                self.reserve_id();
                self.ids.push(id);
                self.reserve_entry();
                self.entries.push(MethodNameEntry { name, start, len: 1 });
            }
        }
    }

    /// Appends `id` under `name`, adding the name at the end when it is not present yet.
    pub fn append_id(&mut self, name: impl Into<Box<str>>, id: MethodId) {
        let name = name.into();
        let Some(index) = self.position(&name) else {
            let start = self.ids.len() as u32;
            self.reserve_id();
            self.ids.push(id);
            self.reserve_entry();
            self.entries.push(MethodNameEntry { name, start, len: 1 });
            return;
        };
        let (start, len) = self.span(index);
        let end = start + len;
        self.reserve_id();
        self.ids.insert(end, id);
        for entry in &mut self.entries {
            if entry.start as usize >= end {
                entry.start += 1;
            }
        }
        self.entries[index].len += 1;
    }

    /// Replaces the ids of an existing `name` with the single `id` unless they already contain it.
    pub fn replace_ids_if_absent(&mut self, name: &str, id: MethodId) {
        let Some(index) = self.position(name) else {
            return;
        };
        if self.slice(index).contains(&id) {
            return;
        }
        self.replace_span(index, id);
    }

    /// Removes `id` from `name`, dropping the name once no ids remain.
    pub fn remove_id(&mut self, name: &str, id: MethodId) -> bool {
        let Some(index) = self.position(name) else {
            return false;
        };
        let (start, len) = self.span(index);
        let Some(offset) = self.ids[start..start + len].iter().position(|candidate| *candidate == id) else {
            return false;
        };
        self.ids.remove(start + offset);
        for entry in &mut self.entries {
            if entry.start as usize > start {
                entry.start -= 1;
            }
        }
        if len == 1 {
            self.entries.remove(index);
        } else {
            self.entries[index].len -= 1;
        }
        true
    }

    pub fn shrink_to_fit(&mut self) {
        self.entries.shrink_to_fit();
        self.ids.shrink_to_fit();
    }

    /// Bytes owned outside the index header: entry slab, id pool and key bytes.
    pub fn heap_bytes(&self) -> u64 {
        let mut bytes = self.entries.capacity() as u64 * std::mem::size_of::<MethodNameEntry>() as u64;
        bytes += self.ids.capacity() as u64 * std::mem::size_of::<MethodId>() as u64;
        for entry in &self.entries {
            bytes += entry.name.len() as u64;
        }
        bytes
    }

    // Most class indexes hold only a few names; growing by a single slot keeps their vector
    // capacities exact instead of reserving four entries for the first name.
    fn reserve_entry(&mut self) {
        if self.entries.len() == self.entries.capacity() {
            let extra = if self.entries.len() < 8 { 1 } else { self.entries.len() };
            self.entries.reserve_exact(extra);
        }
    }

    fn reserve_id(&mut self) {
        if self.ids.len() == self.ids.capacity() {
            let extra = if self.ids.len() < 8 { 1 } else { self.ids.len() / 2 + 1 };
            self.ids.reserve_exact(extra);
        }
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| &*entry.name == name)
    }

    fn span(&self, index: usize) -> (usize, usize) {
        let entry = &self.entries[index];
        (entry.start as usize, entry.len as usize)
    }

    fn slice(&self, index: usize) -> &[MethodId] {
        let (start, len) = self.span(index);
        &self.ids[start..start + len]
    }

    fn replace_span(&mut self, index: usize, id: MethodId) {
        let (start, len) = self.span(index);
        if len == 1 {
            self.ids[start] = id;
            return;
        }
        self.ids.drain(start..start + len);
        for entry in &mut self.entries {
            if entry.start as usize > start {
                entry.start -= len as u32;
            }
        }
        let new_start = self.ids.len() as u32;
        self.ids.push(id);
        let entry = &mut self.entries[index];
        entry.start = new_start;
        entry.len = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::MethodNameEntry;
    use super::MethodNameIndex;
    use crate::base::ids::MethodId;
    use indexmap::IndexMap;

    fn id(raw: u32) -> MethodId {
        MethodId::new(raw).expect("method id")
    }

    fn assert_equivalent(index: &MethodNameIndex, reference: &IndexMap<String, Vec<MethodId>>) {
        let names: Vec<&str> = index.keys().collect();
        let expected_names: Vec<&str> = reference.keys().map(String::as_str).collect();
        assert_eq!(names, expected_names);
        assert_eq!(index.len(), reference.len());
        assert_eq!(index.is_empty(), reference.is_empty());
        for (name, ids) in reference {
            assert_eq!(index.get(name).map(|ids| ids.to_vec()), Some(ids.clone()), "get({name})");
            assert!(index.contains_key(name), "contains_key({name})");
        }
        let actual: Vec<(&str, Vec<MethodId>)> = index.iter().map(|(name, ids)| (name, ids.to_vec())).collect();
        let expected: Vec<(&str, Vec<MethodId>)> = reference.iter().map(|(name, ids)| (name.as_str(), ids.clone())).collect();
        assert_eq!(actual, expected);
        let actual_values: Vec<Vec<MethodId>> = index.values().map(|ids| ids.to_vec()).collect();
        assert_eq!(actual_values, reference.values().cloned().collect::<Vec<_>>());
    }

    fn append_reference(reference: &mut IndexMap<String, Vec<MethodId>>, name: &str, id: MethodId) {
        reference.entry(name.to_string()).or_default().push(id);
    }

    fn replace_if_absent_reference(reference: &mut IndexMap<String, Vec<MethodId>>, name: &str, id: MethodId) {
        if let Some(ids) = reference.get_mut(name)
            && !ids.contains(&id)
        {
            *ids = vec![id];
        }
    }

    fn remove_reference(reference: &mut IndexMap<String, Vec<MethodId>>, name: &str, id: MethodId) -> bool {
        let Some(ids) = reference.get_mut(name) else {
            return false;
        };
        let Some(position) = ids.iter().position(|candidate| *candidate == id) else {
            return false;
        };
        ids.remove(position);
        if ids.is_empty() {
            reference.shift_remove(name);
        }
        true
    }

    #[test]
    fn insert_replaces_in_place_like_index_map() {
        let mut index = MethodNameIndex::new();
        let mut reference: IndexMap<String, Vec<MethodId>> = IndexMap::new();
        assert_equivalent(&index, &reference);
        for (step, name) in ["zeta", "alpha", "mid", "alpha", "beta", "zeta"].into_iter().enumerate() {
            let method = id(step as u32 + 1);
            index.insert(name, method);
            reference.insert(name.to_string(), vec![method]);
            assert_equivalent(&index, &reference);
        }
    }

    #[test]
    fn append_replace_remove_and_reinsert_match_index_map() {
        let mut index = MethodNameIndex::new();
        let mut reference: IndexMap<String, Vec<MethodId>> = IndexMap::new();
        for (step, name) in ["zeta", "alpha", "mid"].into_iter().enumerate() {
            let method = id(step as u32 + 1);
            index.insert(name, method);
            reference.insert(name.to_string(), vec![method]);
        }
        for (name, method) in [("alpha", id(4)), ("alpha", id(5)), ("zeta", id(6)), ("beta", id(7)), ("alpha", id(8))] {
            index.append_id(name, method);
            append_reference(&mut reference, name, method);
            assert_equivalent(&index, &reference);
        }
        for (name, method) in [("alpha", id(4)), ("alpha", id(8)), ("missing", id(9)), ("mid", id(3))] {
            index.replace_ids_if_absent(name, method);
            replace_if_absent_reference(&mut reference, name, method);
            assert_equivalent(&index, &reference);
        }
        for (name, method) in [("alpha", id(99)), ("missing", id(1)), ("alpha", id(5)), ("alpha", id(4)), ("beta", id(7))] {
            let expected = remove_reference(&mut reference, name, method);
            assert_eq!(index.remove_id(name, method), expected, "remove_id({name})");
            assert_equivalent(&index, &reference);
        }
        index.insert("mid", id(10));
        reference.insert("mid".to_string(), vec![id(10)]);
        assert_equivalent(&index, &reference);
        index.append_id("mid", id(11));
        append_reference(&mut reference, "mid", id(11));
        assert_equivalent(&index, &reference);
    }

    #[test]
    fn shrink_keeps_entries_and_heap_accounting_matches_buffers() {
        let mut index = MethodNameIndex::new();
        assert_eq!(index.heap_bytes(), 0);
        index.insert("constructor", id(1));
        index.insert("build", id(2));
        index.append_id("build", id(3));
        index.shrink_to_fit();
        let expected = 2 * std::mem::size_of::<MethodNameEntry>() as u64 + 3 * std::mem::size_of::<MethodId>() as u64 + "constructor".len() as u64 + "build".len() as u64;
        assert_eq!(index.heap_bytes(), expected);
        assert_eq!(index.get("build"), Some(&[id(2), id(3)][..]));
    }
}
