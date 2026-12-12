//! The options that say which codebase and which catalogue.
use clap::Args;
use std::path::PathBuf;

/// Options every command takes.
#[derive(Debug, Args)]
pub struct Common {
    /// The codebase [default: the git repository of the current folder]
    #[arg(long, global = true, value_name = "DIR", help_heading = "Where")]
    pub repo: Option<PathBuf>,
    /// A git checkout of the catalogue of intents and their checks
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        env = "ALLOY_CATALOGUE_DIR",
        hide_env_values = true,
        help_heading = "Where"
    )]
    pub catalogue: Option<PathBuf>,
    /// The commit of the catalogue to read [default: HEAD, unless the command says otherwise]
    #[arg(
        long,
        global = true,
        value_name = "REV",
        conflicts_with = "working_files",
        help_heading = "Where"
    )]
    pub catalogue_revision: Option<String>,
    /// Read the catalogue's files as they are on disk, for people who write checks
    #[arg(long, global = true, help_heading = "Where")]
    pub working_files: bool,
    /// Print JSON on standard output
    #[arg(long, global = true)]
    pub json: bool,
}
