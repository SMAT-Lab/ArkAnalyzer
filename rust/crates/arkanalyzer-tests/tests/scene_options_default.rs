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

use arkanalyzer_core::config::SceneOptions;

#[test]
fn scene_options_is_built_from_default_then_field_assignment() {
    let mut options = SceneOptions::default();
    assert_eq!(options.parse_threads, 0);
    options.parse_threads = 3;
    assert_eq!(options.parse_threads, 3);
    assert_eq!(options.resolved_parse_threads(), 3);
    assert!(options.resolved_parse_threads() >= 1);
}
