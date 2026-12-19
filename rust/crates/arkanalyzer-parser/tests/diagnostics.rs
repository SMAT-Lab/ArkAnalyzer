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

use arkanalyzer_parser::parse_with_full_options_result;

#[test]
fn invalid_source_exposes_diagnostics() {
    let result = parse_with_full_options_result("bad.ts", "class {", 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    assert!(!result.diagnostics.is_empty());
    assert_eq!(result.diagnostics[0].code, "E_SYNTAX");
    assert!(result.diagnostics[0].end >= result.diagnostics[0].start);
}

#[test]
fn valid_source_has_no_diagnostics() {
    let result = parse_with_full_options_result("good.ts", "class A { m(): void {} }", 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    assert!(result.diagnostics.is_empty());
}
