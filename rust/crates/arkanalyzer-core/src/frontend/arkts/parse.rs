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

//! ArkTS / TS / JS parse entry: source text to AST.

use crate::config::files::extname;
use crate::frontend::arkts::builder::ark_signature_builder::DEFAULT_COMPONENTS;

const SCRIPT_KIND_TS: u32 = 3;
const SCRIPT_KIND_ETS: u32 = 8;
const LANGUAGE_VERSION: u32 = 99;

/// Parse a project ArkTS / TS / JS source with the same options Scene used
/// before the frontend module existed.
pub fn parse(path: &str, source_text: &str) -> arkanalyzer_parser::parser::ParseResult {
    parse_with_ext(path, source_text, &extname(path))
}

/// Parse using an already computed extension (`.ets` vs everything else).
pub fn parse_with_ext(path: &str, source_text: &str, ext: &str) -> arkanalyzer_parser::parser::ParseResult {
    arkanalyzer_parser::parser::parse_with_full_options_result(path, source_text, LANGUAGE_VERSION, script_kind(ext), project_ets_options(ext))
}

/// Parse and return the arena plus root, for callers that ignore diagnostics.
pub fn parse_tree(path: &str, source_text: &str, ext: &str) -> (arkanalyzer_parser::ast::Arena, arkanalyzer_parser::ast::NodeId) {
    arkanalyzer_parser::parser::parse_with_full_options(path, source_text, LANGUAGE_VERSION, script_kind(ext), project_ets_options(ext))
}

pub fn script_kind(ext: &str) -> u32 {
    if ext == ".ets" { SCRIPT_KIND_ETS } else { SCRIPT_KIND_TS }
}

fn project_ets_options(ext: &str) -> arkanalyzer_parser::parser::EtsOptions {
    if ext != ".ets" {
        return arkanalyzer_parser::parser::EtsOptions::default();
    }
    let components: Vec<String> = DEFAULT_COMPONENTS.iter().map(|s| s.to_string()).collect();
    let extend_components: Vec<(String, String)> = DEFAULT_COMPONENTS
        .iter()
        .filter(|n| !matches!(**n, "ContentSlot" | "ForEach" | "LazyForEach" | "WithTheme"))
        .map(|n| (n.to_string(), format!("{}Attribute", n)))
        .collect();
    arkanalyzer_parser::parser::EtsOptions {
        components,
        styles_type: "T".to_string(),
        extend_components,
        ..Default::default()
    }
}
