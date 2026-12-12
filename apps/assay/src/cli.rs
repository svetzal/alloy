//! The command line: its commands, options and help.
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

/// Check whether a codebase's code holds its engineering intents.
///
/// The intents come from a catalogue: a git checkout of shared intents and the
/// checks that go with them. What this codebase decided about them, and what
/// was last found, is in its .intent folder. Assay writes that folder. Commit
/// it, and do not edit it by hand.
#[derive(Debug, Parser)]
#[command(
    name = "assay",
    version,
    propagate_version = true,
    after_help = "Commands marked [writes with --apply] only show their plan until you add --apply.

Examples:
  assay check                         see what the checks find, and write nothing
  assay check --apply                 the same, and record it in .intent
  assay status                        how each intent stands, without running anything
  assay adopt prefer-fakes --apply    decide that this codebase adopts an intent

Exit codes:
  0  done; for check, every adopted intent that was checked is held or does not apply
  1  check found an adopted intent that is not held
  2  check could not tell for an adopted intent, or the command failed"
)]
pub struct Cli {
    #[command(flatten)]
    pub common: Common,
    #[command(subcommand)]
    pub command: Command,
}

/// Options every command takes.
#[derive(Debug, Args)]
pub struct Common {
    /// The codebase [default: the git repository of the current folder]
    #[arg(long, global = true, value_name = "DIR", help_heading = "Where")]
    pub repo: Option<PathBuf>,
    /// A git checkout of the catalogue of intents and their checks
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        env = "ALLOY_CATALOGUE_DIR",
        hide_env_values = true,
        help_heading = "Where"
    )]
    pub catalogue: Option<PathBuf>,
    /// The commit of the catalogue to read [default: HEAD]
    #[arg(
        long,
        global = true,
        value_name = "REV",
        conflicts_with = "working_files",
        help_heading = "Where"
    )]
    pub catalogue_revision: Option<String>,
    /// Read the catalogue's files as they are on disk, for people who write checks
    #[arg(long, global = true, help_heading = "Where")]
    pub working_files: bool,
    /// Print JSON on standard output
    #[arg(long, global = true)]
    pub json: bool,
}

/// The option of every command that writes.
#[derive(Debug, Clone, Copy, Args)]
pub struct Apply {
    /// Write the change to the .intent folder. Without it, only show the plan
    #[arg(long)]
    pub apply: bool,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the checks and show what they found [writes with --apply]
    ///
    /// Without names, this runs every check of the catalogue for the ecosystems
    /// of this codebase. It leaves out the intents that this codebase declined
    /// or put off, and those that a person said do not apply. An intent you
    /// name is always checked.
    Check(CheckArgs),
    /// Show how each intent stands, from the records alone
    #[command(after_help = "Nothing is run and nothing is written.

Examples:
  assay status
  assay status --json | jq '.intents[] | select(.standing == \"drifted\")'")]
    Status,
    /// Show why an intent matters, how it stands here and how it is checked
    #[command(after_help = "Examples:
  assay show craftsperson/rust/prefer-fakes-at-boundaries
  assay show prefer-fakes-at-boundaries")]
    Show {
        /// The intent: its full key, or the last part when no other has it
        intent: String,
    },
    /// Record that this codebase adopts intents [writes with --apply]
    #[command(after_help = "Examples:
  assay adopt prefer-fakes-at-boundaries
  assay adopt prefer-fakes-at-boundaries --reason \"Tests must run offline.\" --apply
  assay adopt --held --apply")]
    Adopt(AdoptArgs),
    /// Record that this codebase decided against intents [writes with --apply]
    #[command(after_help = "Examples:
  assay decline use-structured-tracing --reason \"This tool is run by hand.\" --apply")]
    Decline(SetAsideArgs),
    /// Record that this codebase puts intents off for later [writes with --apply]
    #[command(after_help = "Examples:
  assay defer use-structured-tracing --reason \"After the move to one binary.\" --apply")]
    Defer(SetAsideArgs),
    /// Record this codebase's own terms for an intent it decided about [writes with --apply]
    #[command(after_help = "Examples:
  assay specialize prefer-fakes-at-boundaries --expectation \"The tests run offline.\" --apply
  assay specialize prefer-fakes-at-boundaries --path crates/pricing --path crates/tax --apply
  assay specialize prefer-fakes-at-boundaries --no-paths --apply")]
    Specialize(SpecializeArgs),
    /// Describe this codebase and start its .intent folder [writes with --apply]
    #[command(after_help = "Examples:
  assay init --name \"Rate card\" --description \"Works out what a shipment costs.\" --apply")]
    Init(InitArgs),
    /// Settle checks made before their commit existed [writes with --apply]
    #[command(
        after_help = "A check of files that were not yet committed is recorded as made \"next after\" a
commit, with a fingerprint of the files. When exactly one later commit has the
same files, this records that the check was made at that commit.

Examples:
  assay resolve
  assay resolve --apply"
    )]
    Resolve(Apply),
    /// Print the completion script of a shell
    #[command(after_help = "Examples:
  assay completions zsh > ~/.zfunc/_assay
  assay completions bash > ~/.local/share/bash-completion/completions/assay")]
    Completions {
        /// The shell
        shell: clap_complete::Shell,
    },
}

/// What `assay check` is given.
#[derive(Debug, Args)]
#[command(
    after_help = "Facts that only a person can state go in assay.toml at the root of the
codebase. Each table is given to the check of that intent:

  [check.\"craftsperson/rust/isolate-functional-core-from-effects\"]
  business_rule_pattern = \"rate|surcharge\"

Examples:
  assay check
  assay check prefer-fakes-at-boundaries
  assay check --apply
  assay check --json | jq '.intents[] | select(.group == \"adopted_not_held\")'

Exit codes:
  0  every adopted intent that was checked is held, or does not apply
  1  an adopted intent is not held
  2  an adopted intent could not be told, or the run itself failed
An intent that this codebase has not adopted never changes the exit code."
)]
pub struct CheckArgs {
    /// The intents to check: full keys, or last parts that no other intent has
    #[arg(value_name = "INTENT")]
    pub intents: Vec<String>,
    /// How long one check may take before it is stopped
    #[arg(
        long,
        value_name = "SECONDS",
        default_value_t = 120,
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    pub timeout: u64,
    #[command(flatten)]
    pub apply: Apply,
}

/// What `assay adopt` is given.
#[derive(Debug, Args)]
pub struct AdoptArgs {
    /// The intents: full keys, or last parts that no other intent has
    #[arg(value_name = "INTENT", required_unless_present = "held")]
    pub intents: Vec<String>,
    /// Adopt every intent that a recorded check found held with no decision
    #[arg(long)]
    pub held: bool,
    /// Why it matters here. Recorded as something this codebase expects
    #[arg(long, value_name = "TEXT")]
    pub reason: Option<String>,
    #[command(flatten)]
    pub apply: Apply,
}

/// What `assay decline` and `assay defer` are given.
#[derive(Debug, Args)]
pub struct SetAsideArgs {
    /// The intents: full keys, or last parts that no other intent has
    #[arg(value_name = "INTENT", required = true)]
    pub intents: Vec<String>,
    /// Why. Recorded as something this codebase expects
    #[arg(long, value_name = "TEXT")]
    pub reason: String,
    #[command(flatten)]
    pub apply: Apply,
}

/// What `assay specialize` is given.
#[derive(Debug, Args)]
pub struct SpecializeArgs {
    /// The intent: its full key, or the last part when no other has it
    pub intent: String,
    /// What this codebase expects that makes the intent matter here
    #[arg(long, value_name = "TEXT")]
    pub expectation: Option<String>,
    /// A path the intent applies to. Give it once for each path. The paths
    /// given replace those recorded
    #[arg(long = "path", value_name = "PATH")]
    pub paths: Vec<String>,
    /// Record that the intent applies to all of the codebase
    #[arg(long, conflicts_with = "paths")]
    pub no_paths: bool,
    #[command(flatten)]
    pub apply: Apply,
}

/// What `assay init` is given.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// What the codebase is called [default: the name recorded, or the folder's]
    #[arg(long, value_name = "TEXT")]
    pub name: Option<String>,
    /// What it is, in a sentence
    #[arg(long, value_name = "TEXT")]
    pub description: Option<String>,
    #[command(flatten)]
    pub apply: Apply,
}
