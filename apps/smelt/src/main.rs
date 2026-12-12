//! `smelt`: turns what a codebase decided about its engineering intents into
//! guidance that coding agents read.
//!
//! Which intents are guidance, and what there is to say about each, is decided
//! in the `alloy-graph` library. The `alloy-workbench` library finds the
//! codebase and the catalogue. This program puts the answer into words, and
//! keeps a section of `AGENTS.md` and a file in `.intent` in step with it.
mod cli;
mod commands;
mod diff;
mod files;
mod plan;
mod section;
mod words;

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    alloy_workbench::finish(commands::run(&cli::Cli::parse()))
}
