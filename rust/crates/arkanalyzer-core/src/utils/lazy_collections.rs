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

//! Boxed-on-demand collections for cold struct fields.
//!
//! An empty [`LazyVec`] or [`LazySet`] is a single null pointer instead of an inline
//! `Vec`/`HashSet` header. Most CFG side tables and model decorators are empty after a
//! build, so keeping those headers out of the owning struct shrinks every slot.

use std::collections::HashSet;
use std::hash::Hash;
use std::ops::Deref;

#[derive(Clone, Debug)]
#[allow(clippy::box_collection)]
pub struct LazyVec<T>(Option<Box<Vec<T>>>);

impl<T> Default for LazyVec<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> LazyVec<T> {
    pub fn new() -> Self {
        Self(None)
    }
    pub fn push(&mut self, value: T) {
        self.0.get_or_insert_with(|| Box::new(Vec::new())).push(value);
    }
    pub fn pop(&mut self) -> Option<T> {
        self.0.as_deref_mut().and_then(Vec::pop)
    }
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub fn len(&self) -> usize {
        self.0.as_deref().map(Vec::len).unwrap_or(0)
    }
    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.as_slice().iter()
    }
    pub fn as_slice(&self) -> &[T] {
        self.0.as_deref().map(Vec::as_slice).unwrap_or(&[])
    }
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        match &mut self.0 {
            Some(values) => values.as_mut_slice(),
            None => &mut [],
        }
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        if let Some(values) = self.0.as_deref_mut() {
            values.retain(|value| keep(value));
        }
    }
    pub fn shrink_to_fit(&mut self) {
        if let Some(values) = self.0.as_deref_mut() {
            values.shrink_to_fit();
        }
    }
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.as_slice().to_vec()
    }
    /// Heap bytes owned by the boxed vector header and its buffer, or zero when empty.
    pub fn allocated_bytes(&self) -> u64 {
        match &self.0 {
            Some(values) => std::mem::size_of::<Vec<T>>() as u64 + values.capacity() as u64 * std::mem::size_of::<T>() as u64,
            None => 0,
        }
    }
}

impl<T> Deref for LazyVec<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T: Clone> From<Vec<T>> for LazyVec<T> {
    fn from(values: Vec<T>) -> Self {
        Self(if values.is_empty() { None } else { Some(Box::new(values)) })
    }
}

impl<T> FromIterator<T> for LazyVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let values: Vec<T> = iter.into_iter().collect();
        Self(if values.is_empty() { None } else { Some(Box::new(values)) })
    }
}

impl<T> Extend<T> for LazyVec<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.0.get_or_insert_with(|| Box::new(Vec::new())).extend(iter);
    }
}

impl<T> IntoIterator for LazyVec<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        match self.0 {
            Some(values) => (*values).into_iter(),
            None => Vec::new().into_iter(),
        }
    }
}

impl<'a, T> IntoIterator for &'a LazyVec<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut LazyVec<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

#[derive(Clone, Debug)]
#[allow(clippy::box_collection)]
pub struct LazySet<T>(Option<Box<HashSet<T>>>);

impl<T> Default for LazySet<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Hash + Eq> LazySet<T> {
    pub fn new() -> Self {
        Self(None)
    }
    pub fn insert(&mut self, value: T) -> bool {
        self.0.get_or_insert_with(|| Box::new(HashSet::new())).insert(value)
    }
    pub fn remove(&mut self, value: &T) -> bool {
        self.0.as_deref_mut().map(|set| set.remove(value)).unwrap_or(false)
    }
    pub fn contains(&self, value: &T) -> bool {
        self.0.as_deref().is_some_and(|set| set.contains(value))
    }
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub fn len(&self) -> usize {
        self.0.as_deref().map(HashSet::len).unwrap_or(0)
    }
    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.as_deref().into_iter().flat_map(HashSet::iter)
    }
    pub fn shrink_to_fit(&mut self) {
        if let Some(set) = self.0.as_deref_mut() {
            set.shrink_to_fit();
        }
    }
    /// Heap bytes owned by the boxed set header and its buckets, or zero when empty.
    pub fn allocated_bytes(&self) -> u64 {
        match &self.0 {
            Some(set) => {
                let buckets = (set.capacity() * 8).div_ceil(7).next_power_of_two();
                std::mem::size_of::<HashSet<T>>() as u64 + buckets as u64 * (std::mem::size_of::<T>() as u64 + 1)
            }
            None => 0,
        }
    }
}

impl<T: Hash + Eq> Extend<T> for LazySet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.0.get_or_insert_with(|| Box::new(HashSet::new())).extend(iter);
    }
}

impl<T: Hash + Eq> FromIterator<T> for LazySet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let set: HashSet<T> = iter.into_iter().collect();
        Self(if set.is_empty() { None } else { Some(Box::new(set)) })
    }
}
