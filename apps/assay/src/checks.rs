//! Choosing the checks to run, and running them.
//!
//! A check is a program in the catalogue, or it names rules of a linter. What the
//! settings of the codebase say about such rules is for [`crate::lint`].
//!
//! A program is run from the root of the
//! catalogue as `<run> --workspace <folder> --config <json file>`, once for each
//! project of the codebase that its language starts in. It answers with one JSON
//! document on standard output and the exit code 0. Anything else means that it
//! gave no verdict, and the first line on standard error is why.
//!
//! The places it names are relative to the folder it was given. They are
//! reported relative to the root of the codebase.
use crate::{
    lint::Linters,
    process::{self, Ending},
};
use alloy_graph::{
    DomainModel,
    catalogue::check_program,
    domain::{
        Decision, LeftOut, NamedCheck,
        check::{Location, Report, Verdict, WHERE},
    },
    ecosystems::Project,
    files::DiskFiles,
    model::NamedNode,
};
use alloy_workbench::{Names, Settings, key};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use std::{
    collections::BTreeSet,
    mem::discriminant,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// How a check finds its answer.
#[derive(Debug, Clone)]
enum How {
    /// It is a program, by its path in the catalogue.
    Program(String),
    /// The settings of a linter have to switch these rules on.
    Lint { tool: String, rules: Vec<String> },
}

impl From<NamedCheck<'_>> for How {
    fn from(check: NamedCheck<'_>) -> Self {
        match check {
            NamedCheck::Program(run) => Self::Program(run.to_owned()),
            NamedCheck::Lint { tool, rules } => Self::Lint {
                tool: tool.to_owned(),
                rules: rules.to_vec(),
            },
        }
    }
}

/// One check to run on one project.
#[derive(Debug, Clone)]
pub struct Check {
    /// The intent it checks.
    pub intent: NamedNode,
    answers: NamedNode,
    required: Option<bool>,
    how: How,
    project: Project,
}

/// What a run looks at, and what it does not.
#[derive(Debug, Default)]
pub struct Selection {
    /// The checks to run, by intent and then by project.
    pub checks: Vec<Check>,
    /// The intents this codebase adopted that nothing here checks, and why.
    pub not_checked: Vec<(NamedNode, String)>,
    /// The intents left out, and why.
    pub left_out: Vec<(NamedNode, LeftOut)>,
}

fn checks_of(model: &DomainModel, intent: &NamedNode, projects: &[Project]) -> Vec<Check> {
    let evidence = model.intent(intent).map(|view| view.evidence).unwrap_or_default();
    let mut checks = vec![];
    for project in projects {
        for item in evidence.iter().filter(|item| item.runs_in(&project.checked)) {
            checks.extend(item.check().map(|check| Check {
                intent: intent.clone(),
                answers: item.iri.clone(),
                required: item.required,
                how: check.into(),
                project: project.clone(),
            }));
        }
    }
    checks
}

/// Why nothing checks an intent in this codebase.
fn why_no_check(model: &DomainModel, intent: &NamedNode) -> String {
    if model.is_local(intent) {
        return "It is this codebase's own, and has no check.".into();
    }
    if !model.intent_rows().iter().any(|row| row.iri == *intent) {
        return "The catalogue does not have this intent.".into();
    }
    let languages: BTreeSet<String> = model
        .intent(intent)
        .into_iter()
        .flat_map(|view| view.evidence)
        .filter(|evidence| evidence.check().is_some())
        .filter_map(|evidence| evidence.language)
        .collect();
    if languages.is_empty() {
        return "The catalogue has no check for it.".into();
    }
    let languages: Vec<String> = languages.into_iter().collect();
    format!("The catalogue checks it only for {}.", languages.join(", "))
}

/// Choose the checks to run. With names, those and no others, whatever was
/// decided about them. Without, every check for these projects apart from
/// those of intents that how they stand leaves out.
pub fn select(model: &DomainModel, projects: &[Project], named: &[String]) -> Result<Selection> {
    let mut selection = Selection::default();
    if !named.is_empty() {
        for intent in Names::of(model).find_all(named)? {
            let checks = checks_of(model, &intent, projects);
            if checks.is_empty() {
                bail!(
                    "nothing checks '{}' in this codebase. {} To see how it is meant to be shown, run: assay show {0}",
                    key(&intent),
                    why_no_check(model, &intent)
                );
            }
            selection.checks.extend(checks);
        }
        return Ok(selection);
    }
    for row in model.intent_rows() {
        let checks = checks_of(model, &row.iri, projects);
        if checks.is_empty() {
            continue;
        }
        match model.standing(&row.iri).and_then(|standing| standing.left_out()) {
            Some(why) => selection.left_out.push((row.iri.clone(), why)),
            None => selection.checks.extend(checks),
        }
    }
    for standing in model.codebase().into_iter().flat_map(|codebase| &codebase.standings) {
        let looked_at = selection.checks.iter().any(|check| check.intent == standing.intent)
            || selection.left_out.iter().any(|(intent, _)| *intent == standing.intent);
        if standing.stance == Some(Decision::Adopted) && !looked_at {
            let why = why_no_check(model, &standing.intent);
            selection.not_checked.push((standing.intent.clone(), why));
        }
    }
    selection.checks.sort_by_key(|check| key(&check.intent));
    selection.left_out.sort_by_key(|(intent, _)| key(intent));
    selection.not_checked.sort_by_key(|(intent, _)| key(intent));
    Ok(selection)
}

/// Where checks run, and for how long.
pub struct Runner<'a> {
    /// The root of the catalogue, in full.
    pub catalogue: &'a Path,
    /// The root of the codebase, in full.
    pub codebase: &'a Path,
    /// What only a person can say.
    pub settings: &'a Settings,
    /// How long one check may take.
    pub timeout: Duration,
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

/// What a run found about one intent: the report to record, and what is shown
/// beside it and not recorded.
#[derive(Debug, PartialEq)]
pub struct Found {
    /// What is recorded.
    pub report: Report,
    /// What a person has to judge. Empty unless the check found no fault.
    pub to_judge: Vec<ToJudge>,
}

impl Found {
    /// Only a check that found no fault can leave something to judge. From any
    /// other verdict it is ignored.
    fn new(report: Report, to_judge: Vec<ToJudge>) -> Self {
        let to_judge = match report.verdict {
            Verdict::FoundNoFault => to_judge,
            _ => vec![],
        };
        Self { report, to_judge }
    }

    /// What all checks of one intent found, as [`Report::joined`] puts it
    /// together. `None` when there were none.
    fn joined(all: impl IntoIterator<Item = Self>) -> Option<Self> {
        let (reports, to_judge): (Vec<_>, Vec<_>) =
            all.into_iter().map(|found| (found.report, found.to_judge)).unzip();
        Some(Self::new(Report::joined(reports)?, to_judge.concat()))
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

/// The first text of a report that says something. A blank reason counts only
/// when `blank` is true.
fn opening(report: &mut Report, blank: bool) -> Option<&mut String> {
    let says = |text: &str| !text.trim().is_empty();
    match &mut report.verdict {
        Verdict::NoVerdict(reason) => (blank || says(reason)).then_some(reason),
        _ => report.evidence.iter_mut().find(|text| says(text)),
    }
}

/// Say which project the reports of one intent are about, once for each project
/// and verdict: where what they say starts. Only the reports with one verdict
/// are kept when they are joined, so each verdict needs the name.
fn name_projects(all: &mut [(&Project, Found)]) {
    let mut named = vec![];
    // A blank reason is named only when the project gave no other.
    for blank in [false, true] {
        for (project, found) in &mut *all {
            let about = (*project, discriminant(&found.report.verdict));
            if named.contains(&about) {
                continue;
            }
            if let Some(text) = opening(&mut found.report, blank) {
                *text = if project.is_root() {
                    format!("At the root: {text}")
                } else {
                    format!("In {}: {text}", project.place())
                };
                named.push(about);
            }
        }
    }
}

/// What was found about each intent, from what each check found, in the order
/// of the first check of each. What is said about a project below the root names
/// its folder, and so does what is said about the root when the intent was
/// checked elsewhere too.
fn by_intent(checks: &[Check], found: Vec<Found>) -> Vec<Found> {
    let mut intents: Vec<(&NamedNode, Vec<(&Project, Found)>)> = vec![];
    for (check, found) in checks.iter().zip(found) {
        let one = (&check.project, found);
        match intents.iter_mut().find(|(intent, _)| **intent == check.intent) {
            Some((_, all)) => all.push(one),
            None => intents.push((&check.intent, vec![one])),
        }
    }
    intents
        .into_iter()
        .filter_map(|(_, mut all)| {
            if !all.iter().all(|(project, _)| project.is_root()) {
                name_projects(&mut all);
            }
            Found::joined(all.into_iter().map(|(_, found)| found))
        })
        .collect()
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

impl Runner<'_> {
    /// Run checks side by side, and give what was found about each intent in the
    /// order of the checks. `done` is told how many have finished.
    pub fn run(&self, checks: &[Check], done: impl Fn(usize) + Sync) -> Result<Vec<Found>> {
        let folder = tempfile::tempdir().context("a temporary folder cannot be made")?;
        let mut files = vec![];
        for (index, check) in checks.iter().enumerate() {
            let file = folder.path().join(format!("{index}.json"));
            std::fs::write(&file, Value::Object(self.settings.of(&check.intent)).to_string())
                .context("the settings of a check cannot be written to a temporary folder")?;
            files.push(file);
        }
        let linters = Linters::of(self.codebase);
        let (next, finished) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let found = Mutex::new(vec![]);
        let workers = thread::available_parallelism().map_or(1, usize::from).min(checks.len());
        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some((check, file)) = checks.get(index).zip(files.get(index)) else {
                            break;
                        };
                        let one = self.one(check, file, &linters);
                        if let Ok(mut found) = found.lock() {
                            found.push((index, one));
                        }
                        done(finished.fetch_add(1, Ordering::Relaxed) + 1);
                    }
                });
            }
        });
        let mut found =
            found.into_inner().map_err(|_| anyhow::anyhow!("a check could not be run"))?;
        found.sort_by_key(|(index, _)| *index);
        Ok(by_intent(checks, found.into_iter().map(|(_, one)| one).collect()))
    }

    fn one(&self, check: &Check, settings: &Path, linters: &Linters) -> Found {
        let answered = match &check.how {
            How::Program(run) => self.answer(check, run, settings),
            How::Lint { tool, rules } => linters.look(tool, rules, &check.project),
        };
        let answered = answered.unwrap_or_else(|reason| Answered::of(Verdict::NoVerdict(reason)));
        let report = Report {
            intent: check.intent.clone(),
            answers: Some(check.answers.clone()),
            required: check.required,
            verdict: answered.verdict,
            evidence: answered.evidence,
            signals: answered.signals,
            locations: answered.locations,
        };
        Found::new(report, answered.to_judge)
    }

    /// Run a program that is a check and read its answer, or say why there is
    /// none.
    fn answer(&self, check: &Check, run: &str, settings: &Path) -> Result<Answered, String> {
        let program = check_program(&DiskFiles, self.catalogue, run)?;
        let workspace = self.workspace(&check.project);
        let mut command = Command::new(program);
        command
            .arg("--workspace")
            .arg(&workspace)
            .arg("--config")
            .arg(settings)
            .current_dir(self.catalogue)
            // A check in Python would otherwise leave compiled files in the
            // catalogue, which is only read.
            .env("PYTHONDONTWRITEBYTECODE", "1");
        let started = Instant::now();
        let ending = process::run(&mut command, || started.elapsed() >= self.timeout);
        let plain = |text: &str| self.without_places(text, &check.project, settings);
        let (code, output, errors) = match ending {
            Ending::Exited {
                code,
                output,
                errors,
            } => (code, output, errors),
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
                return Err(plain(&format!("The check {run} could not be started: {error}")));
            }
        };
        if code != Some(0) {
            return Err(reason(&errors, &key(&check.intent)).map_or_else(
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
            return Err(format!(
                "The check printed more than {} MB",
                process::OUTPUT_KEPT / 1024 / 1024
            ));
        };
        let garbage =
            |error: serde_json::Error| format!("The check did not print a verdict: {error}");
        let mut answer: Value = serde_json::from_slice(&output).map_err(garbage)?;
        place_from_root(&mut answer, &workspace, self.codebase);
        every_text(&mut answer, &plain);
        let answer: Answer = serde_json::from_value(answer).map_err(garbage)?;
        Ok(Answered {
            verdict: answer.verdict()?,
            evidence: answer.evidence,
            signals: answer.signals,
            locations: answer.locations,
            to_judge: answer.to_judge,
        })
    }

    /// The folder of a project, in full.
    fn workspace(&self, project: &Project) -> PathBuf {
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
            (&*self.workspace(project), &*folder),
            (self.codebase, "the codebase"),
            (self.catalogue, "the catalogue"),
        ] {
            let place = place.to_string_lossy();
            text = text
                .replace(&format!("{place}{}", std::path::MAIN_SEPARATOR), "")
                .replace(&*place, words);
        }
        match std::env::var("HOME") {
            Ok(home) if home.len() > 1 => text.replace(&home, "~"),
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
fn reason(errors: &str, key: &str) -> Option<String> {
    let mut lines = errors.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next()?;
    let line = if first.starts_with("Traceback ") {
        lines.next_back().unwrap_or(first)
    } else {
        first
    };
    Some(
        line.strip_prefix(key)
            .and_then(|line| line.strip_prefix(':'))
            .unwrap_or(line)
            .trim()
            .to_owned(),
    )
}

/// Draws how far a run is, on a terminal only.
pub struct Progress {
    total: usize,
    shown: bool,
}

impl Progress {
    /// For a run of this many checks.
    pub fn new(total: usize) -> Self {
        use std::io::IsTerminal;
        Self {
            total,
            shown: std::io::stderr().is_terminal(),
        }
    }

    /// Say how many have finished.
    pub fn at(&self, done: usize) {
        if self.shown {
            eprint!("\rChecked {done} of {}", self.total);
        }
    }

    /// Take the line away.
    pub fn finish(&self) {
        if self.shown {
            eprint!("\r\x1b[K");
        }
    }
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

    fn project(folder: &str) -> Project {
        Project {
            folder: folder.into(),
            ..Project::at_root(BTreeSet::new())
        }
    }

    /// What `by_intent` makes of checks, each by its intent, the folder of its
    /// project and what it found.
    fn put_together(ran: Vec<(&str, &str, Found)>) -> Vec<Found> {
        let (checks, found): (Vec<_>, Vec<_>) = ran
            .into_iter()
            .map(|(intent, folder, mut found)| {
                let intent = NamedNode::new(format!("urn:test:{intent}")).unwrap();
                found.report.intent = intent.clone();
                let check = Check {
                    answers: intent.clone(),
                    intent,
                    required: None,
                    how: How::Program("checks/x.sh".into()),
                    project: project(folder),
                };
                (check, found)
            })
            .unzip();
        by_intent(&checks, found)
    }

    fn found(verdict: Verdict, evidence: &[&str], signals: Value) -> Found {
        let report = Report {
            intent: NamedNode::new("urn:test:intent").unwrap(),
            answers: None,
            required: None,
            verdict,
            evidence: evidence.iter().map(|text| (*text).to_owned()).collect(),
            signals: signals.as_object().cloned().unwrap(),
            locations: vec![],
        };
        Found::new(report, vec![])
    }

    #[test]
    fn what_is_to_judge_is_kept_only_while_no_fault_is_found() {
        let leaves = |verdict, text: &str| {
            let to_judge = ToJudge {
                text: text.into(),
                locations: vec![],
            };
            Found::new(found(verdict, &[], serde_json::json!({})).report, vec![to_judge])
        };
        let no_fault = |text| leaves(Verdict::FoundNoFault, text);
        let texts = |all: Vec<Found>| -> Vec<String> {
            let ran = all.into_iter().map(|found| ("a", "", found)).collect();
            let [found] = <[Found; 1]>::try_from(put_together(ran)).unwrap();
            found.to_judge.into_iter().map(|item| item.text).collect()
        };
        assert_eq!(texts(vec![no_fault("a"), no_fault("b"), no_fault("c")]), ["a", "b", "c"]);
        for other in [Verdict::Held, Verdict::DoesNotApply] {
            let other = || leaves(other.clone(), "b");
            assert!(texts(vec![other()]).is_empty());
            assert_eq!(texts(vec![other(), no_fault("a"), other()]), ["a"]);
        }
        // Like the evidence, it goes when another check decides.
        for other in [Verdict::NotHeld, Verdict::NoVerdict("It failed".into())] {
            let all = vec![no_fault("a"), leaves(other, "b"), no_fault("c")];
            assert!(texts(all).is_empty());
        }
    }

    #[test]
    fn signals_are_joined_over_all_checks_of_an_intent_in_all_its_projects() {
        let held = |signals| found(Verdict::Held, &[], signals);
        let all = put_together(vec![
            // Two checks of one project, and then one of another.
            ("a", "api", held(serde_json::json!({"traced": true, "lints": {"all": 1}}))),
            ("a", "api", held(serde_json::json!({"traced": false, "lints": {"all": 1}}))),
            ("b", "api", held(serde_json::json!({"lints": {"all": 1}}))),
            ("a", "web", held(serde_json::json!({"traced": true, "lints": {"style": 1}}))),
        ]);
        let signals: Vec<Value> =
            all.into_iter().map(|found| found.report.signals.into()).collect();
        assert_eq!(
            signals,
            [
                serde_json::json!({"lints": 3}),
                serde_json::json!({"lints": {"all": 1}})
            ]
        );
    }

    #[test]
    fn each_project_is_named_once_where_what_is_kept_of_it_starts() {
        let none = || serde_json::json!({});
        let held = |text| found(Verdict::Held, &[text], none());
        let not_held = |text| found(Verdict::NotHeld, &[text], none());
        let evidence = |ran| -> Vec<String> {
            put_together(ran).into_iter().flat_map(|found| found.report.evidence).collect()
        };
        assert_eq!(
            evidence(vec![
                ("a", "", held("one")),
                ("a", "", held("two")),
                ("a", "api", held(" ")),
                ("a", "api", held("three")),
                ("a", "api", held("four")),
            ]),
            ["At the root: one", "two", " ", "In api: three", "four"]
        );
        // The first check of the project is not the one that decides.
        assert_eq!(
            evidence(vec![
                ("a", "api", held("fine")),
                ("a", "api", not_held("broken")),
                ("a", "web", not_held("bad")),
            ]),
            ["In api: broken", "In web: bad"]
        );
        // The root needs no name when nothing else was looked at.
        assert_eq!(evidence(vec![("a", "", held("one")), ("a", "", held("two"))]), ["one", "two"]);
    }

    #[test]
    fn a_project_is_named_in_its_first_reason_that_says_something() {
        let failed =
            |reason: &str| found(Verdict::NoVerdict(reason.into()), &[], serde_json::json!({}));
        let verdict = |ran| put_together(ran).remove(0).report.verdict;
        assert_eq!(
            verdict(vec![
                ("a", "api", failed("")),
                ("a", "api", failed("No parser")),
                ("a", "api", failed("It stopped")),
                ("a", "web", failed("No parser")),
            ]),
            Verdict::NoVerdict("In api: No parser. It stopped. In web: No parser.".into())
        );
        // With no other reason, the project is still told.
        assert_eq!(verdict(vec![("a", "api", failed(""))]), Verdict::NoVerdict("In api: ".into()));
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
            assert_eq!(reason(errors, "a/b").as_deref(), expected, "{errors}");
        }
    }
}
