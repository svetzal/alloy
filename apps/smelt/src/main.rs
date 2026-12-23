//! `smelt`: runs one command on this computer. What it does is in the library.
use alloy_workbench::{
    computer::{Computer, ThisComputer},
    finish,
};
use clap::Parser;
use std::{process::ExitCode, sync::Arc};

fn main() -> ExitCode {
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::default());
    finish(smelt::run(&smelt::Cli::parse(), &computer))
}
