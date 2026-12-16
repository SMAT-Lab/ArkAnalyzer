//! `cargo xtask profile` measures a Rust Scene build.
//!
//! `--debug` is the default. `--release` selects the optimized build. A registered
//! repository name clones that fixture and compares duration and RSS with its baseline.

mod cli;
mod hot;
mod json;
mod measure;
mod repo;
mod report;

use std::process::ExitCode;

pub(crate) fn run(flags: &[String]) -> ExitCode {
    let root = crate::workspace::canonical_root();
    let (mode, flags) = match cli::split_mode(flags) {
        Ok(split) => split,
        Err(error) => return fail(error),
    };
    let invocation = match cli::parse_invocation(&flags) {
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
    let measured = measure::run(&scene_args, mode);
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
