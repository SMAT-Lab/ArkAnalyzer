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

//! `cargo xtask profile` measures a Rust Scene build.
//!
//! Measurements always use the optimized `perf` profile. A registered repository name
//! clones that fixture and compares duration and RSS with its baseline.

mod cli;
mod hot;
mod json;
mod measure;
mod repo;
mod report;

use std::process::ExitCode;

pub(crate) fn run(flags: &[String]) -> ExitCode {
    let root = crate::workspace::canonical_root();
    let invocation = match cli::parse_invocation(flags) {
        Ok(invocation) => invocation,
        Err(error) => return fail(error),
    };
    let mut scene_args = invocation.scene_args;
    if let Some(repo) = invocation.repo {
        match repo::ensure_fixture(&root, repo) {
            Ok(path) => scene_args.insert(0, path.to_string_lossy().to_string()),
            Err(error) => return fail(error),
        }
    }
    let measured = measure::run(&scene_args);
    if let Some(repo) = invocation.repo {
        if measured.ok {
            let Some(scene_json) = measured.scene_json.as_deref() else {
                return fail(format!("{} comparison needs the scene report", repo.name));
            };
            if let Err(error) = repo::compare(&root, repo, scene_json) {
                return fail(error);
            }
        }
    }
    crate::workspace::exit_code(measured.ok)
}

fn fail(error: impl std::fmt::Display) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
}
