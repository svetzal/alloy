//! `assay`: checks whether a codebase's code holds its engineering intents, and
//! keeps the records of it in the repository's `.intent` folder.
//!
//! How an intent stands is decided in the `alloy-graph` library. This program
//! finds the catalogue, runs its checks, and prints what the library says.
mod catalogue;
mod checks;
mod cli;
mod commands;
mod ecosystems;
mod json;
mod names;
mod process;
mod session;
mod settings;
mod words;

use clap::Parser;
use std::{
    io::{ErrorKind, Write},
    process::ExitCode,
};

/// The exit code of a command that failed.
const FAILED: u8 = 2;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let answer = match commands::run(&cli) {
        Ok(answer) => answer,
        Err(error) => {
            eprintln!("error: {error:#}");
            return ExitCode::from(FAILED);
        }
    };
    let mut out = std::io::stdout().lock();
    match out.write_all(answer.text.as_bytes()).and_then(|()| out.flush()) {
        // A reader such as `head` can stop before the end.
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            eprintln!("error: the output cannot be written: {error}");
            return ExitCode::from(FAILED);
        }
        _ => {}
    }
    for notice in &answer.notices {
        eprintln!("{notice}");
    }
    ExitCode::from(answer.code)
}
