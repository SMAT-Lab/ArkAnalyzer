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

//! Sparse bit vector used by the points-to data structures.
//!
//! Ported from `src/utils/SparseBitVector.ts`. Elements are kept in insertion order
//! (the TypeScript implementation relies on `Map` order for iteration), and every
//! operation reports whether it changed the vector, because the pointer analysis
//! uses those flags to drive its worklist.

use indexmap::IndexMap;
use std::fmt;

const BITWORD_SIZE: usize = 16;
const DEFAULT_SIZE: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Element {
    bits: Vec<u16>,
}

impl Element {
    fn new(element_size: usize) -> Self {
        let words = element_size.div_ceil(BITWORD_SIZE);
        Self { bits: vec![0; words] }
    }

    fn with_bits(bits: Vec<u16>) -> Self {
        Self { bits }
    }

    fn word(&self, index: usize) -> u16 {
        self.bits[index]
    }

    fn set(&mut self, bit: usize) {
        self.bits[bit / BITWORD_SIZE] |= 1u16 << (bit % BITWORD_SIZE);
    }

    fn reset(&mut self, bit: usize) {
        self.bits[bit / BITWORD_SIZE] &= !(1u16 << (bit % BITWORD_SIZE));
    }

    fn test(&self, bit: usize) -> bool {
        self.bits[bit / BITWORD_SIZE] & (1u16 << (bit % BITWORD_SIZE)) != 0
    }

    fn count(&self) -> usize {
        self.bits.iter().map(|word| word.count_ones() as usize).sum()
    }

    fn is_zero(&self) -> bool {
        self.bits.iter().all(|word| *word == 0)
    }

    fn find_first(&self) -> Option<usize> {
        for (index, word) in self.bits.iter().enumerate() {
            if *word != 0 {
                return Some(index * BITWORD_SIZE + word.trailing_zeros() as usize);
            }
        }
        None
    }

    fn find_next(&self, bit: usize) -> Option<usize> {
        let bit = bit + 1;
        let word_index = bit / BITWORD_SIZE;
        let bit_offset = bit % BITWORD_SIZE;
        let mask = u16::MAX << bit_offset;
        let word = self.bits.get(word_index).copied().unwrap_or(0) & mask;
        if word != 0 {
            return Some(word_index * BITWORD_SIZE + word.trailing_zeros() as usize);
        }
        for (offset, word) in self.bits.iter().enumerate().skip(word_index + 1) {
            if *word != 0 {
                return Some(offset * BITWORD_SIZE + word.trailing_zeros() as usize);
            }
        }
        None
    }

    fn equals(&self, other: &Self) -> bool {
        self.bits.len() == other.bits.len() && self.bits.iter().zip(other.bits.iter()).all(|(left, right)| left == right)
    }

    fn union_with(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (index, word) in self.bits.iter_mut().enumerate() {
            let previous = *word;
            *word |= other.word(index);
            if previous != *word {
                changed = true;
            }
        }
        changed
    }

    fn intersect_with(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (index, word) in self.bits.iter_mut().enumerate() {
            let previous = *word;
            *word &= other.word(index);
            if previous != *word {
                changed = true;
            }
        }
        changed
    }

    fn subtract_with(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (index, word) in self.bits.iter_mut().enumerate() {
            let previous = *word;
            *word &= !other.word(index);
            if previous != *word {
                changed = true;
            }
        }
        changed
    }
}

/// A sparse bit vector whose elements are `ELEMENT_SIZE`-bit chunks kept in insertion order.
#[derive(Clone, Debug)]
pub struct SparseBitVector {
    element_size: usize,
    elements: IndexMap<usize, Element>,
}

impl Default for SparseBitVector {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for SparseBitVector {
    fn eq(&self, other: &Self) -> bool {
        self.element_size == other.element_size && self.equals(other)
    }
}

impl Eq for SparseBitVector {}

impl SparseBitVector {
    pub fn new() -> Self {
        Self::with_element_size(DEFAULT_SIZE)
    }

    pub fn with_element_size(element_size: usize) -> Self {
        Self {
            element_size,
            elements: IndexMap::new(),
        }
    }

    pub fn element_size(&self) -> usize {
        self.element_size
    }

    pub fn set(&mut self, bit: usize) {
        let index = bit / self.element_size;
        let element = self.elements.entry(index).or_insert_with(|| Element::new(self.element_size));
        element.set(bit % self.element_size);
    }

    #[doc(alias = "setWord")]
    pub fn set_word(&mut self, index: usize, bits: Vec<u16>) {
        self.elements.insert(index, Element::with_bits(bits));
    }

    pub fn bit_word(&self, index: usize) -> Option<u16> {
        self.elements.get(&index).map(|element| element.word(0))
    }

    pub fn test(&self, bit: usize) -> bool {
        let index = bit / self.element_size;
        match self.elements.get(&index) {
            Some(element) => element.test(bit % self.element_size),
            None => false,
        }
    }

    pub fn test_and_set(&mut self, bit: usize) -> bool {
        if self.test(bit) {
            return false;
        }
        self.set(bit);
        true
    }

    pub fn reset(&mut self, bit: usize) {
        let index = bit / self.element_size;
        let Some(element) = self.elements.get_mut(&index) else {
            return;
        };
        element.reset(bit % self.element_size);
        if element.is_zero() {
            self.elements.shift_remove(&index);
        }
    }

    pub fn clear(&mut self) {
        self.elements.clear();
    }

    pub fn find_first(&self) -> Option<usize> {
        let (index, element) = self.elements.first()?;
        element.find_first().map(|bit| index * self.element_size + bit)
    }

    pub fn count(&self) -> usize {
        self.elements.values().map(|element| element.count()).sum()
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn equals(&self, other: &Self) -> bool {
        if self.element_size != other.element_size || self.elements.len() != other.elements.len() {
            return false;
        }
        for (index, element) in &self.elements {
            let Some(other_element) = other.elements.get(index) else {
                return false;
            };
            if !element.equals(other_element) {
                return false;
            }
        }
        true
    }

    pub fn union_with(&mut self, other: &Self) -> bool {
        if self.equals(other) || other.elements.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut added: Vec<(usize, Element)> = Vec::new();
        for (index, element) in &other.elements {
            let Some(existing) = self.elements.get_mut(index) else {
                added.push((*index, element.clone()));
                continue;
            };
            changed = existing.union_with(element) || changed;
        }
        if !added.is_empty() {
            for (index, element) in added {
                self.elements.insert(index, element);
            }
            changed = true;
        }
        changed
    }

    pub fn intersect_with(&mut self, other: &Self) -> bool {
        if self.equals(other) || other.elements.is_empty() {
            return false;
        }
        if self.elements.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut deleted: Vec<usize> = Vec::new();
        for (index, element) in self.elements.iter_mut() {
            let Some(other_element) = other.elements.get(index) else {
                deleted.push(*index);
                continue;
            };
            changed = element.intersect_with(other_element) || changed;
            if changed && element.is_zero() {
                deleted.push(*index);
            }
        }
        if !deleted.is_empty() {
            for index in deleted {
                self.elements.shift_remove(&index);
            }
            changed = true;
        }
        changed
    }

    pub fn subtract_with(&mut self, other: &Self) -> bool {
        if self.element_size != other.element_size || self.elements.is_empty() || other.elements.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut deleted: Vec<usize> = Vec::new();
        for (index, element) in self.elements.iter_mut() {
            let Some(other_element) = other.elements.get(index) else {
                continue;
            };
            if element.subtract_with(other_element) {
                changed = true;
            }
            if element.is_zero() {
                deleted.push(*index);
            }
        }
        if !deleted.is_empty() {
            for index in deleted {
                self.elements.shift_remove(&index);
            }
            changed = true;
        }
        changed
    }

    pub fn iter(&self) -> SparseBitVectorIter<'_> {
        SparseBitVectorIter {
            elements: self.elements.iter(),
            element_size: self.element_size,
            current: None,
            bit: None,
        }
    }
}

pub struct SparseBitVectorIter<'a> {
    elements: indexmap::map::Iter<'a, usize, Element>,
    element_size: usize,
    current: Option<(usize, &'a Element)>,
    bit: Option<usize>,
}

impl Iterator for SparseBitVectorIter<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        loop {
            let Some((index, element)) = self.current else {
                let (index, element) = self.elements.next()?;
                self.current = Some((*index, element));
                self.bit = None;
                continue;
            };
            let bit = match self.bit {
                Some(previous) => element.find_next(previous),
                None => element.find_first(),
            };
            let Some(bit) = bit else {
                self.current = None;
                self.bit = None;
                continue;
            };
            self.bit = Some(bit);
            return Some(index * self.element_size + bit);
        }
    }
}

impl fmt::Display for SparseBitVector {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bits: Vec<String> = self.iter().map(|bit| bit.to_string()).collect();
        write!(formatter, "{}", bits.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::SparseBitVector;

    fn from_bits(bits: &[usize]) -> SparseBitVector {
        let mut vector = SparseBitVector::new();
        for bit in bits {
            vector.set(*bit);
        }
        vector
    }

    fn bits_of(vector: &SparseBitVector) -> Vec<usize> {
        vector.iter().collect()
    }

    #[test]
    fn set_reset_and_test_bits() {
        let mut vector = SparseBitVector::new();
        assert!(!vector.test(3));
        assert!(vector.test_and_set(3), "the first call sets the bit");
        assert!(!vector.test_and_set(3), "the second call finds it already set");
        assert!(vector.test(3));
        vector.reset(3);
        assert!(!vector.test(3));
        assert!(vector.is_empty());
        assert_eq!(vector.count(), 0);
    }

    #[test]
    fn reset_removes_empty_elements() {
        let mut vector = SparseBitVector::new();
        vector.set(0);
        vector.set(100);
        vector.reset(0);
        assert!(!vector.is_empty());
        assert_eq!(vector.find_first(), Some(100));
        vector.reset(100);
        assert!(vector.is_empty());
        assert_eq!(vector.find_first(), None);
    }

    #[test]
    fn union_merges_insertion_order_and_reports_changes() {
        let mut left = from_bits(&[1, 2, 4, 128]);
        let right = from_bits(&[1, 3, 6, 7, 129, 270]);
        assert!(left.union_with(&right));
        assert_eq!(left.to_string(), "1,2,3,4,6,7,128,129,270");
        assert_eq!(left.count(), 9);
        assert!(!left.union_with(&right), "a repeated union changes nothing");
        assert!(left.union_with(&from_bits(&[500])));
    }

    #[test]
    fn intersect_keeps_shared_bits_and_orders_by_element() {
        let mut left = from_bits(&[1, 2, 4, 7, 32, 128, 1000, 3000]);
        let right = from_bits(&[1, 3, 6, 7, 128, 129, 270, 1000]);
        assert!(left.intersect_with(&right));
        assert_eq!(left.to_string(), "1,7,128,1000");
        assert!(!left.intersect_with(&from_bits(&[1, 7, 128, 1000])), "an unchanged intersection reports false");
        assert!(!left.intersect_with(&SparseBitVector::new()), "intersecting with an empty vector reports false");
    }

    #[test]
    fn subtract_removes_bits_and_empty_elements() {
        let mut left = from_bits(&[1, 2, 4, 128]);
        let right = from_bits(&[2, 128, 300]);
        assert!(left.subtract_with(&right));
        assert_eq!(bits_of(&left), vec![1, 4]);
        assert!(!left.subtract_with(&SparseBitVector::new()));
        let mut sized = SparseBitVector::with_element_size(32);
        sized.set(1);
        assert!(!left.subtract_with(&sized), "different element sizes report false");
    }

    #[test]
    fn equals_ignores_insertion_order_but_not_element_size() {
        let left = from_bits(&[1, 70, 200]);
        let mut right = from_bits(&[200, 70, 1]);
        assert!(left.equals(&right));
        right.reset(200);
        assert!(!left.equals(&right));
        let mut resized = SparseBitVector::with_element_size(128);
        resized.set(1);
        resized.set(70);
        resized.set(200);
        assert!(!resized.equals(&left));
        assert!(!left.equals(&resized));
    }

    // Elements iterate in insertion order, so bits are ascending inside each element,
    // not across the whole vector. The TypeScript implementation relies on Map order the same way.
    #[test]
    fn iterates_bits_in_element_insertion_order() {
        let vector = from_bits(&[64, 0, 65, 15, 16, 129]);
        assert_eq!(bits_of(&vector), vec![64, 65, 0, 15, 16, 129]);
        assert_eq!(vector.find_first(), Some(64), "find_first uses the first inserted element");
        let sorted = from_bits(&[0, 15, 16, 64, 65, 129]);
        assert_eq!(bits_of(&sorted), vec![0, 15, 16, 64, 65, 129]);
    }

    #[test]
    fn supports_word_helpers_used_by_the_port() {
        let mut vector = SparseBitVector::new();
        vector.set_word(2, vec![0b1010]);
        assert_eq!(vector.bit_word(2), Some(0b1010));
        assert!(vector.test(129));
        assert!(vector.test(131));
        assert!(!vector.test(128));
    }
}
