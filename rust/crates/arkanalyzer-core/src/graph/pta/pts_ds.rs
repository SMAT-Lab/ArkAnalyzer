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

//! Points-to data structures used by the pointer analysis.
//!
//! Ported from `src/callgraph/pointerAnalysis/PtsDS.ts`. Behavior is kept as is,
//! including the `PtsBv` quirk that `insert` and `remove` always report `true`
//! (the TypeScript version never checks whether the bit was already set), because
//! the pointer analysis worklist depends on those return values.

use indexmap::{IndexMap, IndexSet};

use crate::utils::sparse_bit_vector::SparseBitVector;

pub type PtsIdx = i32;

pub trait PtsCollection: Clone + Default {
    fn contains(&self, elem: PtsIdx) -> bool;
    fn insert(&mut self, elem: PtsIdx) -> bool;
    fn remove(&mut self, elem: PtsIdx) -> bool;
    fn union_with(&mut self, other: &Self) -> bool;
    fn subtract(&mut self, other: &Self) -> bool;
    fn clear(&mut self);
    fn count(&self) -> usize;
    fn is_empty(&self) -> bool;
    fn superset(&self, other: &Self) -> bool;
    fn intersects(&self, other: &Self) -> bool;
    fn iter_items(&self) -> Vec<PtsIdx>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PtsCollectionType {
    #[default]
    Set,
    BitVector,
}

/// A simple insertion-ordered set, mirroring the JavaScript `Set` behind `PtsSet`.
#[derive(Clone, Debug, Default)]
pub struct PtsSet {
    pts: IndexSet<PtsIdx>,
}

impl PtsSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn raw(&self) -> &IndexSet<PtsIdx> {
        &self.pts
    }
}

impl PtsCollection for PtsSet {
    fn contains(&self, elem: PtsIdx) -> bool {
        self.pts.contains(&elem)
    }

    fn insert(&mut self, elem: PtsIdx) -> bool {
        self.pts.insert(elem)
    }

    fn remove(&mut self, elem: PtsIdx) -> bool {
        self.pts.shift_remove(&elem)
    }

    fn union_with(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for elem in &other.pts {
            if self.insert(*elem) {
                changed = true;
            }
        }
        changed
    }

    fn subtract(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for elem in &other.pts {
            if self.remove(*elem) {
                changed = true;
            }
        }
        changed
    }

    fn clear(&mut self) {
        self.pts.clear();
    }

    fn count(&self) -> usize {
        self.pts.len()
    }

    fn is_empty(&self) -> bool {
        self.pts.is_empty()
    }

    fn superset(&self, other: &Self) -> bool {
        other.pts.iter().all(|elem| self.pts.contains(elem))
    }

    fn intersects(&self, other: &Self) -> bool {
        other.pts.iter().any(|elem| self.pts.contains(elem))
    }

    fn iter_items(&self) -> Vec<PtsIdx> {
        self.pts.iter().copied().collect()
    }
}

/// A points-to set backed by a sparse bit vector, mirroring `PtsBV`.
#[derive(Clone, Debug, Default)]
pub struct PtsBv {
    pts: SparseBitVector,
}

impl PtsBv {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn raw(&self) -> &SparseBitVector {
        &self.pts
    }
}

fn to_bit(elem: PtsIdx) -> usize {
    debug_assert!(elem >= 0, "points-to indices are non-negative");
    elem.max(0) as usize
}

impl PtsCollection for PtsBv {
    fn contains(&self, elem: PtsIdx) -> bool {
        self.pts.test(to_bit(elem))
    }

    fn insert(&mut self, elem: PtsIdx) -> bool {
        self.pts.set(to_bit(elem));
        true
    }

    fn remove(&mut self, elem: PtsIdx) -> bool {
        self.pts.reset(to_bit(elem));
        true
    }

    fn union_with(&mut self, other: &Self) -> bool {
        self.pts.union_with(&other.pts)
    }

    fn subtract(&mut self, other: &Self) -> bool {
        self.pts.subtract_with(&other.pts)
    }

    fn clear(&mut self) {
        self.pts.clear();
    }

    fn count(&self) -> usize {
        self.pts.count()
    }

    fn is_empty(&self) -> bool {
        self.pts.is_empty()
    }

    fn superset(&self, other: &Self) -> bool {
        other.pts.iter().all(|elem| self.pts.test(elem))
    }

    fn intersects(&self, other: &Self) -> bool {
        other.pts.iter().any(|elem| self.pts.test(elem))
    }

    fn iter_items(&self) -> Vec<PtsIdx> {
        self.pts.iter().map(|bit| bit as PtsIdx).collect()
    }
}

/// A points-to collection whose backend is chosen by `PointerAnalysisConfig`.
#[derive(Clone, Debug)]
pub enum PtsData {
    Set(PtsSet),
    BitVector(PtsBv),
}

impl Default for PtsData {
    fn default() -> Self {
        Self::Set(PtsSet::new())
    }
}

impl PartialEq for PtsData {
    fn eq(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.iter_items() == other.iter_items()
    }
}

impl PtsData {
    pub fn new(kind: PtsCollectionType) -> Self {
        match kind {
            PtsCollectionType::Set => Self::Set(PtsSet::new()),
            PtsCollectionType::BitVector => Self::BitVector(PtsBv::new()),
        }
    }

    pub fn kind(&self) -> PtsCollectionType {
        match self {
            PtsData::Set(_) => PtsCollectionType::Set,
            PtsData::BitVector(_) => PtsCollectionType::BitVector,
        }
    }

    pub fn contains(&self, elem: PtsIdx) -> bool {
        match self {
            PtsData::Set(collection) => collection.contains(elem),
            PtsData::BitVector(collection) => collection.contains(elem),
        }
    }

    pub fn insert(&mut self, elem: PtsIdx) -> bool {
        match self {
            PtsData::Set(collection) => collection.insert(elem),
            PtsData::BitVector(collection) => collection.insert(elem),
        }
    }

    pub fn remove(&mut self, elem: PtsIdx) -> bool {
        match self {
            PtsData::Set(collection) => collection.remove(elem),
            PtsData::BitVector(collection) => collection.remove(elem),
        }
    }

    pub fn union_with(&mut self, other: &Self) -> bool {
        match (self, other) {
            (PtsData::Set(left), PtsData::Set(right)) => left.union_with(right),
            (PtsData::BitVector(left), PtsData::BitVector(right)) => left.union_with(right),
            _ => false,
        }
    }

    pub fn subtract(&mut self, other: &Self) -> bool {
        match (self, other) {
            (PtsData::Set(left), PtsData::Set(right)) => left.subtract(right),
            (PtsData::BitVector(left), PtsData::BitVector(right)) => left.subtract(right),
            _ => false,
        }
    }

    pub fn clear(&mut self) {
        match self {
            PtsData::Set(collection) => collection.clear(),
            PtsData::BitVector(collection) => collection.clear(),
        }
    }

    pub fn count(&self) -> usize {
        match self {
            PtsData::Set(collection) => collection.count(),
            PtsData::BitVector(collection) => collection.count(),
        }
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        match self {
            PtsData::Set(collection) => collection.is_empty(),
            PtsData::BitVector(collection) => collection.is_empty(),
        }
    }

    pub fn superset(&self, other: &Self) -> bool {
        match (self, other) {
            (PtsData::Set(left), PtsData::Set(right)) => left.superset(right),
            (PtsData::BitVector(left), PtsData::BitVector(right)) => left.superset(right),
            _ => false,
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        match (self, other) {
            (PtsData::Set(left), PtsData::Set(right)) => left.intersects(right),
            (PtsData::BitVector(left), PtsData::BitVector(right)) => left.intersects(right),
            _ => false,
        }
    }

    pub fn iter_items(&self) -> Vec<PtsIdx> {
        match self {
            PtsData::Set(collection) => collection.iter_items(),
            PtsData::BitVector(collection) => collection.iter_items(),
        }
    }
}

impl PtsCollection for PtsData {
    fn contains(&self, elem: PtsIdx) -> bool {
        PtsData::contains(self, elem)
    }

    fn insert(&mut self, elem: PtsIdx) -> bool {
        PtsData::insert(self, elem)
    }

    fn remove(&mut self, elem: PtsIdx) -> bool {
        PtsData::remove(self, elem)
    }

    fn union_with(&mut self, other: &Self) -> bool {
        PtsData::union_with(self, other)
    }

    fn subtract(&mut self, other: &Self) -> bool {
        PtsData::subtract(self, other)
    }

    fn clear(&mut self) {
        PtsData::clear(self)
    }

    fn count(&self) -> usize {
        PtsData::count(self)
    }

    fn is_empty(&self) -> bool {
        PtsData::is_empty(self)
    }

    fn superset(&self, other: &Self) -> bool {
        PtsData::superset(self, other)
    }

    fn intersects(&self, other: &Self) -> bool {
        PtsData::intersects(self, other)
    }

    fn iter_items(&self) -> Vec<PtsIdx> {
        PtsData::iter_items(self)
    }
}

/// Diff/propa points-to storage keyed by node, mirroring `DiffPTData`.
#[derive(Clone, Debug)]
pub struct DiffPtsData<K: Eq + std::hash::Hash + Clone, DS: PtsCollection> {
    diff_pts_map: IndexMap<K, DS>,
    propa_pts_map: IndexMap<K, DS>,
}

impl<K: Eq + std::hash::Hash + Clone, DS: PtsCollection> Default for DiffPtsData<K, DS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Eq + std::hash::Hash + Clone, DS: PtsCollection> DiffPtsData<K, DS> {
    pub fn new() -> Self {
        Self {
            diff_pts_map: IndexMap::new(),
            propa_pts_map: IndexMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.diff_pts_map.clear();
        self.propa_pts_map.clear();
    }

    pub fn add_pts(&mut self, v: K, elem: PtsIdx) -> bool {
        if let Some(propa) = self.propa_pts_map.get(&v) {
            if propa.contains(elem) {
                return false;
            }
        }
        let diff = self.diff_pts_map.entry(v).or_default();
        diff.insert(elem)
    }

    pub fn reset_elem(&mut self, v: K) -> bool {
        let Some(propa) = self.propa_pts_map.get(&v) else {
            return false;
        };
        let restored = propa.clone();
        self.diff_pts_map.insert(v, restored);
        true
    }

    pub fn union_diff_pts(&mut self, dstv: K, srcv: K) -> bool {
        if dstv == srcv {
            return false;
        }
        let Some(diff) = self.diff_pts_map.get(&srcv) else {
            return false;
        };
        let source = diff.clone();
        self.union_pts_to(dstv, &source)
    }

    pub fn union_pts(&mut self, dstv: K, srcv: K) -> bool {
        if dstv == srcv {
            return false;
        }
        let mut changed = false;
        if let Some(diff) = self.diff_pts_map.get(&srcv) {
            let source = diff.clone();
            changed = self.union_pts_to(dstv.clone(), &source);
        }
        if let Some(propa) = self.propa_pts_map.get(&srcv) {
            let source = propa.clone();
            changed = self.union_pts_to(dstv, &source) || changed;
        }
        changed
    }

    pub fn union_pts_to(&mut self, dstv: K, src_ds: &DS) -> bool {
        let diff = self.diff_pts_map.entry(dstv.clone()).or_default();
        let empty = DS::default();
        let propa = self.propa_pts_map.get(&dstv).unwrap_or(&empty);
        let mut new_set = src_ds.clone();
        new_set.subtract(propa);
        diff.union_with(&new_set)
    }

    pub fn remove_pts_elem(&mut self, v: &K, elem: PtsIdx) -> bool {
        let removed_from_diff = self.diff_pts_map.get_mut(v).map(|diff| diff.remove(elem)).unwrap_or(false);
        let removed_from_propa = self.propa_pts_map.get_mut(v).map(|propa| propa.remove(elem)).unwrap_or(false);
        removed_from_diff || removed_from_propa
    }

    #[doc(alias = "getDiffPts")]
    pub fn get_diff_pts(&self, v: &K) -> Option<&DS> {
        self.diff_pts_map.get(v)
    }

    #[doc(alias = "getAllDiffPts")]
    pub fn get_all_diff_pts(&self) -> &IndexMap<K, DS> {
        &self.diff_pts_map
    }

    #[doc(alias = "getMutDiffPts")]
    pub fn get_mut_diff_pts(&mut self, v: K) -> &mut DS {
        self.diff_pts_map.entry(v).or_default()
    }

    #[doc(alias = "getPropaPts")]
    pub fn get_propa_pts(&self, v: &K) -> Option<&DS> {
        self.propa_pts_map.get(v)
    }

    #[doc(alias = "getAllPropaPts")]
    pub fn get_all_propa_pts(&self) -> &IndexMap<K, DS> {
        &self.propa_pts_map
    }

    #[doc(alias = "getPropaPtsMut")]
    pub fn get_propa_pts_mut(&mut self, v: K) -> &mut DS {
        self.propa_pts_map.entry(v).or_default()
    }

    pub fn flush(&mut self, v: &K) {
        let Some(diff) = self.diff_pts_map.get(v) else {
            return;
        };
        let mut moved = diff.clone();
        self.propa_pts_map.entry(v.clone()).or_default().union_with(&moved);
        moved.clear();
        if let Some(diff) = self.diff_pts_map.get_mut(v) {
            diff.clear();
        }
    }

    pub fn clear_pts(&mut self, v: &K) {
        if let Some(diff) = self.diff_pts_map.get_mut(v) {
            diff.clear();
        }
        if let Some(propa) = self.propa_pts_map.get_mut(v) {
            propa.clear();
        }
    }

    pub fn clear_diff_pts(&mut self, v: &K) {
        if let Some(diff) = self.diff_pts_map.get_mut(v) {
            diff.clear();
        }
    }

    pub fn clear_propa_pts(&mut self, v: &K) {
        if let Some(propa) = self.propa_pts_map.get_mut(v) {
            propa.clear();
        }
    }

    pub fn calculate_diff(&self, src: &K, dst: &K) -> DS {
        let src_diff = self.diff_pts_map.get(src).expect("calculate_diff expects points-to data for the source node");
        let mut result = src_diff.clone();
        if let Some(dst_propa) = self.propa_pts_map.get(dst) {
            result.subtract(dst_propa);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{DiffPtsData, PtsBv, PtsCollection, PtsSet};

    fn set_of(items: &[i32]) -> PtsSet {
        let mut set = PtsSet::new();
        for item in items {
            set.insert(*item);
        }
        set
    }

    #[test]
    fn set_basics_report_changes() {
        let mut set = PtsSet::new();
        assert!(set.insert(3));
        assert!(!set.insert(3));
        assert!(set.contains(3));
        assert!(set.remove(3));
        assert!(!set.remove(3));
        assert!(set.is_empty());
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn set_union_subtract_superset_and_intersect() {
        let mut left = set_of(&[1, 2]);
        let right = set_of(&[2, 3]);
        assert!(left.union_with(&right));
        assert_eq!(left.iter_items(), vec![1, 2, 3]);
        assert!(left.superset(&set_of(&[1, 3])));
        assert!(!left.superset(&set_of(&[4])));
        assert!(left.intersects(&set_of(&[3])));
        assert!(!left.intersects(&set_of(&[9])));
        assert!(left.subtract(&set_of(&[2])));
        assert_eq!(left.iter_items(), vec![1, 3]);
        left.clear();
        assert!(left.is_empty());
    }

    #[test]
    fn bit_vector_always_reports_insert_and_remove() {
        let mut vector = PtsBv::new();
        assert!(vector.insert(5));
        assert!(vector.insert(5), "the TypeScript PtsBV never checks whether the bit was set");
        assert!(vector.contains(5));
        assert_eq!(vector.count(), 1);
        assert!(vector.remove(5));
        assert!(vector.remove(5), "the TypeScript PtsBV always reports a removal");
        assert!(!vector.contains(5));
    }

    #[test]
    fn bit_vector_union_and_subtract_match_the_set_backend() {
        let mut vector = PtsBv::new();
        for item in [1, 2, 128] {
            vector.insert(item);
        }
        let mut other = PtsBv::new();
        for item in [2, 3, 129] {
            other.insert(item);
        }
        assert!(vector.union_with(&other));
        assert_eq!(vector.iter_items(), vec![1, 2, 3, 128, 129]);
        assert!(vector.superset(&other));
        assert!(vector.intersects(&other));
        assert!(vector.subtract(&other));
        assert_eq!(vector.iter_items(), vec![1, 128]);
        assert!(!vector.is_empty());
        vector.clear();
        assert!(vector.is_empty());
    }

    #[test]
    fn add_pts_skips_elements_that_already_propagated() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        assert!(data.add_pts(0, 5));
        assert!(!data.add_pts(0, 5));
        assert_eq!(data.get_diff_pts(&0).map(|set| set.iter_items()), Some(vec![5]));
        data.flush(&0);
        assert!(!data.add_pts(0, 5), "propagated elements are filtered out");
        assert!(data.add_pts(0, 6));
    }

    #[test]
    fn flush_moves_diff_into_propa_and_clears_diff() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        data.add_pts(0, 1);
        data.add_pts(0, 2);
        data.flush(&0);
        assert_eq!(data.get_diff_pts(&0).map(|set| set.count()), Some(0));
        assert_eq!(data.get_propa_pts(&0).map(|set| set.iter_items()), Some(vec![1, 2]));
    }

    #[test]
    fn reset_elem_restores_diff_from_propa() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        assert!(!data.reset_elem(0));
        data.add_pts(0, 7);
        data.flush(&0);
        assert!(data.reset_elem(0));
        assert_eq!(data.get_diff_pts(&0).map(|set| set.iter_items()), Some(vec![7]));
    }

    #[test]
    fn union_pts_respects_propagated_points() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        data.add_pts(0, 1);
        data.add_pts(0, 2);
        data.flush(&0);
        data.add_pts(0, 3);
        assert!(data.union_diff_pts(1, 0));
        assert_eq!(data.get_diff_pts(&1).map(|set| set.iter_items()), Some(vec![3]));
        assert!(data.union_pts(2, 0));
        // Insertion order follows the union order: the diff of node 0 (3) arrives first, then its propa (1, 2).
        assert_eq!(data.get_diff_pts(&2).map(|set| set.iter_items()), Some(vec![3, 1, 2]));
    }

    #[test]
    fn calculate_diff_subtracts_the_destination_points() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        for item in [1, 2, 3] {
            data.add_pts(0, item);
        }
        data.add_pts(1, 2);
        data.flush(&1);
        let diff = data.calculate_diff(&0, &1);
        assert_eq!(diff.iter_items(), vec![1, 3]);
        let unrelated = data.calculate_diff(&0, &9);
        assert_eq!(unrelated.iter_items(), vec![1, 2, 3]);
    }

    #[test]
    fn remove_and_clear_apply_to_both_maps() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        data.add_pts(0, 1);
        data.flush(&0);
        data.add_pts(0, 2);
        assert!(data.remove_pts_elem(&0, 1));
        assert!(data.remove_pts_elem(&0, 2));
        assert!(!data.remove_pts_elem(&0, 3));
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        data.add_pts(0, 1);
        data.flush(&0);
        data.add_pts(0, 2);
        data.clear_pts(&0);
        assert_eq!(data.get_diff_pts(&0).map(|set| set.count()), Some(0));
        assert_eq!(data.get_propa_pts(&0).map(|set| set.count()), Some(0));
    }

    #[test]
    fn maps_keep_insertion_order() {
        let mut data: DiffPtsData<i32, PtsSet> = DiffPtsData::new();
        data.add_pts(3, 1);
        data.add_pts(1, 2);
        data.flush(&3);
        let keys: Vec<i32> = data.get_all_propa_pts().keys().copied().collect();
        assert_eq!(keys, vec![3]);
    }
}
