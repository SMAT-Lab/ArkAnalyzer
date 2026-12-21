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

//! Replays the trace recorded from the TypeScript points-to data structures.
//!
//! `rust/scripts/gen-pts-trace.mjs` records the trace from `lib/` (the built TS),
//! so these assertions compare the Rust port with the original implementation
//! rather than with hand-written expectations. Regenerate with:
//! `npm run build && node rust/scripts/gen-pts-trace.mjs`.

use arkanalyzer_core::graph::pta::{DiffPtsData, PtsBv, PtsCollection, PtsSet};
use arkanalyzer_core::utils::sparse_bit_vector::SparseBitVector;
use indexmap::IndexMap;
use serde_json::{Value, json};

fn trace() -> Value {
    serde_json::from_str(include_str!("fixtures/pta/pts_trace.json")).expect("valid pts trace")
}

fn compare_result(actual: Option<Value>, expected: &Value) {
    match actual {
        Some(actual) => assert_eq!(&actual, expected),
        None => assert!(expected.is_null(), "expected no result, got {expected}"),
    }
}

fn replay_sparse(case: &Value) {
    let element_size = case["elementSize"].as_u64().expect("elementSize") as usize;
    let mut vector = SparseBitVector::with_element_size(element_size);
    let ops = case["ops"].as_array().expect("ops");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    for (op, expected) in ops.iter().zip(snapshots) {
        let name = op[0].as_str().expect("op name");
        let result: Option<Value> = match name {
            "set" => {
                vector.set(op[1].as_u64().expect("bit") as usize);
                None
            }
            "reset" => {
                vector.reset(op[1].as_u64().expect("bit") as usize);
                None
            }
            "clear" => {
                vector.clear();
                None
            }
            "test" => Some(json!(vector.test(op[1].as_u64().expect("bit") as usize))),
            "testAndSet" => Some(json!(vector.test_and_set(op[1].as_u64().expect("bit") as usize))),
            "union" | "intersect" | "subtract" => {
                let mut other = SparseBitVector::with_element_size(element_size);
                for bit in op[1].as_array().expect("bits") {
                    other.set(bit.as_u64().expect("bit") as usize);
                }
                let changed = match name {
                    "union" => vector.union_with(&other),
                    "intersect" => vector.intersect_with(&other),
                    _ => vector.subtract_with(&other),
                };
                Some(json!(changed))
            }
            other => panic!("unknown sparse op {other}"),
        };
        compare_result(result, &expected["result"]);
        let bits: Vec<u64> = vector.iter().map(|bit| bit as u64).collect();
        let expected_bits: Vec<u64> = expected["bits"].as_array().expect("bits").iter().map(|bit| bit.as_u64().expect("bit")).collect();
        assert_eq!(bits, expected_bits, "iteration order after {name}");
        assert_eq!(vector.count() as u64, expected["count"].as_u64().expect("count"));
        match vector.find_first() {
            Some(first) => assert_eq!(first as u64, expected["first"].as_u64().expect("first")),
            None => assert!(expected["first"].is_null(), "expected no first bit"),
        }
        assert_eq!(vector.is_empty(), expected["empty"].as_bool().expect("empty"));
    }
}

fn replay_pts<C: PtsCollection>(case: &Value) {
    let mut collection = C::default();
    let ops = case["ops"].as_array().expect("ops");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    for (op, expected) in ops.iter().zip(snapshots) {
        let name = op[0].as_str().expect("op name");
        let elem = op.get(1).and_then(Value::as_i64).map(|value| value as i32);
        let result: Option<Value> = match name {
            "insert" => Some(json!(collection.insert(elem.expect("elem")))),
            "remove" => Some(json!(collection.remove(elem.expect("elem")))),
            "contains" => Some(json!(collection.contains(elem.expect("elem")))),
            "clear" => {
                collection.clear();
                None
            }
            "union" | "subtract" => {
                let mut other = C::default();
                for item in op[1].as_array().expect("elems") {
                    other.insert(item.as_i64().expect("elem") as i32);
                }
                let changed = if name == "union" { collection.union_with(&other) } else { collection.subtract(&other) };
                Some(json!(changed))
            }
            other => panic!("unknown pts op {other}"),
        };
        compare_result(result, &expected["result"]);
        let items: Vec<i32> = collection.iter_items();
        let expected_items: Vec<i32> = expected["items"].as_array().expect("items").iter().map(|item| item.as_i64().expect("elem") as i32).collect();
        assert_eq!(items, expected_items, "iteration order after {name}");
        assert_eq!(collection.count() as u64, expected["count"].as_u64().expect("count"));
        assert_eq!(collection.is_empty(), expected["empty"].as_bool().expect("empty"));
    }
}

fn serialize_map<DS: PtsCollection>(map: &IndexMap<i32, DS>) -> Value {
    Value::Array(map.iter().map(|(key, value)| json!([key, value.iter_items()])).collect())
}

fn replay_diff<DS: PtsCollection>(case: &Value) {
    let mut data: DiffPtsData<i32, DS> = DiffPtsData::new();
    let ops = case["ops"].as_array().expect("ops");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    for (op, expected) in ops.iter().zip(snapshots) {
        let name = op[0].as_str().expect("op name");
        let first = op.get(1).and_then(Value::as_i64).map(|value| value as i32);
        let second = op.get(2).and_then(Value::as_i64).map(|value| value as i32);
        let result: Option<Value> = match name {
            "add" => Some(json!(data.add_pts(first.expect("node"), second.expect("elem")))),
            "resetElem" => Some(json!(data.reset_elem(first.expect("node")))),
            "unionDiff" => Some(json!(data.union_diff_pts(first.expect("node"), second.expect("node")))),
            "unionPts" => Some(json!(data.union_pts(first.expect("node"), second.expect("node")))),
            "removeElem" => Some(json!(data.remove_pts_elem(&first.expect("node"), second.expect("elem")))),
            "flush" => {
                data.flush(&first.expect("node"));
                None
            }
            "clearDiff" => {
                data.clear_diff_pts(&first.expect("node"));
                None
            }
            "clearPropa" => {
                data.clear_propa_pts(&first.expect("node"));
                None
            }
            "calculateDiff" => Some(json!(data.calculate_diff(&first.expect("node"), &second.expect("node")).iter_items())),
            other => panic!("unknown diff op {other}"),
        };
        compare_result(result, &expected["result"]);
        assert_eq!(serialize_map(data.get_all_diff_pts()), expected["diff"], "diff map after {name}");
        assert_eq!(serialize_map(data.get_all_propa_pts()), expected["propa"], "propa map after {name}");
    }
}

#[test]
fn sparse_bit_vector_matches_the_recorded_trace() {
    let trace = trace();
    let cases = trace["sparse"].as_array().expect("sparse cases");
    assert!(!cases.is_empty());
    for case in cases {
        replay_sparse(case);
    }
}

#[test]
fn pts_set_and_bit_vector_match_the_recorded_trace() {
    let trace = trace();
    let cases = trace["pts"].as_array().expect("pts cases");
    assert_eq!(cases.len(), 2);
    for case in cases {
        match case["kind"].as_str().expect("kind") {
            "PtsSet" => replay_pts::<PtsSet>(case),
            "PtsBV" => replay_pts::<PtsBv>(case),
            other => panic!("unknown pts collection {other}"),
        }
    }
}

#[test]
fn diff_pts_data_matches_the_recorded_trace() {
    let trace = trace();
    let cases = trace["diff"].as_array().expect("diff cases");
    assert_eq!(cases.len(), 2);
    for case in cases {
        match case["kind"].as_str().expect("kind") {
            "PtsSet" => replay_diff::<PtsSet>(case),
            "PtsBV" => replay_diff::<PtsBv>(case),
            other => panic!("unknown diff collection {other}"),
        }
    }
}
