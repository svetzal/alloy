//! `assay`: runs one command on this computer. What it does is in the library.
use alloy_workbench::{
    computer::{Computer, ThisComputer},
    finish,
};
use assay::{Cli, programs::Processes};
use clap::Parser;
use std::{process::ExitCode, sync::Arc};

fn main() -> ExitCode {
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::default());
    finish(assay::run(&Cli::parse(), &computer, &Processes))
}
