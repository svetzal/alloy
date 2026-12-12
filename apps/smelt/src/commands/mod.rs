//! One module for each command.
mod status;
mod write;

use crate::cli::{Cli, Command};
use alloy_workbench::Answer;
use anyhow::Result;
use clap::CommandFactory;

/// Run the command a person gave.
pub fn run(cli: &Cli) -> Result<Answer> {
    match &cli.command {
        Command::Write { target, apply } => write::run(&cli.common, target, *apply),
        Command::Status { target } => status::run(&cli.common, target),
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
