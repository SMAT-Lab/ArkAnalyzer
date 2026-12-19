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

//! Measured process for `cargo xtask profile` that installs the page-returning allocator.
//!
//! macOS `libmalloc` keeps freed pages mapped, so RSS measured after a streaming dispose stays
//! at the high-water mark even when live allocations fall. This binary uses the same measured
//! runner as `perf_scene`, with per-size-class mmap slabs that are returned with `munmap` as
//! soon as their last block is freed. Only this example installs the page allocator; the
//! library never does.

use std::process::ExitCode;

#[cfg(unix)]
use arkanalyzer_measure::page_alloc::PageAllocator;

#[cfg(unix)]
#[global_allocator]
static GLOBAL: PageAllocator = PageAllocator;

fn main() -> ExitCode {
    #[cfg(unix)]
    {
        arkanalyzer_measure::perf::main("page-slab", false)
    }
    #[cfg(not(unix))]
    {
        eprintln!("perf_streaming needs a Unix platform for the page-returning allocator");
        ExitCode::FAILURE
    }
}
