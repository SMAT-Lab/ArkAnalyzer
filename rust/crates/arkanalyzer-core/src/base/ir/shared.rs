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

use super::model::LocalData;
use crate::model::ark_signature::MethodSignature;
use std::borrow::Borrow;
use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;
use std::hash::Hasher;
use std::ops::Deref;
use std::sync::Arc;

/// Interned view of an invoke's cached [`MethodSignature`] snapshot.
///
/// Most of the two million invokes carry an identical signature copy. `SharedMethodSignature`
/// keeps a single `Arc` per distinct content and lets callers read it through `Deref`.
/// Mutating through `DerefMut` goes through `Arc::make_mut`, so one invoke changing its
/// snapshot never alters another invoke's copy.
#[derive(Clone, Debug)]
pub struct SharedMethodSignature(Arc<MethodSignature>);

thread_local! {
    static SHARED_METHOD_SIGNATURES: std::cell::RefCell<HashMap<u64, Vec<std::sync::Weak<MethodSignature>>>> =
        std::cell::RefCell::new(HashMap::new());
}

fn shared_signature_hash(signature: &MethodSignature) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    let mut hasher = DefaultHasher::new();
    let sub = &signature.method_sub_signature;
    signature.declaring_class_sig_id.hash(&mut hasher);
    signature.declaring_class_temp_sig_id.hash(&mut hasher);
    signature.hash_code.hash(&mut hasher);
    sub.method_name.hash(&mut hasher);
    sub.return_type_id.hash(&mut hasher);
    sub.static_flag.hash(&mut hasher);
    sub.parameters.len().hash(&mut hasher);
    for parameter in &sub.parameters {
        parameter.name.hash(&mut hasher);
        parameter.type_id.hash(&mut hasher);
        parameter.optional.hash(&mut hasher);
        parameter.rest_flag.hash(&mut hasher);
        parameter.obj_elements.len().hash(&mut hasher);
        for element in &parameter.obj_elements {
            element.property_name.hash(&mut hasher);
            element.name.hash(&mut hasher);
            element.optional.hash(&mut hasher);
        }
        parameter.array_elements.len().hash(&mut hasher);
        for element in &parameter.array_elements {
            element.property_name.hash(&mut hasher);
            element.name.hash(&mut hasher);
            element.optional.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn shared_signature_eq(left: &MethodSignature, right: &MethodSignature) -> bool {
    if left.declaring_class_sig_id != right.declaring_class_sig_id || left.declaring_class_temp_sig_id != right.declaring_class_temp_sig_id || left.hash_code != right.hash_code {
        return false;
    }
    let a = &left.method_sub_signature;
    let b = &right.method_sub_signature;
    if a.method_name != b.method_name || a.return_type_id != b.return_type_id || a.static_flag != b.static_flag || a.parameters.len() != b.parameters.len() {
        return false;
    }
    a.parameters.iter().zip(b.parameters.iter()).all(|(p, q)| {
        p.name == q.name
            && p.type_id == q.type_id
            && p.optional == q.optional
            && p.rest_flag == q.rest_flag
            && p.obj_elements.len() == q.obj_elements.len()
            && p.array_elements.len() == q.array_elements.len()
            && p.obj_elements
                .iter()
                .zip(q.obj_elements.iter())
                .all(|(x, y)| x.property_name == y.property_name && x.name == y.name && x.optional == y.optional)
            && p.array_elements
                .iter()
                .zip(q.array_elements.iter())
                .all(|(x, y)| x.property_name == y.property_name && x.name == y.name && x.optional == y.optional)
    })
}

impl SharedMethodSignature {
    pub fn new(signature: MethodSignature) -> Self {
        let hash = shared_signature_hash(&signature);
        SHARED_METHOD_SIGNATURES.with(|cell| intern_signature(cell, hash, signature))
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Releases the weak interning buckets; shared snapshots already handed out keep working.
    pub fn clear_interner() {
        SHARED_METHOD_SIGNATURES.with(|cell| {
            let mut table = cell.borrow_mut();
            table.clear();
            table.shrink_to_fit();
        });
    }
}

fn intern_signature(cell: &std::cell::RefCell<HashMap<u64, Vec<std::sync::Weak<MethodSignature>>>>, hash: u64, signature: MethodSignature) -> SharedMethodSignature {
    let mut table = cell.borrow_mut();
    let bucket = table.entry(hash).or_default();
    let mut index = 0;
    while index < bucket.len() {
        let Some(existing) = bucket[index].upgrade() else {
            bucket.swap_remove(index);
            continue;
        };
        if shared_signature_eq(&existing, &signature) {
            return SharedMethodSignature(existing);
        }
        index += 1;
    }
    let shared = Arc::new(signature);
    bucket.push(Arc::downgrade(&shared));
    SharedMethodSignature(shared)
}

impl From<MethodSignature> for SharedMethodSignature {
    fn from(signature: MethodSignature) -> Self {
        Self::new(signature)
    }
}

impl std::ops::Deref for SharedMethodSignature {
    type Target = MethodSignature;

    fn deref(&self) -> &MethodSignature {
        &self.0
    }
}

impl std::ops::DerefMut for SharedMethodSignature {
    fn deref_mut(&mut self) -> &mut MethodSignature {
        Arc::make_mut(&mut self.0)
    }
}

/// 16-byte shared name. Comparisons and `as_str` match the old `String` field so
/// callers can keep using `==`, `starts_with`, and map lookups via `&str`.
#[derive(Clone, Eq)]
pub struct SharedStr(Arc<Box<str>>);

impl SharedStr {
    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Default for SharedStr {
    fn default() -> Self {
        static EMPTY: std::sync::OnceLock<SharedStr> = std::sync::OnceLock::new();
        EMPTY.get_or_init(|| SharedStr::from("")).clone()
    }
}

impl PartialEq for SharedStr {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl PartialEq<str> for SharedStr {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for SharedStr {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<String> for SharedStr {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<SharedStr> for String {
    fn eq(&self, other: &SharedStr) -> bool {
        self.as_str() == other.as_str()
    }
}

impl PartialEq<SharedStr> for &str {
    fn eq(&self, other: &SharedStr) -> bool {
        *self == other.as_str()
    }
}

impl PartialEq<SharedStr> for str {
    fn eq(&self, other: &SharedStr) -> bool {
        self == other.as_str()
    }
}

impl Hash for SharedStr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl fmt::Debug for SharedStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for SharedStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Deref for SharedStr {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for SharedStr {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for SharedStr {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for SharedStr {
    fn from(text: &str) -> Self {
        Self(Arc::new(Box::from(text)))
    }
}

impl From<String> for SharedStr {
    fn from(text: String) -> Self {
        Self(Arc::new(Box::from(text)))
    }
}

pub fn arc_str(text: &str) -> SharedStr {
    SharedStr::from(text)
}

/// Dedup table for local names, constant text, closure field names, and global names.
/// The value slot stores the `u32` id. `HashMap::get(&str)` does not allocate.
#[derive(Default)]
pub struct StringIntern {
    values: Vec<SharedStr>,
    index: HashMap<SharedStr, u32>,
}

impl StringIntern {
    pub fn intern(&mut self, text: &str) -> u32 {
        if let Some(&id) = self.index.get(text) {
            return id;
        }
        let shared = SharedStr::from(text);
        let id = self.values.len() as u32;
        self.index.insert(shared.clone(), id);
        self.values.push(shared);
        id
    }

    pub fn find(&self, text: &str) -> Option<u32> {
        self.index.get(text).copied()
    }

    pub fn get(&self, id: u32) -> &str {
        self.values.get(id as usize).map(SharedStr::as_str).unwrap_or("")
    }

    #[doc(alias = "getShared")]
    pub fn get_shared(&self, id: u32) -> SharedStr {
        self.values.get(id as usize).cloned().unwrap_or_else(|| SharedStr::from(""))
    }

    pub fn byte_len(&self) -> u64 {
        self.values.iter().map(|text| text.len() as u64).sum()
    }
}

#[inline]
pub fn local_str<'a>(strings: &'a StringIntern, local: &LocalData) -> &'a str {
    strings.get(local.name_id)
}

#[cfg(test)]
mod shared_method_signature_tests {
    use super::SharedMethodSignature;
    use crate::model::ark_signature::{MethodSignature, MethodSubSignature};

    fn signature(method_name: &str, return_type_id: u32) -> MethodSignature {
        MethodSignature::new(0, MethodSubSignature::new(method_name, Vec::new(), return_type_id, false), None)
    }

    #[test]
    fn identical_invoke_signatures_share_storage_until_written() {
        let left = SharedMethodSignature::new(signature("getTitle", 1));
        let right = SharedMethodSignature::new(signature("getTitle", 1));
        assert!(left.ptr_eq(&right));

        let mut changed = left.clone();
        changed.method_sub_signature.return_type_id = 2;
        assert_eq!(left.method_sub_signature.return_type_id, 1);
        assert_eq!(changed.method_sub_signature.return_type_id, 2);
    }

    #[test]
    fn distinct_invoke_signatures_do_not_share_storage() {
        let left = SharedMethodSignature::new(signature("getTitle", 1));
        let right = SharedMethodSignature::new(signature("getTitle", 2));
        assert!(!left.ptr_eq(&right));
    }

    #[test]
    fn clearing_the_interner_keeps_handed_out_snapshots_alive() {
        let shared = SharedMethodSignature::new(signature("getTitle", 1));
        SharedMethodSignature::clear_interner();
        assert_eq!(shared.method_sub_signature.method_name, "getTitle");
        let again = SharedMethodSignature::new(signature("getTitle", 1));
        assert_eq!(again.method_sub_signature.return_type_id, 1);
    }
}
