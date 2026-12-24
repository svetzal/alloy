//! What the program `assay` does: it checks whether a codebase's code holds its
//! engineering intents, and keeps the records of it in the repository's `.intent` folder.
//!
//! How an intent stands is decided in the `alloy-graph` library. The
//! `alloy-workbench` library finds the codebase and the catalogue. What is here runs
//! the checks, and puts into words what the graph library says.
//!
//! This is a library so that a test can run a command on a computer in memory. It has
//! a command line, [`Cli`], and [`run`], which runs one, with what runs the
//! [`programs`] that are checks.
mod calibration;
mod checks;
mod cli;
mod commands;
mod json;
mod lint;
mod process;
pub mod programs;
mod words;

pub use cli::Cli;
pub use commands::run;
