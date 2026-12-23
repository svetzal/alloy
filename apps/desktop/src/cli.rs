//! The command line: its options and help.
use alloy_workbench::Places;
use clap::Parser;

/// Read and edit a catalogue of engineering intents, and decide about them in a
/// codebase.
///
/// The intents come from a catalogue: a git checkout of shared intents. The app
/// reads its files as they are on disk, and changes them when you save an edit.
/// What a codebase decided about the intents, and what was found there, is in
/// its .intent folder. The app writes that folder too. Do not edit it by hand.
/// The app never commits anything. Look at the changes in git and commit them.
#[derive(Debug, Clone, Parser)]
#[command(
    name = "alloy-desktop",
    version,
    after_help = "Without --repo, the app opens the git repository of the current folder when it
has records in .intent. Otherwise it shows the catalogue alone.

Examples:
  alloy-desktop                     the codebase you are in, with the catalogue
  alloy-desktop --repo ../billing   another codebase
  alloy-desktop --no-repo           the catalogue alone"
)]
pub struct Cli {
    #[command(flatten)]
    pub places: Places,
    /// Show the catalogue alone, without a codebase
    #[arg(long, conflicts_with = "repo", help_heading = "Where")]
    pub no_repo: bool,
}
