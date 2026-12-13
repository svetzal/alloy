//! `alloy-desktop`: opens the window on the catalogue and the codebase that the
//! command line names.
use alloy_workbench::{Answer, Places, finish};
use clap::Parser;
use std::process::ExitCode;

/// Read a catalogue of engineering intents, and decide about them in a codebase.
///
/// The intents come from a catalogue: a git checkout of shared intents. The app
/// reads its files as they are on disk. What a codebase decided about them, and
/// what was found there, is in its .intent folder. The app writes that folder
/// when you save. Commit it, and do not edit it by hand.
#[derive(Debug, Parser)]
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
struct Cli {
    #[command(flatten)]
    places: Places,
    /// Show the catalogue alone, without a codebase
    #[arg(long, conflicts_with = "repo", help_heading = "Where")]
    no_repo: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // Nothing can be shown without a catalogue, so say so where it was started.
    let shown = cli
        .places
        .checkout()
        .map(|_| ())
        .and_then(|()| alloy_desktop::run(alloy_desktop::opener(cli.places, cli.no_repo)));
    finish(shown.map(|()| Answer::default()))
}
