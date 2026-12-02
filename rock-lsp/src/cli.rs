use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "rock-lsp", about = "Language server for Rock")]
pub(crate) struct Args {
    /// Override or add a product artifact, as name=path.
    #[arg(long = "extern-artifact", value_parser = parse_named_path)]
    pub(crate) extern_artifacts: Vec<(String, PathBuf)>,

    /// Do not inject a dependency-provided prelude.
    #[arg(long)]
    pub(crate) no_prelude: bool,

    /// Analyze for this target triple (defaults to the host), so cfg blocks
    /// and std match that platform.
    #[arg(long, value_parser = parse_target)]
    pub(crate) target: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) extern_artifacts: Vec<(String, PathBuf)>,
    pub(crate) no_prelude: bool,
    pub(crate) target: Option<String>,
}

impl From<Args> for Settings {
    fn from(args: Args) -> Self {
        Self {
            extern_artifacts: args.extern_artifacts,
            no_prelude: args.no_prelude,
            target: args.target,
        }
    }
}

fn parse_target(value: &str) -> std::result::Result<String, String> {
    rock_lib::target::Target::parse(value).map(|target| target.triple)
}

fn parse_named_path(value: &str) -> std::result::Result<(String, PathBuf), String> {
    rock_shared::cli::parse_name_path(value).map_err(str::to_string)
}
