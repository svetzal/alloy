//! `alloy-desktop`: opens the window on this computer. What it does is in the library.
use alloy_desktop::Cli;
use alloy_workbench::{
    Answer,
    computer::{Computer, ThisComputer},
    finish,
};
use clap::Parser;
use std::{process::ExitCode, sync::Arc};

fn main() -> ExitCode {
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::default());
    let shown = alloy_desktop::run(Cli::parse(), &computer);
    finish(shown.map(|()| Answer::default()))
}
