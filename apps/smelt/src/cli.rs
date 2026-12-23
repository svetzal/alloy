//! The command line: its commands, options and help.
use alloy_workbench::Common;
use clap::{Args, Parser, Subcommand};

/// The file that coding agents read, unless another is named.
pub(crate) const DEFAULT_FILE: &str = "AGENTS.md";

/// Turn what a codebase decided about its intents into guidance for its agents.
///
/// What this codebase decided is in its .intent folder, and `assay` records it.
/// What each intent asks is in a catalogue: a git checkout of shared intents.
/// Smelt writes a short section in AGENTS.md, which agents read in every
/// session, and the details in .intent/guidance.md, which they read when they
/// need them. Commit both.
#[derive(Debug, Parser)]
#[command(
    name = "smelt",
    version,
    propagate_version = true,
    after_help = "Commands marked [writes with --apply] only show their plan until you add --apply.

Examples:
  smelt write            see what would be written, and write nothing
  smelt write --apply    write it
  smelt status           is the guidance still what was decided?

Exit codes:
  0  done; for status, the guidance is up to date
  1  status found guidance that is out of date or missing
  2  the command failed; for status, it could not tell"
)]
pub struct Cli {
    #[command(flatten)]
    pub(crate) common: Common,
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Write the guidance for coding agents [writes with --apply]
    ///
    /// Smelt changes only its own section of the file, between the lines that
    /// start with `<!-- smelt:start` and `<!-- smelt:end`. With no such section
    /// it adds one at the end. With no such file it makes one. When there is
    /// nothing to say any more, it takes out what it wrote.
    #[command(after_help = "Examples:
  smelt write
  smelt write --apply
  smelt write --file CLAUDE.md --apply")]
    Write {
        #[command(flatten)]
        target: Target,
        /// Write the files. Without it, only show the plan
        #[arg(long)]
        apply: bool,
    },
    /// Show whether the guidance still matches the decisions and the catalogue
    #[command(after_help = "Nothing is written.

Examples:
  smelt status
  smelt status --json | jq '.files[] | select(.state != \"up_to_date\")'

Exit codes:
  0  the guidance is up to date
  1  the guidance is out of date or missing
  2  could not tell")]
    Status {
        #[command(flatten)]
        target: Target,
    },
    /// Print the completion script of a shell
    #[command(after_help = "Examples:
  smelt completions zsh > ~/.zfunc/_smelt
  smelt completions bash > ~/.local/share/bash-completion/completions/smelt")]
    Completions {
        /// The shell
        shell: clap_complete::Shell,
    },
}

/// Which file holds the section.
#[derive(Debug, Args)]
pub(crate) struct Target {
    /// The file that agents read, by its path from the root of the codebase
    #[arg(long, value_name = "PATH", default_value = DEFAULT_FILE)]
    pub file: String,
}
