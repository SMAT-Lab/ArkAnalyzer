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

//! Replays the PTAUtils and PointerAnalysisConfig traces recorded from TypeScript.

use arkanalyzer_core::graph::pta::{ContainerFieldCache, ContextType, PointerAnalysisConfig, PtaAnalysisScale, PtaFlags, PtsCollectionType, get_built_in_api_type, is_collection_class};
use arkanalyzer_core::registry::Registry;
use serde_json::Value;

fn same_signature(left: &arkanalyzer_core::model::ark_signature::FieldSignature, right: &arkanalyzer_core::model::ark_signature::FieldSignature) -> bool {
    left.field_name == right.field_name
        && left.declaring_class_sig_id == right.declaring_class_sig_id
        && left.declaring_class_temp_sig_id == right.declaring_class_temp_sig_id
        && left.type_id == right.type_id
        && left.static_flag == right.static_flag
}

fn trace() -> Value {
    serde_json::from_str(include_str!("fixtures/pta/pts_trace.json")).expect("valid pts trace")
}

#[test]
fn builtin_classification_matches_the_recorded_trace() {
    let trace = trace();
    let case = &trace["ptaUtils"];
    for class in case["classes"].as_array().expect("classes") {
        let text = class["text"].as_str().expect("text");
        assert_eq!(is_collection_class(text), class["collection"].as_bool().expect("collection"), "{text}");
    }
    for method in case["methods"].as_array().expect("methods") {
        let text = method["text"].as_str().expect("text");
        assert_eq!(get_built_in_api_type(text).as_str(), method["type"].as_str().expect("type"), "{text}");
    }
}

#[test]
fn container_field_cache_matches_the_recorded_stability() {
    let trace = trace();
    let case = &trace["ptaUtils"];
    let mut registry = Registry::default();
    let mut cache = ContainerFieldCache::new();
    for container in case["containers"].as_array().expect("containers") {
        let name = container["name"].as_str().expect("name");
        let first = cache.get_or_create(name, &mut registry);
        let second = cache.get_or_create(name, &mut registry);
        assert_eq!(first.field_name, container["fieldName"].as_str().expect("field name"));
        assert_eq!(container["stable"].as_bool().expect("stable"), same_signature(&first, &second));
        assert!(first.is_unclear(), "the declaring class is the builtin stub");
    }
}

#[test]
fn config_matches_the_recorded_defaults_and_error() {
    let trace = trace();
    let case = &trace["ptaConfig"];
    let snapshot = &case["snapshot"];
    let directory = std::env::temp_dir().join(format!("arkanalyzer-pta-config-trace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);

    let config = PointerAnalysisConfig::new(
        snapshot["kLimit"].as_u64().expect("k limit") as usize,
        ContextType::CallSite,
        directory.clone(),
        PtaFlags {
            detect_type_diff: snapshot["detectTypeDiff"].as_bool().expect("detect type diff"),
            dot_dump: snapshot["dotDump"].as_bool().expect("dot dump"),
            debug: snapshot["debug"].as_bool().expect("debug"),
        },
        PtaAnalysisScale::WholeProgram,
        PtsCollectionType::Set,
    )
    .expect("config");

    assert_eq!(config.context_type as u8 as u64, snapshot["contextType"].as_u64().expect("context type"));
    assert_eq!(config.analysis_scale as u8 as u64, snapshot["analysisScale"].as_u64().expect("analysis scale"));
    assert_eq!(config.pts_collection_type as u8 as u64, snapshot["ptsCollectionType"].as_u64().expect("pts type"));
    assert_eq!(config.pts_collection_ctor_name(), snapshot["ctorName"].as_str().expect("ctor name"));
    assert_eq!(directory.is_dir(), snapshot["outputDirectoryExists"].as_bool().expect("directory"));

    let error = PointerAnalysisConfig::create(6, directory.clone()).expect_err("k limit 6 must fail");
    assert_eq!(error.to_string(), case["error"].as_str().expect("error message"));
    let _ = std::fs::remove_dir_all(&directory);
}
