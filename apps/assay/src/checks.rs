//! Choosing the checks to run, and running them.
//!
//! A check is a program in the catalogue, or it names rules of a linter. What the
//! settings of the codebase say about such rules is for [`crate::lint`].
//!
//! A program is run from the root of the catalogue as
//! `<run> --workspace <folder> --config <json file>`, once for each project of the
//! codebase that its language starts in. [`program`] says what it is given, and what
//! its answer means.
use crate::{lint::Linters, programs::Programs};
use alloy_graph::{
    DomainModel,
    catalogue::check_program,
    domain::{
        Decision, LeftOut, NamedCheck,
        check::{Report, Verdict},
    },
    ecosystems::Project,
    files::FileGateway,
    model::NamedNode,
};
use alloy_workbench::{Names, Settings, key};
use anyhow::{Result, bail};
use std::{
    collections::BTreeSet,
    mem::discriminant,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

mod program;

pub use program::{Answered, Bench, Program, Read, ToJudge};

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
/// those of intents that [`DomainModel::left_out`] leaves out.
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
        match model.left_out(&row.iri) {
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

/// Runs the checks of a codebase.
pub struct Runner<'a> {
    /// Where the checks that are programs run, and for how long.
    pub bench: Bench<'a>,
    /// What only a person can say.
    pub settings: &'a Settings,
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

/// Do a piece of work for each of these side by side, one for each processor at a time,
/// and give what came of it in their order. A person who waits is shown how many have
/// finished.
pub fn side_by_side<T: Sync, R: Send>(
    items: &[T],
    programs: &dyn Programs,
    work: impl Fn(&T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    let (next, finished) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let done = Mutex::new(vec![]);
    let workers = thread::available_parallelism().map_or(1, usize::from).min(items.len());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        break;
                    };
                    let one = work(item);
                    if let Ok(mut done) = done.lock() {
                        done.push((index, one));
                    }
                    let finished = finished.fetch_add(1, Ordering::Relaxed) + 1;
                    programs.show_progress(finished, items.len());
                }
            });
        }
    });
    programs.clear_progress();
    let mut done = done.into_inner().map_err(|_| anyhow::anyhow!("a check could not be run"))?;
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, one)| one).collect()
}

impl Runner<'_> {
    /// Run checks side by side, and give what was found about each intent in the
    /// order of the checks.
    pub fn run(&self, checks: &[Check]) -> Result<Vec<Found>> {
        let files = self.bench.computer.files();
        let linters = Linters::of(self.bench.codebase, &*files);
        let found =
            side_by_side(checks, self.bench.programs, |check| self.one(check, &*files, &linters))?;
        Ok(by_intent(checks, found))
    }

    fn one(&self, check: &Check, files: &dyn FileGateway, linters: &Linters) -> Result<Found> {
        let answered = match &check.how {
            How::Program(run) => match check_program(files, self.bench.catalogue, run) {
                Ok(file) => {
                    let intent = key(&check.intent);
                    let program = Program {
                        run,
                        file: &file,
                        intent: Some(&intent),
                        project: &check.project,
                    };
                    let ran = self.bench.start(&program, self.settings.of(&check.intent))?;
                    self.bench.read(&program, &ran).map(|read| read.answered)
                }
                Err(reason) => Err(reason),
            },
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
        Ok(Found::new(report, answered.to_judge))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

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
}
