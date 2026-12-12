//! What a command has to say, and how it leaves the program: the answer on
//! standard output, notices on standard error, and an exit code.
use anyhow::Result;
use serde_json::Value;
use std::{
    io::{ErrorKind, Write},
    process::ExitCode,
};

/// The exit code of a command that failed.
const FAILED: u8 = 2;

/// What to tell a person who asked for a plan.
const PLAN_ONLY: &str = "Nothing was written. To write this, run it again with --apply.";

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
    pub fn new(as_json: bool, text: String, json: &Value, notices: Vec<String>) -> Self {
        Self {
            text: if as_json { format!("{json:#}\n") } else { text },
            notices,
            code: 0,
        }
    }

    /// Say that a plan was not carried out, when it was one.
    #[must_use]
    pub fn planned(mut self, changes: bool, applied: bool) -> Self {
        if changes && !applied {
            self.notices.push(PLAN_ONLY.into());
        }
        self
    }
}

/// Print what a command answered, or why it failed, and end with its code.
pub fn finish(answer: Result<Answer>) -> ExitCode {
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => {
            eprintln!("error: {error:#}");
            return ExitCode::from(FAILED);
        }
    };
    let mut out = std::io::stdout().lock();
    match out.write_all(answer.text.as_bytes()).and_then(|()| out.flush()) {
        // A reader such as `head` can stop before the end.
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            eprintln!("error: the output cannot be written: {error}");
            return ExitCode::from(FAILED);
        }
        _ => {}
    }
    for notice in &answer.notices {
        eprintln!("{notice}");
    }
    ExitCode::from(answer.code)
}
