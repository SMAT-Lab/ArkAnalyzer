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

#[test]
fn json5_parse_basic() {
    let text = "{\n  // comment\n  \"name\": \"default\",\n  \"count\": 42,\n  \"flag\": true,\n  \"neg\": -1,\n  \"arr\": [1, \"two\", false,],\n  \"obj\": { \"k\": \"v\", },\n}";
    let v = arkanalyzer_core::json5::parse_json5(text);
    assert_eq!(v["name"].as_str(), Some("default"));
    assert_eq!(v["count"].as_str(), Some("42"));
    assert_eq!(v["flag"].as_bool(), Some(true));
    assert_eq!(v["neg"].as_str(), Some("-1"));
    assert_eq!(v["arr"].as_array().unwrap().len(), 3);
    assert_eq!(v["arr"][1].as_str(), Some("two"));
    assert_eq!(v["arr"][2].as_bool(), Some(false));
    assert_eq!(v["obj"]["k"].as_str(), Some("v"));
}

#[test]
fn es_version_entry_map() {
    assert_eq!(arkanalyzer_core::sdk::es_version_entry("ES2017"), "lib.es2020.d.ts");
    assert_eq!(arkanalyzer_core::sdk::es_version_entry("ES2021"), "lib.es2021.d.ts");
    assert_eq!(arkanalyzer_core::sdk::es_version_entry("ES2022"), "lib.es2021.d.ts");
}
