//! What the program `smelt` does: it turns what a codebase decided about its
//! engineering intents into guidance that coding agents read.
//!
//! Which intents are guidance, and what there is to say about each, is decided
//! in the `alloy-graph` library. The `alloy-workbench` library finds the
//! codebase and the catalogue. What is here puts the answer into words, and
//! keeps a section of `AGENTS.md` and a file in `.intent` in step with it.
//!
//! This is a library so that a test can run a command on a computer in memory. It has
//! a command line, [`Cli`], and [`run`], which runs one.
mod cli;
mod commands;
mod diff;
mod files;
mod plan;
mod section;
mod words;

pub use cli::Cli;
pub use commands::run;
