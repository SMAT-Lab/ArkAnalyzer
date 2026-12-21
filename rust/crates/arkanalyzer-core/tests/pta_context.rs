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

//! Replays the context trace recorded from the TypeScript context layer.
//!
//! The trace comes from `rust/scripts/gen-pts-trace.mjs` (section `context`), so
//! every assertion compares the Rust port with the original implementation.

use arkanalyzer_core::graph::pta::{
    CallSiteRef, Context, ContextCache, ContextItemManager, ContextKind, ContextSelector, EMPTY_ID, KCallSiteContextSelector, KFuncContextSelector, KObjContextSelector,
};
use serde_json::Value;

fn trace() -> Value {
    serde_json::from_str(include_str!("fixtures/pta/pts_trace.json")).expect("valid pts trace")
}

fn kind_name(kind: ContextKind) -> &'static str {
    match kind {
        ContextKind::CallSite => "CallSiteContext",
        ContextKind::Object => "ObjContext",
        ContextKind::Func => "FuncContext",
    }
}

fn assert_context(actual: &Context, expected: &Value) {
    assert_eq!(actual.to_string(), expected["str"].as_str().expect("str"));
    assert_eq!(kind_name(actual.kind()), expected["kind"].as_str().expect("kind"));
    assert_eq!(actual.length() as u64, expected["length"].as_u64().expect("length"));
    let elems: Vec<u64> = actual.elems().iter().map(|elem| *elem as u64).collect();
    let expected_elems: Vec<u64> = expected["elems"].as_array().expect("elems").iter().map(|elem| elem.as_u64().expect("elem")).collect();
    assert_eq!(elems, expected_elems);
}

#[test]
fn context_items_match_the_recorded_trace() {
    let trace = trace();
    let case = &trace["context"];
    let mut manager = ContextItemManager::new();
    for item in case["items"].as_array().expect("items") {
        let kind = item["kind"].as_str().expect("kind");
        let args = item["args"].as_array().expect("args");
        let id = match kind {
            "cs" => manager.get_or_create_call_site_item(args[0].as_u64().expect("call site") as u32, args[1].as_i64().expect("callee") as i32),
            "obj" => manager.get_or_create_object_item(args[0].as_i64().expect("node") as i32),
            "func" => manager.get_or_create_func_item(args[0].as_i64().expect("func") as i32),
            other => panic!("unknown item kind {other}"),
        };
        assert_eq!(id as u64, item["id"].as_u64().expect("id"));
        assert_eq!(manager.signature(id).as_deref(), Some(item["signature"].as_str().expect("signature")));
    }
}

#[test]
fn context_factories_match_the_recorded_trace() {
    let trace = trace();
    let case = &trace["context"];
    let mut manager = ContextItemManager::new();
    for item in case["items"].as_array().expect("items") {
        let kind = item["kind"].as_str().expect("kind");
        let args = item["args"].as_array().expect("args");
        match kind {
            "cs" => {
                manager.get_or_create_call_site_item(args[0].as_u64().expect("call site") as u32, args[1].as_i64().expect("callee") as i32);
            }
            "obj" => {
                manager.get_or_create_object_item(args[0].as_i64().expect("node") as i32);
            }
            "func" => {
                manager.get_or_create_func_item(args[0].as_i64().expect("func") as i32);
            }
            other => panic!("unknown item kind {other}"),
        }
    }
    let empty = Context::new_empty(ContextKind::CallSite);
    let first = Context::new_k_limited(&empty, 10, 2);
    let second = Context::new_k_limited(&first, 11, 2);
    let third = Context::new_k_limited(&second, 12, 2);
    let truncated = Context::k_limited(&third, 1);
    let zero = Context::new_k_limited(&Context::new(ContextKind::CallSite, vec![1, 2, 3]), 9, 0);
    let object = Context::new(ContextKind::Object, vec![4]).append(0, 42, 2, &mut manager);
    let function = Context::new(ContextKind::Func, vec![]).append(0, 7, 3, &mut manager);
    let contexts = [empty, first, second, third, truncated, zero, object, function];

    let expected = case["contexts"].as_array().expect("contexts");
    assert_eq!(contexts.len(), expected.len());
    for (actual, expected) in contexts.iter().zip(expected) {
        assert_context(actual, expected);
    }
}

#[test]
fn context_cache_matches_the_recorded_trace() {
    let trace = trace();
    let case = &trace["context"];
    let mut cache = ContextCache::new();
    let first = Context::new(ContextKind::CallSite, vec![1, 2]);
    for step in case["cacheOps"].as_array().expect("cacheOps") {
        let op = step["op"].as_str().expect("op");
        match op {
            "new" => {
                let id = cache.get_or_new_context_id(&first);
                assert_eq!(id as u64, step["id"].as_u64().expect("id"));
            }
            "same" => {
                let id = cache.get_or_new_context_id(&Context::new(ContextKind::CallSite, vec![1, 2]));
                assert_eq!(id as u64, step["id"].as_u64().expect("id"));
            }
            "lookup" => {
                let id = cache.get_context_id(&first);
                assert_eq!(id.map(|id| id as u64), step["id"].as_u64());
            }
            "update" => {
                let ok = cache.update_context(0, &Context::new(ContextKind::CallSite, vec![3]), &first);
                assert_eq!(ok, step["ok"].as_bool().expect("ok"));
            }
            "after" => {
                let id = cache.get_context_id(&Context::new(ContextKind::CallSite, vec![3]));
                assert_eq!(id.map(|id| id as u64), step["id"].as_u64());
            }
            "old" => {
                let id = cache.get_context_id(&first);
                assert_eq!(id.map(|id| id as u64), step["id"].as_u64());
            }
            "get" => {
                let text = cache.get_context(0).map(|context| context.to_string());
                assert_eq!(text.as_deref(), step["str"].as_str());
            }
            "get-missing" => {
                let text = cache.get_context(99).map(|context| context.to_string());
                assert_eq!(text.as_deref(), step["str"].as_str());
            }
            "update-missing" => {
                let ok = cache.update_context(9, &Context::new(ContextKind::CallSite, vec![9]), &Context::new(ContextKind::CallSite, vec![8]));
                assert_eq!(ok, step["ok"].as_bool().expect("ok"));
            }
            other => panic!("unknown cache op {other}"),
        }
    }
}

fn selector_for(kind: &str, k: usize) -> Box<dyn ContextSelector> {
    match kind {
        "callsite" => Box::new(KCallSiteContextSelector::new(k)),
        "obj" => Box::new(KObjContextSelector::new(k)),
        "func" => Box::new(KFuncContextSelector::new(k)),
        other => panic!("unknown selector {other}"),
    }
}

#[test]
fn selectors_match_the_recorded_trace() {
    let trace = trace();
    let case = &trace["context"];
    for selector_case in case["selectors"].as_array().expect("selectors") {
        let kind = selector_case["kind"].as_str().expect("kind");
        let k = selector_case["k"].as_u64().expect("k") as usize;
        let mut selector = selector_for(kind, k);
        for expected in selector_case["snapshots"].as_array().expect("snapshots") {
            let step = expected["step"].as_str().expect("step");
            let parts: Vec<&str> = step.split(',').collect();
            let id = match parts[0] {
                "empty" => selector.empty_context(parts[1].parse::<i32>().expect("id")),
                "select" => {
                    let caller = parts[1].parse::<i32>().expect("caller");
                    let call_site_id = parts[2].parse::<u32>().expect("call site");
                    let callee = parts[3].parse::<i32>().ok();
                    let obj = parts.get(4).filter(|value| !value.is_empty()).map(|value| value.parse::<i32>().expect("obj")).unwrap_or(EMPTY_ID);
                    let call_site = CallSiteRef {
                        id: call_site_id,
                        callee_func_id: callee,
                    };
                    selector.select_context(caller, call_site, obj, callee.unwrap_or(0))
                }
                other => panic!("unknown selector step {other}"),
            };
            assert_eq!(Some(id as u64), expected["id"].as_u64(), "selector {kind} step {}", expected["step"]);
            let text = selector.cache().get_context(id).map(|context| context.to_string());
            assert_eq!(text.as_deref(), expected["ctx"].as_str(), "selector {kind} step {}", expected["step"]);
        }
    }
}
