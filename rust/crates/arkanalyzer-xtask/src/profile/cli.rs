//! Flags for `cargo xtask profile`: build mode, a registered repository, and measure options.

use super::repo::{self, Repo};

const DEFAULT_PROJECT: &str = "tests/resources/scene";
const DEFAULT_HOT_TOP: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BuildMode {
    Debug,
    Release,
}

impl BuildMode {
    /// Cargo profile name. Release keeps line tables so `sample` can name functions.
    pub(super) fn cargo_profile(self) -> &'static str {
        match self {
            BuildMode::Debug => "dev",
            BuildMode::Release => "perf",
        }
    }

    pub(super) fn target_dir(self) -> &'static str {
        match self {
            BuildMode::Debug => "debug",
            BuildMode::Release => "perf",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            BuildMode::Debug => "debug",
            BuildMode::Release => "release",
        }
    }
}

pub(super) struct Invocation {
    pub(super) repo: Option<&'static Repo>,
    pub(super) scene_args: Vec<String>,
}

pub(super) struct MeasureArgs {
    pub(super) project: String,
    pub(super) infer: u32,
    pub(super) retain_source: bool,
    pub(super) hot_top: usize,
    pub(super) out: Option<String>,
    pub(super) json: Option<String>,
    pub(super) build: &'static str,
}

pub(super) fn split_mode(flags: &[String]) -> Result<(BuildMode, Vec<String>), String> {
    let mut mode = None;
    let mut rest = Vec::new();
    for flag in flags {
        match flag.as_str() {
            "--debug" => set_mode(&mut mode, BuildMode::Debug)?,
            "--release" => set_mode(&mut mode, BuildMode::Release)?,
            _ => rest.push(flag.clone()),
        }
    }
    Ok((mode.unwrap_or(BuildMode::Debug), rest))
}

fn set_mode(slot: &mut Option<BuildMode>, mode: BuildMode) -> Result<(), String> {
    if slot.is_some() {
        return Err("pass only one of --debug or --release".to_string());
    }
    *slot = Some(mode);
    Ok(())
}

pub(super) fn parse_invocation(flags: &[String]) -> Result<Invocation, String> {
    let mut repo = None;
    let mut scene_args = Vec::new();
    let mut index = 0;
    let mut positionals = 0usize;
    while index < flags.len() {
        let flag = flags[index].as_str();
        if flag.starts_with("--") {
            scene_args.push(flag.to_string());
            index += 1;
            continue;
        }
        if positionals == 0 {
            if let Some(found) = repo::find(flag) {
                repo = Some(found);
                positionals += 1;
                index += 1;
                continue;
            }
        }
        scene_args.push(flag.to_string());
        positionals += 1;
        index += 1;
    }
    Ok(Invocation { repo, scene_args })
}

pub(super) fn parse_measure_args(flags: &[String], mode: BuildMode) -> Result<MeasureArgs, String> {
    let mut project = None;
    let mut infer = None;
    let mut retain_source = false;
    let mut hot_top = DEFAULT_HOT_TOP;
    let mut hot_top_set = false;
    let mut out = None;
    let mut json = None;
    let mut positionals = Vec::new();
    let mut index = 0;
    while index < flags.len() {
        let flag = flags[index].as_str();
        match flag {
            "--retain-source" => retain_source = true,
            "--project" => project = Some(take_value(flags, &mut index, flag)?),
            "--infer" => {
                let value = take_value(flags, &mut index, flag)?;
                infer = Some(value.parse::<u32>().map_err(|_| format!("invalid --infer value: {value}"))?);
            }
            "--hot-top" => {
                let value = take_value(flags, &mut index, flag)?;
                hot_top = value.parse::<usize>().map_err(|_| format!("invalid --hot-top value: {value}"))?;
                hot_top_set = true;
            }
            "--out" => out = Some(take_value(flags, &mut index, flag)?),
            "--json" => json = Some(take_value(flags, &mut index, flag)?),
            other if other.starts_with("--") => return Err(format!("unknown flag: {other}")),
            other => positionals.push(other.to_string()),
        }
        index += 1;
    }
    if project.is_some() && !positionals.is_empty() {
        return Err("pass the project either as --project or as a positional argument".to_string());
    }
    if positionals.len() > 2 {
        return Err("usage: cargo xtask profile [project] [infer_times] [--debug|--release]".to_string());
    }
    if infer.is_none() && positionals.len() == 2 {
        infer = Some(positionals[1].parse::<u32>().map_err(|_| format!("invalid infer_times: {}", positionals[1]))?);
    }
    // `sample` suspends every thread at the interval. Skip that on debug builds unless asked.
    if !hot_top_set && mode == BuildMode::Debug {
        hot_top = 0;
    }
    Ok(MeasureArgs {
        project: project.or_else(|| positionals.first().cloned()).unwrap_or_else(|| DEFAULT_PROJECT.to_string()),
        infer: infer.unwrap_or(1),
        retain_source,
        hot_top,
        out,
        json,
        build: mode.label(),
    })
}

fn take_value(flags: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    flags.get(*index).cloned().ok_or_else(|| format!("missing value for {flag}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_token_selects_the_baseline_project() {
        let (mode, flags) = split_mode(&["photos".to_string(), "--release".to_string()]).unwrap();
        assert_eq!(mode, BuildMode::Release);
        assert_eq!(flags, vec!["photos".to_string()]);
        assert!(split_mode(&["--debug".to_string(), "--release".to_string()]).is_err());

        let invocation = parse_invocation(&["photos".to_string(), "1".to_string(), "--retain-source".to_string()]).unwrap();
        assert_eq!(invocation.repo.map(|repo| repo.name), Some("photos"));
        assert_eq!(invocation.scene_args, vec!["1".to_string(), "--retain-source".to_string()]);

        let invocation = parse_invocation(&["tests/resources/scene".to_string(), "1".to_string()]).unwrap();
        assert!(invocation.repo.is_none());
        assert_eq!(invocation.scene_args, vec!["tests/resources/scene".to_string(), "1".to_string()]);
    }

    #[test]
    fn parses_defaults_and_positionals() {
        let args = parse_measure_args(&[], BuildMode::Debug).unwrap();
        assert_eq!(args.project, "tests/resources/scene");
        assert_eq!(args.infer, 1);
        assert_eq!(args.hot_top, 0);
        assert_eq!(args.build, "debug");
        assert_eq!(parse_measure_args(&["--hot-top".to_string(), "5".to_string()], BuildMode::Debug).unwrap().hot_top, 5);

        let args = parse_measure_args(&["tests/resources/viewtree".to_string(), "0".to_string()], BuildMode::Release).unwrap();
        assert_eq!(args.project, "tests/resources/viewtree");
        assert_eq!(args.infer, 0);
        assert_eq!(args.hot_top, 20);
        assert_eq!(args.build, "release");
    }

    #[test]
    fn rejects_unknown_flags_and_mixed_project_forms() {
        assert!(parse_measure_args(&["--nope".to_string()], BuildMode::Debug).is_err());
        assert!(parse_measure_args(&["--project".to_string(), "a".to_string(), "b".to_string()], BuildMode::Debug).is_err());
    }
}
