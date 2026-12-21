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

//! Measured process for `cargo xtask profile`.
//!
//! Builds a Scene in this process. It does not load the napi addon.
//! The counting allocator wraps the system allocator and covers Scene construction and
//! type inference only. After inference it prints a live object breakdown of process RSS:
//! each row is one object family, and `rss peak` is the high-water mark
//! (`resident_size_max` / `VmHWM`).

use arkanalyzer_measure::counting::CountingAllocator;
use std::process::ExitCode;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn main() -> ExitCode {
    arkanalyzer_measure::perf::main("system-counting", true)
}
