use clap::{Arg, ArgGroup, Command, value_parser};

pub struct Opts {
    pub project: Option<String>,
    pub config: Option<String>,
    pub format: String,
    pub output: String,
    pub infer: u32,
    pub ohos_sdk_home: Option<String>,
}

fn value(name: &'static str) -> Arg {
    Arg::new(name).long(name).num_args(1)
}

pub fn parse() -> Result<Opts, clap::Error> {
    let matches = Command::new("arkanalyzer")
        .about("ArkAnalyzer Rust CLI")
        .arg(value("project"))
        .arg(value("config"))
        .arg(value("ohos-sdk-home"))
        .arg(value("format").default_value("text"))
        .arg(value("output").default_value("out/rust"))
        .arg(value("infer").value_parser(value_parser!(u32)).default_value("1"))
        .arg(Arg::new("log").long("log").num_args(0..=1))
        .group(ArgGroup::new("input").args(["project", "config"]).required(true))
        .try_get_matches()?;
    Ok(Opts {
        project: matches.get_one::<String>("project").cloned(),
        config: matches.get_one::<String>("config").cloned(),
        format: matches.get_one::<String>("format").cloned().unwrap_or_else(|| "text".to_string()),
        output: matches.get_one::<String>("output").cloned().unwrap_or_else(|| "out/rust".to_string()),
        infer: *matches.get_one::<u32>("infer").unwrap_or(&1),
        ohos_sdk_home: matches.get_one::<String>("ohos-sdk-home").cloned(),
    })
}
