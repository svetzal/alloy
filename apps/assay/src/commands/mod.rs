//! One module for each command, or for a few that do the same kind of thing.
mod check;
mod decide;
mod init;
mod resolve;
mod show;
mod specialize;
mod status;

use crate::{
    cli::{Cli, Command},
    words,
};
use alloy_graph::domain::Decision;
use anyhow::Result;
use clap::CommandFactory;
use serde_json::Value;

/// What a command has to say.
#[derive(Debug, Default)]
pub struct Answer {
    /// For standard output.
    pub text: String,
    /// For the person at the terminal, on standard error.
    pub notices: Vec<String>,
    /// The exit code.
    pub code: u8,
}

impl Answer {
    /// An answer as text, or as JSON when that was asked for.
    fn new(as_json: bool, text: String, json: &Value, notices: Vec<String>) -> Self {
        Self {
            text: if as_json { format!("{json:#}\n") } else { text },
            notices,
            code: 0,
        }
    }

    /// Say that a plan was not carried out, when it was one.
    fn planned(mut self, changes: bool, applied: bool) -> Self {
        if changes && !applied {
            self.notices.push(words::PLAN_ONLY.into());
        }
        self
    }
}

/// Run the command a person gave.
pub fn run(cli: &Cli) -> Result<Answer> {
    let common = &cli.common;
    match &cli.command {
        Command::Check(args) => check::run(common, args),
        Command::Status { all } => status::run(common, *all),
        Command::Show { intent } => show::run(common, intent),
        Command::Adopt(args) => decide::run(
            common,
            &decide::Request {
                decision: Decision::Adopted,
                intents: &args.intents,
                held: args.held,
                reason: args.reason.as_deref(),
                apply: args.apply.apply,
            },
        ),
        Command::Decline(args) => decide::run(common, &set_aside(Decision::Declined, args)),
        Command::Defer(args) => decide::run(common, &set_aside(Decision::Deferred, args)),
        Command::Specialize(args) => specialize::run(common, args),
        Command::Init(args) => init::run(common, args),
        Command::Resolve(apply) => resolve::run(common, apply.apply),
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
        reason: Some(&args.reason),
        apply: args.apply.apply,
    }
}
