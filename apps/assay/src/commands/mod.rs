//! One module for each command, or for a few that do the same kind of thing.
mod check;
mod decide;
mod init;
mod resolve;
mod show;
mod specialize;
mod status;
mod validate;

use crate::cli::{Cli, Command};
use alloy_graph::domain::Decision;
use alloy_workbench::{Answer, computer::Computer};
use anyhow::Result;
use clap::CommandFactory;
use std::sync::Arc;

/// Run the command a person gave.
pub fn run(cli: &Cli, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let common = &cli.common;
    match &cli.command {
        Command::Check(args) => check::run(common, args, computer),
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
