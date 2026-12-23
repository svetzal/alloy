//! One module for each command.
mod status;
mod write;

use crate::cli::{Cli, Command};
use alloy_workbench::{Answer, computer::Computer};
use anyhow::Result;
use clap::CommandFactory;
use std::sync::Arc;

/// Run the command a person gave, on this computer or on one in memory.
///
/// It prints nothing. The answer says what to print, and the exit code.
///
/// ```
/// use alloy_workbench::computer::{Computer, MemoryComputer};
/// use clap::Parser;
/// use smelt::Cli;
/// use std::sync::Arc;
///
/// let memory = MemoryComputer::default();
/// memory.files.put(
///     "/work/catalogue/intents/team/prefer-fakes.toml",
///     "title = \"Prefer fakes\"\nstrategy = \"Write in-memory fakes\"\n",
/// );
/// memory.commit("/work/catalogue");
/// memory.commit("/work/rates");
/// memory.go_to("/work/rates");
/// let computer: Arc<dyn Computer> = Arc::new(memory);
///
/// let cli = Cli::try_parse_from(["smelt", "status", "--catalogue", "/work/catalogue"])?;
/// let answer = smelt::run(&cli, &computer)?;
/// assert_eq!(answer.code, 0);
/// assert!(answer.text.starts_with("rates: 0 adopted intents"));
/// // Nothing is decided here yet, and the notice says what to do first.
/// assert!(answer.notices[0].contains("assay init"));
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn run(cli: &Cli, computer: &Arc<dyn Computer>) -> Result<Answer> {
    match &cli.command {
        Command::Write { target, apply } => write::run(&cli.common, target, *apply, computer),
        Command::Status { target } => status::run(&cli.common, target, computer),
        Command::Completions { shell } => {
            let mut script = vec![];
            clap_complete::generate(*shell, &mut Cli::command(), "smelt", &mut script);
            Ok(Answer {
                text: String::from_utf8_lossy(&script).into_owned(),
                ..Answer::default()
            })
        }
    }
}
