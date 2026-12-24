//! The command line: its commands, options and help.
use alloy_workbench::Common;
use clap::{Args, Parser, Subcommand};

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
  assay validate                      whether the catalogue you are editing can be used
  assay calibrate                     whether its checks find what their fixtures say
  assay adopt prefer-fakes --apply    decide that this codebase adopts an intent
  assay adopt --all                   see every intent for this codebase that you could adopt

Exit codes:
  0  done; for check, no adopted intent was found not held, and each check of one gave a verdict
  1  check found an adopted intent that is not held, or validate or calibrate found a problem
  2  the check of an adopted intent gave no verdict, or the command failed"
)]
pub struct Cli {
    #[command(flatten)]
    pub common: Common,
    #[command(subcommand)]
    pub command: Command,
}

/// The option of every command that writes.
#[derive(Debug, Clone, Copy, Args)]
pub struct Apply {
    /// Write the change to the .intent folder. Without it, only show the plan
    #[arg(long)]
    pub apply: bool,
}

/// The option of every command that runs checks.
#[derive(Debug, Clone, Copy, Args)]
pub struct Limit {
    /// How long one check may take before it is stopped
    #[arg(
        long,
        value_name = "SECONDS",
        default_value_t = 120,
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    pub timeout: u64,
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
  assay status --all
  assay status --json | jq '.intents[] | select(.standing == \"drifted\")'")]
    Status {
        /// List the intents for this codebase that nothing is recorded about too
        #[arg(long)]
        all: bool,
    },
    /// Show why an intent matters, how it stands here and how it is checked
    #[command(after_help = "Examples:
  assay show craftsperson/rust/prefer-fakes-at-boundaries
  assay show prefer-fakes-at-boundaries")]
    Show {
        /// The intent: its full key, or the last part when no other has it
        intent: String,
    },
    /// Record that this codebase adopts intents [writes with --apply]
    #[command(
        after_help = "To start a project on every intent for it, see the list with --all, add
--apply, and then decline the few that do not fit. When the catalogue has
grown, --all shows and adopts only what is new. When you turn down an intent that
stands for a general one, --all offers the general one.

Examples:
  assay adopt prefer-fakes-at-boundaries
  assay adopt prefer-fakes-at-boundaries --reason \"Tests must run offline.\" --apply
  assay adopt --held --apply
  assay adopt --all
  assay adopt --all --apply"
    )]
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
    /// Say whether a catalogue can be used, for people who edit one
    ///
    /// This looks at every record, at every language pack, at ecosystems.toml and
    /// at the checks that they name, and reports every problem. It runs no check
    /// and writes nothing. It needs no codebase.
    ///
    /// It reads the files on disk, committed or not. The other commands read a
    /// commit. Name a commit with --catalogue-revision to look at that instead.
    /// When no catalogue is named, and the current folder is in one, that is the
    /// one it reads.
    #[command(after_help = "Examples:
  assay validate
  assay validate --catalogue ~/guidelines
  assay validate --catalogue-revision HEAD
  assay validate --json | jq -r '.problems[] | .file' | sort -u

Exit codes:
  0  the catalogue can be used
  1  it has problems
  2  it could not be looked at, such as when there is no catalogue")]
    Validate,
    /// Say whether the checks of a catalogue find what their fixtures say
    ///
    /// This is for people who write checks. It takes each executable file directly in
    /// packs/LANGUAGE/checks, and runs it as a real run does on each arm that an
    /// expected.json in packs/LANGUAGE/fixtures names for it. It runs twice, and has to
    /// print the same both times. Each check needs an arm that it accepts and one that it
    /// refutes. It needs no codebase and writes nothing to the catalogue.
    ///
    /// Like validate, it reads the files on disk, committed or not, unless you name a
    /// commit with --catalogue-revision.
    Calibrate(CalibrateArgs),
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

Without names, the report tells in full what is not held, what nothing checks and
which checks gave no verdict. It counts the other intents, and then lists the places
that only a person can judge. Name an intent, or add --json, to see everything.

It leaves out what this codebase declined or put off, what a person said does not
apply, and what is retired: deprecated, contradicted or superseded, and not adopted
here. An intent that you name is always checked.

Exit codes:
  0  nothing that was adopted got worse
  1  an adopted intent is broken: it is not held, and it was held before or the
     last recorded check could not tell
  2  the check of an adopted intent that was held before gave no verdict, or the
     run itself failed
An adopted intent that no record shows as held is reported, and the exit code
stays 0. So a new project can adopt everything before its code holds it. What was
held before is read from the records, so record what the checks find with --apply.
A check that finds nothing wrong, and cannot show that the intent is held, gave
a verdict. The report says that nothing was found wrong, never that the intent is
held.
An intent that this codebase has not adopted never changes the exit code."
)]
pub struct CheckArgs {
    /// The intents to check: full keys, or last parts that no other intent has
    #[arg(value_name = "INTENT")]
    pub intents: Vec<String>,
    #[command(flatten)]
    pub limit: Limit,
    #[command(flatten)]
    pub apply: Apply,
}

/// What `assay calibrate` is given.
#[derive(Debug, Args)]
#[command(after_help = "Examples:
  assay calibrate
  assay calibrate --language rust
  assay calibrate rust/test-observable-behavior
  assay calibrate --json | jq '.rows[] | select(.ok | not)'

The report has only what is wrong, and a count. Add --json to see every row.

Exit codes:
  0  every check finds what its fixtures say
  1  one does not, or its fixtures do not prove it
  2  they could not be tried, such as when there is no catalogue")]
pub struct CalibrateArgs {
    /// The checks to try: the names of their files without the extension, or
    /// LANGUAGE/NAME [default: all]
    #[arg(value_name = "CHECK")]
    pub checks: Vec<String>,
    /// A language pack to try, by its folder in packs. Give it once for each
    #[arg(long = "language", value_name = "LANGUAGE")]
    pub languages: Vec<String>,
    #[command(flatten)]
    pub limit: Limit,
}

/// What `assay adopt` is given.
#[derive(Debug, Args)]
pub struct AdoptArgs {
    /// The intents: full keys, or last parts that no other intent has
    #[arg(value_name = "INTENT", required_unless_present_any = ["held", "all"])]
    pub intents: Vec<String>,
    /// Adopt every intent that a recorded check found held with no decision,
    /// without those whose status says that they should no longer guide work
    #[arg(long)]
    pub held: bool,
    /// Adopt every intent for this codebase that has no decision, whether it
    /// has a check or not. What was decided stays as it is, and one whose
    /// status says that it should no longer guide work is not taken
    #[arg(long, conflicts_with_all = ["intents", "held"])]
    pub all: bool,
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
