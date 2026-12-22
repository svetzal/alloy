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

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    alloy_workbench::finish(commands::run(&cli::Cli::parse()))
}
