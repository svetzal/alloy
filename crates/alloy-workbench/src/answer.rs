//! What a command has to say, and how it leaves the program: the answer on
//! standard output, notices on standard error, and an exit code.
use serde_json::Value;
use std::{
    error::Error,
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
    ///
    /// ```
    /// use alloy_workbench::Answer;
    /// use serde_json::json;
    ///
    /// let text = "1 intent is held.\n";
    /// let report = json!({"held": 1});
    ///
    /// let read_by_a_person = Answer::new(false, text.into(), &report, vec![]);
    /// assert_eq!(read_by_a_person.text, text);
    ///
    /// let read_by_a_program = Answer::new(true, text.into(), &report, vec![]);
    /// assert_eq!(read_by_a_program.text, "{\n  \"held\": 1\n}\n");
    ///
    /// // The command worked. One that has bad news sets another code itself.
    /// assert_eq!(read_by_a_program.code, 0);
    /// ```
    pub fn new(as_json: bool, text: String, json: &Value, notices: Vec<String>) -> Self {
        Self {
            text: if as_json { format!("{json:#}\n") } else { text },
            notices,
            code: 0,
        }
    }

    /// Say that a plan was not carried out, when it was one.
    ///
    /// ```
    /// use alloy_workbench::Answer;
    ///
    /// // There are changes, and nobody asked to write them.
    /// let plan = Answer::default().planned(true, false);
    /// assert_eq!(
    ///     plan.notices,
    ///     ["Nothing was written. To write this, run it again with --apply."]
    /// );
    ///
    /// // They were written, or there were none. Then there is nothing to add.
    /// assert!(Answer::default().planned(true, true).notices.is_empty());
    /// assert!(Answer::default().planned(false, false).notices.is_empty());
    /// ```
    #[must_use]
    pub fn planned(mut self, changes: bool, applied: bool) -> Self {
        if changes && !applied {
            self.notices.push(PLAN_ONLY.into());
        }
        self
    }
}

/// What a program prints, and the code that it ends with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed {
    /// On standard output.
    pub out: String,
    /// On standard error.
    pub err: String,
    /// The exit code.
    pub code: u8,
}

impl Printed {
    /// What a program prints when a command answered this, or failed.
    ///
    /// [`finish`] prints it. A test looks at it, and need not start the program.
    ///
    /// The error can be of any type, so an application gives what it collects its
    /// errors in, and this library need not know what that is.
    ///
    /// ```
    /// use alloy_workbench::{Answer, Error, Printed};
    /// use std::io::ErrorKind;
    ///
    /// let answer = Answer {
    ///     text: "1 intent has drifted.\n".into(),
    ///     notices: vec!["One record was left out.".into()],
    ///     code: 1,
    /// };
    /// let printed = Printed::of(Ok::<_, Error>(answer));
    /// assert_eq!(printed.out, "1 intent has drifted.\n");
    /// assert_eq!(printed.err, "One record was left out.\n");
    /// assert_eq!(printed.code, 1);
    ///
    /// // An error is printed with everything that led to it, and there is no answer.
    /// let printed = Printed::of(Err(Error::Folder {
    ///     folder: "the current folder".into(),
    ///     next: "Go to another folder",
    ///     source: ErrorKind::NotFound.into(),
    /// }));
    /// assert_eq!(printed.out, "");
    /// assert_eq!(
    ///     printed.err,
    ///     "error: the current folder cannot be read. Go to another folder: entity not found\n"
    /// );
    /// assert_eq!(printed.code, 2);
    /// ```
    pub fn of(answer: Result<Answer, impl Into<Box<dyn Error>>>) -> Self {
        match answer {
            Ok(answer) => Self {
                out: answer.text,
                err: answer.notices.iter().map(|notice| format!("{notice}\n")).collect(),
                code: answer.code,
            },
            Err(error) => Self {
                out: String::new(),
                err: format!("error: {}\n", with_sources(&*error.into())),
                code: FAILED,
            },
        }
    }
}

/// An error, and after it everything that led to it.
fn with_sources(error: &dyn Error) -> String {
    let sources = std::iter::successors(error.source(), |source| (*source).source());
    sources.fold(error.to_string(), |said, source| format!("{said}: {source}"))
}

/// Print what a command answered, or why it failed, and end with its code.
///
/// It is the last thing that `main` does. An error is printed with everything that
/// led to it, and the exit code is then 2.
///
/// ```no_run
/// use alloy_workbench::{Answer, Error, finish};
/// use std::process::ExitCode;
///
/// fn run() -> Result<Answer, Error> {
///     Ok(Answer {
///         text: "1 intent has drifted.\n".into(),
///         code: 1,
///         ..Answer::default()
///     })
/// }
///
/// fn main() -> ExitCode {
///     finish(run())
/// }
/// ```
pub fn finish(answer: Result<Answer, impl Into<Box<dyn Error>>>) -> ExitCode {
    let printed = Printed::of(answer);
    let mut out = std::io::stdout().lock();
    match out.write_all(printed.out.as_bytes()).and_then(|()| out.flush()) {
        // A reader such as `head` can stop before the end.
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            eprintln!("error: the output cannot be written: {error}");
            return ExitCode::from(FAILED);
        }
        _ => {}
    }
    eprint!("{}", printed.err);
    ExitCode::from(printed.code)
}
