//! The programs of a catalogue that are checks, behind one gateway.
//!
//! A check runs through [`Programs`]. [`Processes`] starts it on this computer.
//! [`MemoryPrograms`] is for a test, which says what each program does. Whoever runs a
//! command says which it means.
//!
//! A gateway says how a program ended and nothing more. What that means, and what a
//! person is told, is the same for both.
use anyhow::Result;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

mod memory;

pub use crate::process::Processes;
pub use memory::MemoryPrograms;

/// Runs the programs that are checks.
pub trait Programs: Send + Sync {
    /// Run a program to its end, or until its time is up. It is given
    /// `--workspace <folder> --config <file>`, and the file has the settings.
    ///
    /// It is an error when the settings cannot be handed over. A program that cannot
    /// be started is not an error here: that is one of the ways it can end.
    fn run(&self, order: &Order<'_>) -> Result<Ran>;

    /// Show a person who waits how many of the checks have finished.
    fn show_progress(&self, finished: usize, all: usize);

    /// Take away what was shown about the progress.
    fn clear_progress(&self);
}

/// One program to run, and what it is given.
#[derive(Debug, Clone, Copy)]
pub struct Order<'a> {
    /// The program, in full.
    pub program: &'a Path,
    /// The folder of the project that it looks at, in full.
    pub project: &'a Path,
    /// What the settings of the codebase say for it, in JSON.
    pub settings: &'a str,
    /// The folder that it runs in, in full: the root of the catalogue.
    pub catalogue: &'a Path,
    /// How long it may take.
    pub time_limit: Duration,
}

/// A program that was run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    /// How it ended.
    pub ending: Ending,
    /// The file that it was given its settings in. The program can name it in what it
    /// prints, and it says nothing to a person, because it is gone by then.
    pub settings_file: PathBuf,
}

/// The most bytes that are kept of what a program prints on standard output. A verdict
/// is far smaller.
pub const OUTPUT_KEPT: u64 = 16 * 1024 * 1024;

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// It ended by itself.
    Exited {
        /// Its exit code. `None` when a signal ended it.
        code: Option<i32>,
        /// What it printed. `None` when that was more than [`OUTPUT_KEPT`].
        output: Option<Vec<u8>>,
        /// What it printed on standard error, as text.
        errors: String,
    },
    /// It was stopped because its time was up.
    Stopped,
    /// It could not be started, and why.
    NotStarted(String),
}
