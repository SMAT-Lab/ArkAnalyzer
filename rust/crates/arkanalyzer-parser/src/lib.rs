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

pub mod ast;
pub mod character_codes;
pub mod ets_flags;
pub mod factory;
pub mod for_each_child;
pub mod language_variant;
pub mod modifier_flags;
pub mod node_flags;
pub mod parser;
pub mod scanner;
pub mod scanner_tables;
pub mod script_kind;
pub mod script_target;
pub mod serialize;
pub mod syntax_kind;
pub mod text;
pub mod token_flags;
pub mod utilities;

pub use parser::{EtsOptions, ParseDiagnostic, ParseResult, parse, parse_with_full_options, parse_with_full_options_result, parse_with_options, parse_with_options_result};
