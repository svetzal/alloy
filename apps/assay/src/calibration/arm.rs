//! One check on one arm of a fixture set: whether it answers what the fixture says.
//!
//! It is run and read as in a real run, with the arm as the codebase. It runs twice,
//! because a check has to give the same answer each time.
use super::{Finding, packs::Expectation};
use crate::{
    checks::{Answered, Bench, Program, Read},
    programs::{Ending, Ran},
};
use alloy_graph::domain::{check::Verdict, close};
use anyhow::Result;
use serde_json::{Map, Value, json};

/// What came of one check on one arm.
#[derive(Debug, PartialEq)]
pub struct Tried {
    /// What the check found.
    pub found: Finding,
    /// True when both runs printed the same. `None` when it ran once.
    pub identical: Option<bool>,
    /// Everything that is not as it has to be, in sentences.
    pub problems: Vec<String>,
}

/// Run a check on an arm, and compare what it answers with what is expected.
pub fn try_on(
    bench: &Bench<'_>,
    program: &Program<'_>,
    settings: &Map<String, Value>,
    expected: &Expectation,
) -> Result<Tried> {
    let start = || bench.start(program, settings.clone());
    let first = start()?;
    let read = bench.read(program, &first);
    let first = without_settings_file(first);
    let (identical, mut problems) = match (expected, &read) {
        // It failed, so there is nothing to compare a second run with.
        (Expectation::Verdict(_), Err(why)) => {
            (None, vec![format!("It gave no verdict. {}", close(why))])
        }
        (Expectation::Verdict(fields), Ok(read)) => {
            let mut problems = differences(fields, &read.document);
            problems.extend(broken_rules(read));
            let second = without_settings_file(start()?);
            (Some(same_answer(&first, &second)), problems)
        }
        (Expectation::Refusal(line), read) => {
            let problems = refusal_problems(line, &first, read.as_ref().err());
            (Some(first == without_settings_file(start()?)), problems)
        }
    };
    if identical == Some(false) {
        problems.push(
            "It did not print the same when it ran a second time. Take out what changes from run to run, such as the time, an order that is not set or a random number."
                .into(),
        );
    }
    Ok(Tried {
        found: read.map_or(Finding::NoVerdict, |read| Finding::from(&read.answered.verdict)),
        identical,
        problems,
    })
}

/// How a run ended, with the file of its settings under one name. Each run gets a file of
/// its own, so a check that names it would seem to print something else each time.
fn without_settings_file(ran: Ran) -> Ending {
    let name = ran.settings_file.to_string_lossy();
    let plain = |text: &str| text.replace(&*name, "the settings");
    match ran.ending {
        Ending::Exited {
            code,
            output,
            errors,
        } => Ending::Exited {
            code,
            output: output.map(|output| match str::from_utf8(&output) {
                Ok(text) => plain(text).into_bytes(),
                Err(_) => output,
            }),
            errors: plain(&errors),
        },
        other => other,
    }
}

/// True when two runs gave the same verdict, byte for byte. What a check with a verdict
/// prints on standard error is for nobody to read, so it does not count.
fn same_answer(first: &Ending, second: &Ending) -> bool {
    match (first, second) {
        (
            Ending::Exited { code, output, .. },
            Ending::Exited {
                code: second_code,
                output: second_output,
                ..
            },
        ) => code == second_code && output == second_output,
        _ => false,
    }
}

/// The fields that are not as the fixture says. Others are not looked at. A field that is
/// left out is not null.
fn differences(expected: &Map<String, Value>, printed: &Value) -> Vec<String> {
    expected
        .iter()
        .filter(|(name, value)| printed.get(name) != Some(value))
        .map(|(name, value)| match printed.get(name) {
            Some(printed) => format!("{name}: expected {value}, and it printed {printed}."),
            None => format!("{name}: expected {value}, and it did not print this field."),
        })
        .collect()
}

/// The rules of the protocol that a verdict breaks, and that a real run lets pass.
fn broken_rules(read: &Read) -> Vec<String> {
    let Read {
        document,
        answered: Answered {
            verdict, to_judge, ..
        },
    } = read;
    let mut problems: Vec<String> = vec![];
    if *verdict != Verdict::FoundNoFault {
        if document.get("to_judge").is_some() {
            problems.push(
                "to_judge: only a verdict of null leaves something to judge. Leave the field out."
                    .into(),
            );
        }
        return problems;
    }
    if to_judge
        .iter()
        .any(|item| item.text.trim().is_empty() || item.locations.is_empty())
    {
        problems.push("to_judge: each item needs a text and at least one location.".into());
    }
    if document.get("locations") != Some(&json!([])) {
        problems.push(
            "locations: a verdict of null points at no fault, so it needs \"locations\": []."
                .into(),
        );
    }
    problems
}

/// Why a run is not the refusal that the fixture asks for. `why` is why it gave no
/// verdict, when it gave none.
fn refusal_problems(line: &str, ending: &Ending, why: Option<&String>) -> Vec<String> {
    let Ending::Exited {
        code,
        output,
        errors,
    } = ending
    else {
        return why.map(|why| close(why)).into_iter().collect();
    };
    let mut problems = vec![];
    if *code == Some(0) {
        problems.push(
            "It was expected to give no verdict, and ended with exit code 0. It has to end with another one."
                .into(),
        );
    }
    if output.as_ref().is_none_or(|output| !output.is_empty()) {
        problems.push(
            "It was expected to give no verdict, and wrote to standard output. That is for a verdict alone."
                .into(),
        );
    }
    match errors.lines().next() {
        Some(said) if said == line => {}
        Some(said) => problems.push(format!(
            "The first line on standard error: expected {}, and it printed {}.",
            json!(line),
            json!(said)
        )),
        None => problems.push(format!(
            "The first line on standard error: expected {}, and it printed nothing there.",
            json!(line)
        )),
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_runs_can_name_the_files_of_their_settings_and_print_the_same() {
        let ran = |file: &str, more: &str| {
            without_settings_file(Ran {
                ending: Ending::Exited {
                    code: Some(0),
                    output: Some(format!("{{\"read\": \"{file}\"}}{more}").into_bytes()),
                    errors: format!("Read {file}"),
                },
                settings_file: file.into(),
            })
        };
        let first = ran("/tmp/a1/settings.json", "");
        assert_eq!(first, ran("/tmp/b2/settings.json", ""));
        assert!(same_answer(&first, &ran("/tmp/b2/settings.json", "")));
        assert!(!same_answer(&first, &ran("/tmp/b2/settings.json", " ")));
    }

    #[test]
    fn output_that_is_no_text_is_compared_as_it_is() {
        let ran = |byte: u8| {
            without_settings_file(Ran {
                ending: Ending::Exited {
                    code: Some(1),
                    output: Some(vec![0xff, byte]),
                    errors: String::new(),
                },
                settings_file: "/tmp/settings.json".into(),
            })
        };
        assert!(same_answer(&ran(1), &ran(1)));
        assert!(!same_answer(&ran(1), &ran(2)));
    }
}
