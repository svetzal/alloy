//! One module for each command, or for a few that do the same kind of thing.
mod calibrate;
mod check;
mod decide;
mod editing;
mod init;
mod resolve;
mod show;
mod specialize;
mod status;
mod validate;

use crate::{
    cli::{Cli, Command},
    programs::Programs,
};
use alloy_graph::domain::Decision;
use alloy_workbench::{Answer, computer::Computer};
use anyhow::Result;
use clap::CommandFactory;
use std::sync::Arc;

/// Run the command a person gave, on this computer or on one in memory.
///
/// It prints no answer. What it gives back says what to print, and the exit code. Only
/// `programs` runs a check, and shows a person how far it is.
///
/// ```
/// use alloy_workbench::computer::{Computer, MemoryComputer};
/// use assay::{Cli, programs::{Ending, MemoryPrograms}};
/// use clap::Parser;
/// use std::sync::Arc;
///
/// let memory = MemoryComputer::default();
/// memory.files.put("/work/catalogue/ecosystems.toml", "[rust]\nsignatures = [{ file = \"Cargo.toml\" }]\n");
/// memory.files.put(
///     "/work/catalogue/intents/team/rust/no-prints.toml",
///     "title = \"Print nothing\"\nevidence = [{ language = \"rust\", run = \"checks/prints.sh\" }]\n",
/// );
/// memory.files.put("/work/catalogue/checks/prints.sh", "#!/bin/sh\n");
/// memory.files.set_executable("/work/catalogue/checks/prints.sh", true);
/// memory.commit("/work/catalogue");
/// memory.files.put("/work/rates/Cargo.toml", "[package]\n");
/// memory.commit("/work/rates");
/// memory.go_to("/work/rates");
///
/// // The program gives `Processes`. These do what a test says.
/// let programs = MemoryPrograms::on(&memory);
/// programs.put("checks/prints.sh", |_| Ending::Exited {
///     code: Some(0),
///     output: Some(r#"{"applicable": true, "followed": true}"#.into()),
///     errors: String::new(),
/// });
///
/// let computer: Arc<dyn Computer> = Arc::new(memory);
/// let cli = Cli::try_parse_from(["assay", "check", "no-prints", "--catalogue", "/work/catalogue"])?;
/// let answer = assay::run(&cli, &computer, &programs)?;
/// assert_eq!(answer.code, 0);
/// assert!(answer.text.contains("team/rust/no-prints"));
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn run(cli: &Cli, computer: &Arc<dyn Computer>, programs: &dyn Programs) -> Result<Answer> {
    let common = &cli.common;
    match &cli.command {
        Command::Check(args) => check::run(common, args, computer, programs),
        Command::Status { all } => status::run(common, *all, computer),
        Command::Show { intent } => show::run(common, intent, computer),
        Command::Adopt(args) => decide::run(
            common,
            &decide::Request {
                decision: Decision::Adopted,
                intents: &args.intents,
                held: args.held,
                all: args.all,
                reason: args.reason.as_deref(),
                apply: args.apply.apply,
            },
            computer,
        ),
        Command::Decline(args) => {
            decide::run(common, &set_aside(Decision::Declined, args), computer)
        }
        Command::Defer(args) => decide::run(common, &set_aside(Decision::Deferred, args), computer),
        Command::Specialize(args) => specialize::run(common, args, computer),
        Command::Init(args) => init::run(common, args, computer),
        Command::Resolve(apply) => resolve::run(common, apply.apply, computer),
        Command::Validate => validate::run(common, computer),
        Command::Calibrate(args) => calibrate::run(common, args, computer, programs),
        Command::Completions { shell } => {
            let mut script = vec![];
            clap_complete::generate(*shell, &mut Cli::command(), "assay", &mut script);
            Ok(Answer {
                text: String::from_utf8_lossy(&script).into_owned(),
                ..Answer::default()
            })
        }
    }
}

fn set_aside(decision: Decision, args: &crate::cli::SetAsideArgs) -> decide::Request<'_> {
    decide::Request {
        decision,
        intents: &args.intents,
        held: false,
        all: false,
        reason: Some(&args.reason),
        apply: args.apply.apply,
    }
}
