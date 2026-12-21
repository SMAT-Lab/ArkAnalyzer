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

use arkanalyzer_core::base::r#type::{LiteralValue, TypeData};
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::registry::Registry;

fn reg() -> Registry {
    Registry::new()
}

#[test]
fn clear_singletons_formal_ids_and_default_temp0() {
    let mut r = reg();
    let ids = [
        r.number_type_id(),
        r.string_type_id(),
        r.boolean_type_id(),
        r.literal_type_id(LiteralValue::Bool(true)),
        r.literal_type_id(LiteralValue::Bool(false)),
    ];
    for id in ids {
        assert!(id > 0);
    }
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
    assert!(matches!(r.type_canonicalizer.get(1), Some(TypeData::Any)));
    assert!(matches!(r.type_canonicalizer.get(0), Some(TypeData::Unknown)));
}

#[test]
fn reset_use_counts_anchors_default_at_1() {
    let mut r = reg();
    r.type_canonicalizer.reset_use_counts();
    assert_eq!(r.type_canonicalizer.get_use_count(0), 1);
}

#[test]
fn get_or_create_deduplicates() {
    let mut r = reg();
    let num = r.number_type_id();
    let a = r.array_type_id(num, 1, None);
    let b = r.array_type_id(num, 1, None);
    assert_eq!(a, b);
    let before = r.type_canonicalizer.size();
    r.array_type_id(num, 1, None);
    assert_eq!(r.type_canonicalizer.size(), before);
}

#[test]
fn get_existing_id_null_for_unregistered() {
    let mut r = reg();
    let foo = r.unclear_reference_type_id("NoSuchName", None);
    assert!(foo > 0);
    let num = r.number_type_id();
    let str_id = r.string_type_id();
    let fresh = TypeData::Tuple {
        type_ids: vec![num, str_id],
        readonly_flag: None,
    };
    assert_eq!(r.type_canonicalizer.get_existing_id(&fresh, false), None);
}

#[test]
fn default_self_consistent() {
    let mut r = reg();
    assert_eq!(r.type_canonicalizer.get_or_create_id(&TypeData::Unknown, true), 0);
    assert_eq!(r.type_canonicalizer.get_existing_id(&TypeData::Unknown, true), Some(0));
    assert!(matches!(r.type_canonicalizer.get(0), Some(TypeData::Unknown)));
}

#[test]
fn get_routes_by_bit30() {
    let mut r = reg();
    let num = r.number_type_id();
    let clear_id = r.array_type_id(num, 2, None);
    assert!(clear_id > 0 && clear_id < 1073741824);
    let unclear_id = r.unclear_reference_type_id("Foo", None);
    assert!(unclear_id > 1073741824);
}

#[test]
fn equals_decides_hash_collisions() {
    let mut r = reg();
    let a = r.literal_type_id(LiteralValue::Str("1".to_string()));
    let b = r.literal_type_id(LiteralValue::Number(1.0));
    assert_ne!(a, b);
    let c = r.literal_type_id(LiteralValue::Str("1".to_string()));
    assert_eq!(c, a);
}

#[test]
fn union_member_order_independent() {
    let mut r = reg();
    let num = r.number_type_id();
    let str_id = r.string_type_id();
    let a = r.union_type_id(&[num, str_id], 0);
    let b = r.union_type_id(&[str_id, num], 0);
    assert_eq!(a, b);
}

#[test]
fn union_curr_type_participates() {
    let mut r = reg();
    let num = r.number_type_id();
    let str_id = r.string_type_id();
    let a = r.union_type_id(&[num], str_id);
    let b = r.union_type_id(&[num], num);
    assert_ne!(a, b);
}

#[test]
fn formal_entries_hold_temp_members() {
    let mut r = reg();
    let sig = ClassSignature::new("List", 1, None);
    r.class_sig_canonicalizer.get_or_create_id(&sig);
    let arg_id = r.unclear_reference_type_id("T", None);
    assert!(arg_id > 1073741824);
    let list_id = r.class_type_id(&sig, Some(vec![arg_id]));
    assert!(list_id > 0 && list_id < 1073741824);
}

#[test]
fn intersection_member_order_independent() {
    let mut r = reg();
    let num = r.number_type_id();
    let str_id = r.string_type_id();
    let a = r.intersection_type_id(&[num, str_id]);
    let b = r.intersection_type_id(&[str_id, num]);
    assert_eq!(a, b);
}

#[test]
fn typeid_stable() {
    let mut r = reg();
    let num = r.number_type_id();
    let a = r.array_type_id(num, 3, None);
    assert_eq!(a, r.array_type_id(num, 3, None));
}

#[test]
fn sweep_temp_noop_before_scan() {
    let mut r = reg();
    r.unclear_reference_type_id("never-scanned", None);
    assert_eq!(r.type_canonicalizer.sweep_temp(), 0);
    assert!(r.type_canonicalizer.get(1073741825).is_some());
}

#[test]
fn sweep_temp_removes_count0_keeps_used_and_default() {
    let mut r = reg();
    let used = r.unclear_reference_type_id("used", None);
    let unused = r.unclear_reference_type_id("unused", None);
    r.type_canonicalizer.reset_use_counts();
    r.type_canonicalizer.add_use(used);
    let removed = r.type_canonicalizer.sweep_temp();
    assert_eq!(removed, 1);
    assert!(r.type_canonicalizer.get(unused).is_none());
    assert!(r.type_canonicalizer.get(used).is_some());
    assert!(matches!(r.type_canonicalizer.get(0), Some(TypeData::Unknown)));
}

#[test]
fn sweep_temp_cascades_orphan_parent_child() {
    let mut r = reg();
    let member = r.unclear_reference_type_id("member", None);
    let parent = r.union_type_id(&[member], 0);
    assert!(parent > 1073741824);
    r.type_canonicalizer.reset_use_counts();
    let removed = r.type_canonicalizer.sweep_temp();
    assert_eq!(removed, 2);
    assert!(r.type_canonicalizer.get(member).is_none());
    assert!(r.type_canonicalizer.get(parent).is_none());
}

#[test]
fn sweep_temp_keeps_shared_child_with_live_path() {
    let mut r = reg();
    let shared = r.unclear_reference_type_id("shared", None);
    let holder = r.array_type_id(shared, 1, None);
    let other_holder = r.array_type_id(shared, 2, None);
    assert_ne!(other_holder, holder);
    r.type_canonicalizer.reset_use_counts();
    r.type_canonicalizer.add_use(other_holder);
    r.type_canonicalizer.add_use(shared);
    let removed = r.type_canonicalizer.sweep_temp();
    assert_eq!(removed, 1);
    assert!(r.type_canonicalizer.get(holder).is_none());
    assert!(r.type_canonicalizer.get(shared).is_some());
    assert!(r.type_canonicalizer.get(other_holder).is_some());
}

#[test]
fn sweep_temp_idempotent_reregistration_fresh_id() {
    let mut r = reg();
    let a = r.unclear_reference_type_id("idem", None);
    r.type_canonicalizer.reset_use_counts();
    assert_eq!(r.type_canonicalizer.sweep_temp(), 1);
    assert_eq!(r.type_canonicalizer.sweep_temp(), 0);
    assert!(r.type_canonicalizer.get(a).is_none());
    let b = r.unclear_reference_type_id("idem", None);
    assert!(b > a);
    assert_ne!(b, a);
    assert!(r.type_canonicalizer.get(b).is_some());
}

#[test]
fn sweep_temp_leaves_formal_untouched() {
    let mut r = reg();
    let sig = ClassSignature::new("Keep", 1, None);
    r.class_sig_canonicalizer.get_or_create_id(&sig);
    let formal_id = r.class_type_id(&sig, None);
    assert!(formal_id > 0 && formal_id < 1073741824);
    r.type_canonicalizer.reset_use_counts();
    let removed = r.type_canonicalizer.sweep_temp();
    assert_eq!(removed, 0);
    assert!(r.type_canonicalizer.get(formal_id).is_some());
}
