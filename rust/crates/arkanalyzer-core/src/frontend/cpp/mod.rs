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

//! C++ frontend placeholder.
//!
//! The Clang dumper, FlatBuffers `.ast.flat` decoder and C++ model builders are
//! not implemented in the Rust engine. Until they are, [`is_ready`] is false and
//! Scene skips CXX files instead of parsing them as ArkTS.

use crate::config::files::get_file_language;
use crate::model::ark_file::language;

/// Whether this path is a C / C++ source or header.
pub fn is_cxx_path(path: &str) -> bool {
    get_file_language(path) == language::CXX
}

/// C++ model build is not available yet. Matches TS `CppFrontend` when the
/// astJsonDumper / `@arkanalyzer/cxx-ast-parser` runtime is missing: skip.
pub fn is_ready() -> bool {
    false
}

/// Why a CXX file is skipped. Callers may log this; Scene currently skips silently.
pub fn skip_reason() -> &'static str {
    "C++ frontend is not implemented in the Rust engine; skip C++ files"
}
