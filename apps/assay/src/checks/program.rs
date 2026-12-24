//! One program that is a check: what it is given, and what its answer means.
//!
//! [`Programs`] runs it. It answers with one JSON document on standard output and the
//! exit code 0. Anything else means that it gave no verdict, and the first line on
//! standard error is why.
//!
//! The places it names are relative to the folder it was given. They are
//! reported relative to the root of the codebase.
use crate::programs::{Ending, OUTPUT_KEPT, Order, Programs, Ran};
use alloy_graph::{
    domain::check::{Location, Verdict, WHERE},
    ecosystems::Project,
};
use alloy_workbench::computer::Computer;
use anyhow::Result;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Where programs that are checks run, and for how long.
#[derive(Clone, Copy)]
pub struct Bench<'a> {
    /// The root of the catalogue, in full.
    pub catalogue: &'a Path,
    /// The root of the codebase, in full.
    pub codebase: &'a Path,
    /// How long one check may take.
    pub timeout: Duration,
    /// The computer that the catalogue and the codebase are on.
    pub computer: &'a dyn Computer,
    /// What runs the checks.
    pub programs: &'a dyn Programs,
}

/// A program that is a check, and the project that it looks at.
#[derive(Debug, Clone, Copy)]
pub struct Program<'a> {
    /// Its path in the catalogue.
    pub run: &'a str,
    /// Its file, in full.
    pub file: &'a Path,
    /// The key of the intent that it checks, when that is known. A check can put it in
    /// front of a reason.
    pub intent: Option<&'a str>,
    /// The project.
    pub project: &'a Project,
}

/// What a check that gave a verdict printed.
#[derive(Debug, PartialEq)]
pub struct Read {
    /// The whole document, without the places of this computer.
    pub document: Value,
    /// What it means.
    pub answered: Answered,
}

/// Something in the code that is no fault, and that only a person can settle.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ToJudge {
    /// What there is to judge.
    pub text: String,
    /// Where it is.
    #[serde(default)]
    pub locations: Vec<Location>,
}

/// What one check answered.
#[derive(Debug, PartialEq)]
pub struct Answered {
    /// What it decided.
    pub verdict: Verdict,
    /// What it saw, in sentences.
    pub evidence: Vec<String>,
    /// The facts behind the verdict, by name.
    pub signals: Map<String, Value>,
    /// Where it saw them, from the root of the codebase.
    pub locations: Vec<Location>,
    /// What it leaves to a person.
    pub to_judge: Vec<ToJudge>,
}

impl Answered {
    /// A verdict with nothing more to say.
    pub fn of(verdict: Verdict) -> Self {
        Self {
            verdict,
            evidence: vec![],
            signals: Map::new(),
            locations: vec![],
            to_judge: vec![],
        }
    }
}

/// What a check prints.
#[derive(Debug, Deserialize)]
struct Answer {
    applicable: bool,
    /// `None` when the check left it out. `Some(None)` when the check says that
    /// it found nothing wrong and cannot show that the intent is held.
    #[serde(default, deserialize_with = "stated")]
    followed: Option<Option<bool>>,
    #[serde(default)]
    signals: Map<String, Value>,
    #[serde(default)]
    evidence: Vec<String>,
    #[serde(default)]
    locations: Vec<Location>,
    #[serde(default)]
    to_judge: Vec<ToJudge>,
}

fn stated<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Option<bool>>, D::Error> {
    Option::deserialize(value).map(Some)
}

impl Answer {
    /// What the check decided, or what is wrong with its answer.
    fn verdict(&self) -> Result<Verdict, String> {
        Ok(match (self.applicable, self.followed) {
            (false, _) => Verdict::DoesNotApply,
            (true, Some(Some(true))) => Verdict::Held,
            (true, Some(Some(false))) => Verdict::NotHeld,
            (true, Some(None)) if self.evidence.iter().all(|text| text.trim().is_empty()) => {
                return Err("The check could not tell, and did not say why".into());
            }
            (true, Some(None)) => Verdict::FoundNoFault,
            (true, None) => {
                return Err("The check did not say whether the code holds the intent".into());
            }
        })
    }
}

/// Make the places in an answer relative to the root of the codebase. They are
/// the paths of its locations and of what it leaves to judge, and the `where`
/// of its signal items, which are read as places. A path inside a sentence is
/// left as it is.
fn place_from_root(answer: &mut Value, workspace: &Path, codebase: &Path) {
    let of_list = |list: &mut Value, field: &str| {
        for item in list.as_array_mut().into_iter().flatten() {
            if let Some(Value::String(place)) = item.get_mut(field)
                && let Ok(inside) = workspace.join(&*place).strip_prefix(codebase)
            {
                *place = inside.to_string_lossy().into_owned();
            }
        }
    };
    if let Some(locations) = answer.get_mut("locations") {
        of_list(locations, "path");
    }
    let to_judge = answer.get_mut("to_judge").and_then(Value::as_array_mut);
    for locations in to_judge.into_iter().flatten().filter_map(|item| item.get_mut("locations")) {
        of_list(locations, "path");
    }
    let signals = answer.get_mut("signals").and_then(Value::as_object_mut);
    for signal in signals.into_iter().flat_map(Map::values_mut) {
        of_list(signal, WHERE);
    }
}

impl Bench<'_> {
    /// Run a program that is a check. It is an error when it cannot be given its
    /// settings.
    pub fn start(&self, program: &Program<'_>, settings: Map<String, Value>) -> Result<Ran> {
        self.programs.run(&Order {
            program: program.file,
            project: &self.folder(program.project),
            settings: &Value::Object(settings).to_string(),
            catalogue: self.catalogue,
            time_limit: self.timeout,
        })
    }

    /// The answer in what a program printed, or why there is none.
    pub fn read(&self, program: &Program<'_>, ran: &Ran) -> Result<Read, String> {
        let plain = |text: &str| self.without_places(text, program.project, &ran.settings_file);
        let (code, output, errors) = match &ran.ending {
            Ending::Exited {
                code,
                output,
                errors,
            } => (*code, output, errors),
            Ending::Stopped => {
                return Err(format!(
                    "The check took longer than {} and was stopped",
                    match self.timeout.as_secs() {
                        1 => "1 second".into(),
                        seconds => format!("{seconds} seconds"),
                    }
                ));
            }
            Ending::NotStarted(error) => {
                let run = program.run;
                return Err(plain(&format!("The check {run} could not be started: {error}")));
            }
        };
        if code != Some(0) {
            return Err(reason(errors, program.intent).map_or_else(
                || match code {
                    Some(code) => {
                        format!("The check ended with exit code {code} and gave no reason")
                    }
                    None => "The check was ended by a signal and gave no reason".into(),
                },
                |reason| plain(&reason),
            ));
        }
        let Some(output) = output else {
            return Err(format!("The check printed more than {} MB", OUTPUT_KEPT / 1024 / 1024));
        };
        let garbage =
            |error: serde_json::Error| format!("The check did not print a verdict: {error}");
        let mut document: Value = serde_json::from_slice(output).map_err(garbage)?;
        place_from_root(&mut document, &self.folder(program.project), self.codebase);
        every_text(&mut document, &plain);
        let answer = Answer::deserialize(&document).map_err(garbage)?;
        let answered = Answered {
            verdict: answer.verdict()?,
            evidence: answer.evidence,
            signals: answer.signals,
            locations: answer.locations,
            to_judge: answer.to_judge,
        };
        Ok(Read { document, answered })
    }

    /// The folder of a project, in full.
    fn folder(&self, project: &Project) -> PathBuf {
        // Joining an empty path would add a separator at the end.
        self.codebase.iter().chain(&project.folder).collect()
    }

    /// Text without the full paths of this computer. What a check says is
    /// recorded in a repository that others read. A path inside the project is
    /// then relative to it, like the others in what the check says.
    fn without_places(&self, text: &str, project: &Project, settings: &Path) -> String {
        let mut text = text.replace(&*settings.to_string_lossy(), "the settings");
        let folder = if project.is_root() {
            "the codebase".into()
        } else {
            project.place()
        };
        for (place, words) in [
            (&*self.folder(project), &*folder),
            (self.codebase, "the codebase"),
            (self.catalogue, "the catalogue"),
        ] {
            let place = place.to_string_lossy();
            text = text
                .replace(&format!("{place}{}", std::path::MAIN_SEPARATOR), "")
                .replace(&*place, words);
        }
        match self.computer.home_folder() {
            Some(home) if home.as_os_str().len() > 1 => text.replace(&*home.to_string_lossy(), "~"),
            _ => text,
        }
    }
}

fn every_text(value: &mut Value, change: &impl Fn(&str) -> String) {
    match value {
        Value::String(text) => *text = change(text),
        Value::Array(items) => items.iter_mut().for_each(|item| every_text(item, change)),
        Value::Object(fields) => fields.values_mut().for_each(|field| every_text(field, change)),
        _ => {}
    }
}

/// The reason a check gave on standard error, without the key of the intent in
/// front of it. The first line holds it, unless a program in Python stopped
/// with an error it did not handle: then the last line does.
fn reason(errors: &str, key: Option<&str>) -> Option<String> {
    let mut lines = errors.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next()?;
    let line = if first.starts_with("Traceback ") {
        lines.next_back().unwrap_or(first)
    } else {
        first
    };
    Some(
        key.and_then(|key| line.strip_prefix(key))
            .and_then(|line| line.strip_prefix(':'))
            .unwrap_or(line)
            .trim()
            .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_verdict_needs_a_sentence_and_one_left_out_is_not_null() {
        let verdict = |answer: &str| serde_json::from_str::<Answer>(answer).unwrap().verdict();
        for (answer, expected) in [
            (r#"{"applicable": true, "followed": true}"#, Ok(Verdict::Held)),
            (r#"{"applicable": true, "followed": false}"#, Ok(Verdict::NotHeld)),
            (
                r#"{"applicable": true, "followed": null, "evidence": ["No fault"]}"#,
                Ok(Verdict::FoundNoFault),
            ),
            (r#"{"applicable": false, "followed": null}"#, Ok(Verdict::DoesNotApply)),
            (
                r#"{"applicable": true, "followed": null, "evidence": [" "]}"#,
                Err("The check could not tell, and did not say why".to_owned()),
            ),
            (
                r#"{"applicable": true, "evidence": ["No fault"]}"#,
                Err("The check did not say whether the code holds the intent".to_owned()),
            ),
        ] {
            assert_eq!(verdict(answer), expected, "{answer}");
        }
    }

    #[test]
    fn places_to_judge_are_told_from_the_root_of_the_codebase() {
        let mut answer = serde_json::json!({
            "to_judge": [
                {"text": "See src/a.rs", "locations": [
                    {"path": "src/a.rs", "line": 3},
                    {"path": "/code/apps/price/src/b.rs"},
                ]},
                {"text": "No place"},
            ],
        });
        place_from_root(&mut answer, Path::new("/code/apps/price"), Path::new("/code"));
        assert_eq!(
            answer["to_judge"],
            serde_json::json!([
                {"text": "See src/a.rs", "locations": [
                    {"path": "apps/price/src/a.rs", "line": 3},
                    {"path": "apps/price/src/b.rs"},
                ]},
                {"text": "No place"},
            ])
        );
    }

    #[test]
    fn an_answer_need_not_leave_anything_to_judge() {
        let answer: Answer =
            serde_json::from_str(r#"{"applicable": true, "followed": null}"#).unwrap();
        assert_eq!(answer.to_judge, []);
    }

    #[test]
    fn a_reason_is_the_first_line_without_the_key() {
        for (errors, expected) in [
            ("a/b: KeyError: 'pattern'\nmore", Some("KeyError: 'pattern'")),
            ("\n  no compiler \n", Some("no compiler")),
            (
                "Traceback (most recent call last):\n  File \"x.py\"\nValueError: bad\n",
                Some("ValueError: bad"),
            ),
            ("", None),
        ] {
            assert_eq!(reason(errors, Some("a/b")).as_deref(), expected, "{errors}");
        }
    }
}
