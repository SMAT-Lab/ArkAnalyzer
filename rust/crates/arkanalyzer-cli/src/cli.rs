use clap::{Arg, ArgAction, ArgGroup, Command, error::ErrorKind, value_parser};

pub struct DumpOpts {
    pub project: Option<String>,
    pub config: Option<String>,
    pub format: String,
    pub output: String,
    pub infer: u32,
    pub statistics: bool,
    pub ohos_sdk_home: Option<String>,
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

fn pta_command() -> Command {
    Command::new("pta")
        .about("Run pointer analysis and report per-local points-to counts")
        .arg(Arg::new("input").required(true).num_args(1))
        .arg(Arg::new("method").long("method").short('m').num_args(1))
        .arg(Arg::new("k").long("k").num_args(1).default_value("2"))
        .arg(Arg::new("context").long("context").num_args(1).default_value("func"))
        .arg(Arg::new("output-directory").long("output-directory").num_args(1).default_value("out"))
        .arg(Arg::new("output").long("output").short('o').num_args(1).default_value("stdout"))
        .arg(Arg::new("format").long("format").short('f').num_args(1).default_value("json"))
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
        .arg(Arg::new("log").long("log").num_args(0..=1))
        .group(ArgGroup::new("input").args(["project", "config"]))
        .subcommand(cg_command())
        .subcommand(pta_command());
    let matches = command.clone().try_get_matches()?;
    if let Some(("pta", sub)) = matches.subcommand() {
        return Ok(Invocation::Pta(PtaOpts {
            input: sub.get_one::<String>("input").cloned().unwrap_or_default(),
            method: sub.get_one::<String>("method").cloned(),
            k: sub.get_one::<String>("k").cloned().unwrap_or_else(|| "2".to_string()).parse().unwrap_or(2),
            context: sub.get_one::<String>("context").cloned().unwrap_or_else(|| "func".to_string()),
            output_directory: sub.get_one::<String>("output-directory").cloned().unwrap_or_else(|| "out".to_string()),
            output: sub.get_one::<String>("output").cloned().unwrap_or_else(|| "stdout".to_string()),
            format: sub.get_one::<String>("format").cloned().unwrap_or_else(|| "json".to_string()),
            ohos_sdk_home: sub.get_one::<String>("ohos-sdk-home").cloned(),
        }));
    }
    if let Some((_, sub)) = matches.subcommand() {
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
    if matches.get_one::<String>("project").is_none() && matches.get_one::<String>("config").is_none() {
        return Err(command.error(ErrorKind::MissingRequiredArgument, "provide --project/--config, or use the cg subcommand"));
    }
    Ok(Invocation::Dump(DumpOpts {
        project: matches.get_one::<String>("project").cloned(),
        config: matches.get_one::<String>("config").cloned(),
        format: matches.get_one::<String>("format").cloned().unwrap_or_else(|| "text".to_string()),
        output: matches.get_one::<String>("output").cloned().unwrap_or_else(|| "out/rust".to_string()),
        infer: *matches.get_one::<u32>("infer").unwrap_or(&1),
        statistics: matches.get_flag("statistics"),
        ohos_sdk_home: matches.get_one::<String>("ohos-sdk-home").cloned(),
    }))
}
