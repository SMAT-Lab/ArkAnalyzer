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

use arkanalyzer_core::registry::temp_signature_canonicalizer::{TEMP_LIST_BATCH, TempShare, TempSignatureCanonicalizer};

fn make_sig(name: &str) -> String {
    name.to_string()
}

#[test]
fn register_keeps_the_spare_tail_inside_one_batch() {
    let mut canonicalizer: TempSignatureCanonicalizer<u32> = TempSignatureCanonicalizer::new();
    for i in 0..3_000 {
        canonicalizer.register(i);
    }
    let (len, capacity) = canonicalizer.list_span();
    assert_eq!(len, 3_000);
    assert!(capacity >= len);
    assert!(capacity - len <= TEMP_LIST_BATCH, "spare {} exceeds one batch", capacity - len);
    assert!(capacity < len * 2, "capacity {capacity} still looks like a doubling of {len}");
}

#[derive(Clone)]
struct ShareSig(u32);

impl TempShare for ShareSig {
    fn share_hash(&self) -> u64 {
        u64::from(self.0)
    }

    fn share_eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

#[test]
fn register_shared_reuses_a_live_row() {
    let mut canonicalizer: TempSignatureCanonicalizer<ShareSig> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register_shared(&ShareSig(7));
    let second = canonicalizer.register_shared(&ShareSig(7));
    let other = canonicalizer.register_shared(&ShareSig(8));
    assert_eq!(first, second);
    assert_ne!(first, other);
    assert_eq!(canonicalizer.len(), 2);
    canonicalizer.retire(first);
    let again = canonicalizer.register_shared(&ShareSig(7));
    assert_ne!(again, first, "a retired row is not handed out again");
    assert_eq!(canonicalizer.get(again).map(|sig| sig.0), Some(7));
}

#[test]
fn register_assigns_a_new_id_per_call() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("foo"));
    let second = canonicalizer.register(make_sig("foo"));
    assert_ne!(first, second, "the temporary space indexes instances, not values");
    assert_eq!(canonicalizer.register(make_sig("bar")), 2);
}

#[test]
fn len_counts_live_slots() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    assert_eq!(canonicalizer.len(), 0);
    assert!(canonicalizer.is_empty());
    canonicalizer.register(make_sig("a"));
    canonicalizer.register(make_sig("b"));
    assert_eq!(canonicalizer.len(), 2);
    assert_eq!(canonicalizer.live_count(), 2);
    assert_eq!(canonicalizer.total_registered(), 2);
    assert_eq!(canonicalizer.retired_count(), 0);
}

#[test]
fn get_returns_the_registered_signature() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let id = canonicalizer.register(make_sig("foo"));
    assert_eq!(canonicalizer.get(id), Some("foo".to_string()));
    assert_eq!(canonicalizer.get_mut(id), Some(&mut "foo".to_string()));
    assert_eq!(canonicalizer.get(id + 100), None);
}

#[test]
fn retire_empties_the_slot_and_keeps_the_three_number_invariant() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("a"));
    let second = canonicalizer.register(make_sig("b"));
    canonicalizer.retire(first);
    assert_eq!(canonicalizer.get(first), None);
    assert_eq!(canonicalizer.get(second), Some("b".to_string()));
    assert_eq!(canonicalizer.live_count(), 1);
    assert_eq!(canonicalizer.total_registered(), 2);
    assert_eq!(canonicalizer.retired_count(), 1);
    assert_eq!(canonicalizer.total_registered(), canonicalizer.live_count() + canonicalizer.retired_count());
}

#[test]
fn retire_with_replacement_records_the_formal_id() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let id = canonicalizer.register(make_sig("a"));
    assert_eq!(canonicalizer.get_replacement(id), -1);
    canonicalizer.retire_with_replacement(id, 42);
    assert_eq!(canonicalizer.get(id), None);
    assert_eq!(canonicalizer.get_replacement(id), 42);
    assert_eq!(canonicalizer.get_replacement(id + 100), -1);
}

#[test]
fn pinning_protects_a_live_slot() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let pinned = canonicalizer.register(make_sig("pinned"));
    let free = canonicalizer.register(make_sig("free"));
    canonicalizer.pin(pinned);
    assert!(canonicalizer.is_pinned(pinned));
    assert!(!canonicalizer.is_pinned(free));
    canonicalizer.retire(pinned);
    assert!(!canonicalizer.is_pinned(pinned), "a retired slot is no longer pinned");
    assert_eq!(canonicalizer.get(pinned), None);
}

#[test]
fn clear_resets_every_slot_and_counter() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("a"));
    let second = canonicalizer.register(make_sig("b"));
    canonicalizer.retire(second);
    canonicalizer.clear();
    assert_eq!(canonicalizer.len(), 0);
    assert_eq!(canonicalizer.live_count(), 0);
    assert_eq!(canonicalizer.total_registered(), 0);
    assert_eq!(canonicalizer.retired_count(), 0);
    assert_eq!(canonicalizer.get(first), None);
    assert_eq!(canonicalizer.get_replacement(second), -1);
}

#[test]
fn retire_unreferenced_compacts_live_rows_and_preserves_issued_ids() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("a"));
    let second = canonicalizer.register(make_sig("b"));
    let third = canonicalizer.register(make_sig("c"));
    assert_eq!(canonicalizer.retire_unreferenced(|id| id != second), 1);
    assert_eq!(canonicalizer.get(first), Some("a".to_string()));
    assert_eq!(canonicalizer.get(second), None);
    assert_eq!(canonicalizer.get(third), Some("c".to_string()));
    assert_eq!(canonicalizer.live_count(), 2);
    assert_eq!(canonicalizer.total_registered(), 3);
    assert_eq!(canonicalizer.retired_count(), 1);
    assert_eq!(canonicalizer.list_span().0, 2, "the payload list no longer keeps retired rows");
    let fourth = canonicalizer.register(make_sig("d"));
    assert_eq!(fourth, 3, "retired ids are not reused");
    assert_eq!(canonicalizer.live_count(), 3);
}

#[test]
fn retire_unreferenced_keeps_replacements_and_shared_history() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let replaced = canonicalizer.register(make_sig("a"));
    let plain = canonicalizer.register(make_sig("b"));
    canonicalizer.retire_with_replacement(replaced, 42);
    assert_eq!(canonicalizer.retire_unreferenced(|_| false), 1);
    assert_eq!(canonicalizer.get_replacement(replaced), 42);
    assert_eq!(canonicalizer.get(replaced), None);
    assert_eq!(canonicalizer.get(plain), None);
    assert_eq!(canonicalizer.live_count(), 0);
    assert_eq!(canonicalizer.total_registered(), 2);
    assert_eq!(canonicalizer.retired_count(), 2);

    let mut shared: TempSignatureCanonicalizer<ShareSig> = TempSignatureCanonicalizer::new();
    let first = shared.register_shared(&ShareSig(7));
    let second = shared.register_shared(&ShareSig(8));
    assert_eq!(shared.retire_unreferenced(|_| false), 2);
    assert_eq!(shared.live_count(), 0);
    let again = shared.register_shared(&ShareSig(7));
    assert_ne!(again, first, "retired shared rows are not handed out again");
    assert_ne!(again, second);
    assert_eq!(again, 2);
}

#[test]
fn retire_unreferenced_releases_the_dense_payload_slab() {
    let mut canonicalizer: TempSignatureCanonicalizer<[u8; 64]> = TempSignatureCanonicalizer::new();
    for _ in 0..10_000 {
        canonicalizer.register([0u8; 64]);
    }
    let dense = canonicalizer.buffer_bytes();
    let removed = canonicalizer.retire_unreferenced(|id| id < 10);
    assert_eq!(removed, 9_990);
    assert_eq!(canonicalizer.live_count(), 10);
    assert_eq!(canonicalizer.list_span().0, 10);
    assert!(
        canonicalizer.buffer_bytes() < dense / 2,
        "compact storage {} should be far below dense {}",
        canonicalizer.buffer_bytes(),
        dense
    );
    for id in 0..10 {
        assert!(canonicalizer.get(id).is_some());
    }
    for id in 10..10_000 {
        assert!(canonicalizer.get(id).is_none());
    }
}
