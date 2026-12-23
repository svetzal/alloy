//! `assay`: checks whether a codebase's code holds its engineering intents, and
//! keeps the records of it in the repository's `.intent` folder.
//!
//! How an intent stands is decided in the `alloy-graph` library. The
//! `alloy-workbench` library finds the codebase and the catalogue. This program
//! runs the checks, and prints what the graph library says.
mod checks;
mod cli;
mod commands;
mod json;
mod lint;
mod process;
mod words;

use alloy_workbench::computer::{Computer, ThisComputer};
use clap::Parser;
use std::{process::ExitCode, sync::Arc};

fn main() -> ExitCode {
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::default());
    alloy_workbench::finish(commands::run(&cli::Cli::parse(), &computer))
}
