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

//! Language frontends: source text to ArkIR.
//!
//! ArkTS / TS / JS files go through [`arkts`] (parse, model builders, lowering,
//! CFG). C++ files are recognized and skipped until the C++ model pipeline is
//! implemented; they are never fed to the ArkTS parser.

pub mod arkts;
pub mod cpp;

/// Which frontend owns a source path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendKind {
    ArkTs,
    Cpp,
}

/// Dispatch by the path's language. CXX extensions select [`FrontendKind::Cpp`];
/// every other recognized or unknown extension uses the ArkTS frontend, matching
/// the TS `FrontendBuilder` branch (`CXX` vs everything else).
pub fn kind_for_path(path: &str) -> FrontendKind {
    if cpp::is_cxx_path(path) { FrontendKind::Cpp } else { FrontendKind::ArkTs }
}

/// Whether Scene should parse and build this file now.
///
/// C++ is recognized and skipped: the Clang dumper and C++ model builders are
/// not in this crate yet. Skipping keeps `.cpp` / `.h` out of the ArkTS parser.
pub fn should_build_file(path: &str) -> bool {
    match kind_for_path(path) {
        FrontendKind::ArkTs => true,
        FrontendKind::Cpp => cpp::is_ready(),
    }
}
