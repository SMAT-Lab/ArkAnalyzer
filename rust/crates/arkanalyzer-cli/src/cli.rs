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

use clap::{Arg, ArgAction, ArgGroup, Command, error::ErrorKind, value_parser};

pub struct DumpOpts {
    pub project: Option<String>,
    pub config: Option<String>,
    pub format: String,
    pub output: String,
    pub infer: u32,
    pub statistics: bool,
    pub ohos_sdk_home: Option<String>,
    pub threads: Option<usize>,
}

pub struct IrOpts {
    pub input: String,
    pub format: String,
    pub output: String,
    pub infer: bool,
    pub statistics: bool,
    pub ohos_sdk_home: Option<String>,
    pub threads: Option<usize>,
}

pub struct PtaOpts {
    pub input: String,
    pub method: Option<String>,
    pub k: usize,
    pub context: String,
    pub output_directory: String,
    pub output: String,
    pub format: String,
    pub ohos_sdk_home: Option<String>,
    pub stats: bool,
}

pub struct CgOpts {
    pub input: String,
    pub algorithm: String,
    pub output: String,
    pub format: String,
    pub entry: Vec<String>,
    pub reachable_from: Vec<String>,
    pub direction: String,
    pub edges: String,
    pub stats: bool,
    pub ohos_sdk_home: Option<String>,
}

pub enum Invocation {
    Dump(DumpOpts),
    Ir(IrOpts),
    Cg(CgOpts),
    Pta(PtaOpts),
}

fn value(name: &'static str) -> Arg {
    Arg::new(name).long(name).num_args(1)
}

fn cg_command() -> Command {
    Command::new("cg")
        .about("Build a call graph and export/query analysis results for a project")
        .arg(Arg::new("input").required(true).num_args(1))
        .arg(Arg::new("algorithm").long("algorithm").short('a').num_args(1).default_value("rta"))
        .arg(Arg::new("output").long("output").short('o').num_args(1).default_value("stdout"))
        .arg(Arg::new("format").long("format").short('f').num_args(1).default_value("json"))
        .arg(Arg::new("entry").long("entry").short('e').action(ArgAction::Append).num_args(1))
        .arg(Arg::new("reachable-from").long("reachable-from").short('r').action(ArgAction::Append).num_args(1))
        .arg(Arg::new("direction").long("direction").num_args(1).default_value("forward"))
        .arg(Arg::new("edges").long("edges").num_args(1).default_value("all"))
        .arg(Arg::new("stats").long("stats").num_args(0))
        .arg(value("ohos-sdk-home"))
}

fn ir_command() -> Command {
    Command::new("ir")
        .about("Export project IR-related artifacts")
        .arg(Arg::new("input").required(true).num_args(1))
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .num_args(1)
                .default_value("out")
                .help("Output directory for generated artifacts"),
        )
        .arg(Arg::new("format").long("format").short('f').num_args(1).default_value("text").help("Output format: json | text | dot"))
        .arg(value("ohos-sdk-home").help("OHOS SDK home. Fallback to env OHOS_SDK_HOME"))
        .arg(Arg::new("no-infer-types").long("no-infer-types").num_args(0).help("Skip Scene.inferTypes() for speed"))
        .arg(Arg::new("stats").long("stats").num_args(0).help("Enable stage statistics collection and output report"))
        .arg(
            Arg::new("threads")
                .long("threads")
                .num_args(1)
                .value_parser(value_parser!(usize))
                .help("Parse worker thread count (0 = auto)"),
        )
}

fn pta_command() -> Command {
    Command::new("pta")
        .about("Run pointer analysis and report per-local points-to counts")
        .arg(Arg::new("input").required(true).num_args(1))
        .arg(Arg::new("method").long("method").short('m').num_args(1))
        .arg(Arg::new("k").long("k").num_args(1).value_parser(value_parser!(usize)).default_value("2"))
        .arg(Arg::new("context").long("context").num_args(1).default_value("func"))
        .arg(Arg::new("output-directory").long("output-directory").num_args(1).default_value("out"))
        .arg(Arg::new("output").long("output").short('o').num_args(1).default_value("stdout"))
        .arg(Arg::new("format").long("format").short('f').num_args(1).default_value("json"))
        .arg(Arg::new("stats").long("stats").num_args(0))
        .arg(value("ohos-sdk-home"))
}

pub fn parse() -> Result<Invocation, clap::Error> {
    let mut command = Command::new("arkanalyzer")
        .about("ArkAnalyzer Rust CLI")
        .arg(value("project"))
        .arg(value("config"))
        .arg(value("ohos-sdk-home"))
        .arg(value("format").default_value("text"))
        .arg(value("output").default_value("out/rust"))
        .arg(value("infer").value_parser(value_parser!(u32)).default_value("1"))
        .arg(Arg::new("statistics").long("statistics").num_args(0))
        .arg(
            Arg::new("threads")
                .long("threads")
                .num_args(1)
                .value_parser(value_parser!(usize))
                .help("Parse worker thread count (0 = auto)"),
        )
        .arg(Arg::new("log").long("log").num_args(0..=1))
        .group(ArgGroup::new("input").args(["project", "config"]))
        .subcommand(ir_command())
        .subcommand(cg_command())
        .subcommand(pta_command());
    let matches = command.clone().try_get_matches()?;
    match matches.subcommand() {
        Some(("ir", sub)) => {
            return Ok(Invocation::Ir(IrOpts {
                input: sub.get_one::<String>("input").cloned().unwrap_or_default(),
                format: sub.get_one::<String>("format").cloned().unwrap_or_else(|| "text".to_string()),
                output: sub.get_one::<String>("output").cloned().unwrap_or_else(|| "out".to_string()),
                infer: !sub.get_flag("no-infer-types"),
                statistics: sub.get_flag("stats"),
                ohos_sdk_home: sub.get_one::<String>("ohos-sdk-home").cloned(),
                threads: sub.get_one::<usize>("threads").copied(),
            }));
        }
        Some(("pta", sub)) => {
            return Ok(Invocation::Pta(PtaOpts {
                input: sub.get_one::<String>("input").cloned().unwrap_or_default(),
                method: sub.get_one::<String>("method").cloned(),
                k: *sub.get_one::<usize>("k").unwrap_or(&2),
                context: sub.get_one::<String>("context").cloned().unwrap_or_else(|| "func".to_string()),
                output_directory: sub.get_one::<String>("output-directory").cloned().unwrap_or_else(|| "out".to_string()),
                output: sub.get_one::<String>("output").cloned().unwrap_or_else(|| "stdout".to_string()),
                format: sub.get_one::<String>("format").cloned().unwrap_or_else(|| "json".to_string()),
                ohos_sdk_home: sub.get_one::<String>("ohos-sdk-home").cloned(),
                stats: sub.get_flag("stats"),
            }));
        }
        Some(("cg", sub)) => {
            return Ok(Invocation::Cg(CgOpts {
                input: sub.get_one::<String>("input").cloned().unwrap_or_default(),
                algorithm: sub.get_one::<String>("algorithm").cloned().unwrap_or_else(|| "rta".to_string()),
                output: sub.get_one::<String>("output").cloned().unwrap_or_else(|| "stdout".to_string()),
                format: sub.get_one::<String>("format").cloned().unwrap_or_else(|| "json".to_string()),
                entry: sub.get_many::<String>("entry").map(|values| values.cloned().collect()).unwrap_or_default(),
                reachable_from: sub.get_many::<String>("reachable-from").map(|values| values.cloned().collect()).unwrap_or_default(),
                direction: sub.get_one::<String>("direction").cloned().unwrap_or_else(|| "forward".to_string()),
                edges: sub.get_one::<String>("edges").cloned().unwrap_or_else(|| "all".to_string()),
                stats: sub.get_flag("stats"),
                ohos_sdk_home: sub.get_one::<String>("ohos-sdk-home").cloned(),
            }));
        }
        _ => {}
    }
    if matches.get_one::<String>("project").is_none() && matches.get_one::<String>("config").is_none() {
        return Err(command.error(ErrorKind::MissingRequiredArgument, "provide --project/--config, or use the ir/cg subcommand"));
    }
    Ok(Invocation::Dump(DumpOpts {
        project: matches.get_one::<String>("project").cloned(),
        config: matches.get_one::<String>("config").cloned(),
        format: matches.get_one::<String>("format").cloned().unwrap_or_else(|| "text".to_string()),
        output: matches.get_one::<String>("output").cloned().unwrap_or_else(|| "out/rust".to_string()),
        infer: *matches.get_one::<u32>("infer").unwrap_or(&1),
        statistics: matches.get_flag("statistics"),
        ohos_sdk_home: matches.get_one::<String>("ohos-sdk-home").cloned(),
        threads: matches.get_one::<usize>("threads").copied(),
    }))
}
