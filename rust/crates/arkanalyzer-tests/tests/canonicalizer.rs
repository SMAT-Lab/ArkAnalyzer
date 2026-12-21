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

use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::utils::canonicalizer::Canonicalizer;

fn signature(name: &str) -> ClassSignature {
    ClassSignature::new(name, 1, None)
}

#[test]
fn get_id_allocates_consecutive_ids_starting_at_zero() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    assert_eq!(canonicalizer.get_id(&signature("A")), 0);
    assert_eq!(canonicalizer.get_id(&signature("B")), 1);
    assert_eq!(canonicalizer.get_id(&signature("C")), 2);
}

#[test]
fn get_id_is_idempotent_for_equal_values() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    let id = canonicalizer.get_id(&signature("Same"));
    assert_eq!(canonicalizer.get_id(&signature("Same")), id);
    assert_eq!(canonicalizer.size(), 1);
}

#[test]
fn get_returns_the_registered_value() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    let id = canonicalizer.get_id(&signature("Reverse"));
    assert_eq!(canonicalizer.get(id).map(|sig| sig.class_name), Some("Reverse".to_string()));
    assert!(canonicalizer.get_ref(id).is_some());
}

#[test]
fn get_returns_none_for_out_of_bounds_ids() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    assert!(canonicalizer.get(0).is_none());
    canonicalizer.get_id(&signature("A"));
    assert!(canonicalizer.get(5).is_none());
    assert!(canonicalizer.get(usize::MAX).is_none());
}

#[test]
fn size_reports_the_number_of_registered_values() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    assert_eq!(canonicalizer.size(), 0);
    canonicalizer.get_id(&signature("A"));
    assert_eq!(canonicalizer.size(), 1);
    canonicalizer.get_id(&signature("B"));
    assert_eq!(canonicalizer.size(), 2);
}

#[test]
fn get_existing_id_matches_get_id_and_never_allocates() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    assert_eq!(canonicalizer.get_existing_id(&signature("A")), -1);
    assert_eq!(canonicalizer.size(), 0);
    let id = canonicalizer.get_id(&signature("A"));
    assert_eq!(canonicalizer.get_existing_id(&signature("A")), id as i64);
    assert_eq!(canonicalizer.get_existing_id(&signature("Missing")), -1);
    assert_eq!(canonicalizer.size(), 1);
}

#[test]
fn clear_resets_the_mappings() {
    let mut canonicalizer: Canonicalizer<ClassSignature> = Canonicalizer::new();
    let id = canonicalizer.get_id(&signature("Cleared"));
    assert_eq!(canonicalizer.size(), 1);
    canonicalizer.clear();
    assert_eq!(canonicalizer.size(), 0);
    assert!(canonicalizer.get(id).is_none());
    assert_eq!(canonicalizer.get_id(&signature("Cleared")), 0);
}
