//! Whether the checks of the language packs find what their fixtures say.
//!
//! A check that cannot fail measures nothing. So each check of a pack has code that it
//! accepts and code that it refutes, and is tried on both. A check runs here as in a real
//! run, through [`crate::checks::Bench`]. What is compared is in [`arm`], and what a pack
//! holds in [`packs`].
mod arm;
mod packs;

use crate::{
    checks::{Bench, Program, side_by_side},
    programs::Programs,
};
use alloy_graph::{
    catalogue::check_program,
    domain::{check::Verdict, close},
    ecosystems::Project,
    files::FileGateway,
};
use alloy_workbench::computer::Computer;
use anyhow::{Context, Result, bail};
use arm::Tried;
use packs::{EntryPoint, Expectation, Expected, FixtureSet, Pack};
use serde_json::{Map, Value};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

/// What a check says of the code it looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finding {
    Held,
    NotHeld,
    NoFault,
    DoesNotApply,
    NoVerdict,
}

impl From<&Verdict> for Finding {
    fn from(verdict: &Verdict) -> Self {
        match verdict {
            Verdict::Held => Self::Held,
            Verdict::NotHeld => Self::NotHeld,
            Verdict::FoundNoFault => Self::NoFault,
            Verdict::DoesNotApply => Self::DoesNotApply,
            Verdict::NoVerdict(_) => Self::NoVerdict,
        }
    }
}

impl Finding {
    /// The finding in a word.
    pub fn name(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::NotHeld => "not_held",
            Self::NoFault => "no_fault",
            Self::DoesNotApply => "does_not_apply",
            Self::NoVerdict => "no_verdict",
        }
    }

    /// What a fixture expects. `None` when it does not say enough to tell.
    fn expected(expectation: &Expectation) -> Option<Self> {
        let fields = match expectation {
            Expectation::Refusal(_) => return Some(Self::NoVerdict),
            Expectation::Verdict(fields) => fields,
        };
        match (fields.get("applicable")?.as_bool()?, fields.get("followed")) {
            (false, _) => Some(Self::DoesNotApply),
            (true, Some(Value::Bool(true))) => Some(Self::Held),
            (true, Some(Value::Bool(false))) => Some(Self::NotHeld),
            (true, Some(Value::Null)) => Some(Self::NoFault),
            (true, _) => None,
        }
    }
}

/// One thing that has to be as the fixtures say: a check on an arm, or a check or a
/// fixture set as a whole. It is in order when it has no problems.
#[derive(Debug, Clone, Default)]
pub struct Row {
    /// The language pack.
    pub language: String,
    /// The name of the check. `None` when it is about a whole fixture set.
    pub check: Option<String>,
    /// The program, by its path in the catalogue. `None` when there is none.
    pub run: Option<String>,
    /// The fixture set. `None` when it is about the check as a whole.
    pub fixture: Option<String>,
    /// The arm of the set.
    pub arm: Option<String>,
    /// What the fixture expects the check to find.
    pub expected: Option<Finding>,
    /// What it found.
    pub found: Option<Finding>,
    /// True when two runs printed the same. `None` when there were not two.
    pub identical: Option<bool>,
    /// Everything that is wrong, in sentences.
    pub problems: Vec<String>,
}

impl Row {
    fn with_problem(self, problem: String) -> Self {
        Self {
            problems: vec![problem],
            ..self
        }
    }
}

/// What to try. An empty list leaves nothing out.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    /// The language packs.
    pub languages: &'a [String],
    /// The checks, each as its name or as `<language>/<name>`.
    pub checks: &'a [String],
}

impl Wanted<'_> {
    fn has_language(&self, language: &str) -> bool {
        self.languages.is_empty() || self.languages.iter().any(|wanted| wanted == language)
    }

    fn has(&self, language: &str, check: &str) -> bool {
        self.has_language(language)
            && (self.checks.is_empty()
                || self.checks.iter().any(|wanted| is_named(wanted, language, check)))
    }

    /// True when something of this pack is to be tried.
    fn has_some_of(&self, pack: &Pack) -> bool {
        self.has_language(&pack.language)
            && (self.checks.is_empty()
                || names(pack).iter().any(|check| self.has(&pack.language, check)))
    }

    /// Refuse a name that nothing has, so that a misspelled one is not passed over.
    fn must_be_in(&self, packs: &[Pack]) -> Result<()> {
        for language in self.languages {
            if !packs.iter().any(|pack| pack.language == *language) {
                let known: Vec<&str> = packs.iter().map(|pack| pack.language.as_str()).collect();
                bail!(
                    "no language pack '{language}' has checks or fixtures. Those that have: {}",
                    if known.is_empty() {
                        "none".into()
                    } else {
                        known.join(", ")
                    }
                );
            }
        }
        for name in self.checks {
            let known = packs
                .iter()
                .filter(|pack| self.has_language(&pack.language))
                .any(|pack| names(pack).iter().any(|check| is_named(name, &pack.language, check)));
            if !known {
                let place = match self.languages {
                    [] => "in a language pack".into(),
                    languages => format!("in the language packs named ({})", languages.join(", ")),
                };
                bail!(
                    "there is no check '{name}' {place}. Name a file in packs/LANGUAGE/checks without its extension, as NAME or as LANGUAGE/NAME"
                );
            }
        }
        Ok(())
    }
}

fn is_named(wanted: &str, language: &str, check: &str) -> bool {
    wanted == check
        || wanted.strip_prefix(language).and_then(|rest| rest.strip_prefix('/')) == Some(check)
}

/// The name of every check that a pack has, or that its fixtures name.
fn names(pack: &Pack) -> BTreeSet<&str> {
    let programs = pack.programs.iter().map(|program| program.name.as_str());
    let expected = pack.sets.iter().filter_map(|set| set.expected.as_ref().ok());
    programs
        .chain(expected.flat_map(|expected| expected.validators.keys().map(String::as_str)))
        .collect()
}

/// A check to run on an arm.
struct Trial<'a> {
    program: &'a EntryPoint,
    arm: PathBuf,
    settings: &'a Map<String, Value>,
    expectation: &'a Expectation,
}

/// A row, and what to run to complete it. Nothing is run when it is known already.
struct Planned<'a> {
    row: Row,
    trial: Option<Trial<'a>>,
}

impl From<Row> for Planned<'_> {
    fn from(row: Row) -> Self {
        Self { row, trial: None }
    }
}

/// Every row of a pack, by fixture set, then by check and by arm. After those, each check
/// whose fixtures do not prove it, when all of them can be read.
fn plan<'a>(files: &dyn FileGateway, pack: &'a Pack, wanted: &Wanted<'_>) -> Vec<Planned<'a>> {
    let mut planned = vec![];
    for set in &pack.sets {
        match &set.expected {
            Ok(expected) => planned.extend(rows_of_set(files, pack, set, expected, wanted)),
            Err(why) => planned.push(
                Row {
                    language: pack.language.clone(),
                    fixture: Some(set.name.clone()),
                    ..Row::default()
                }
                .with_problem(format!("{} cannot be read: {}", set.file, close(why)))
                .into(),
            ),
        }
    }
    if pack.sets.iter().any(|set| set.expected.is_err()) {
        // What cannot be read can be what proves a check.
        return planned;
    }
    for program in pack.programs.iter().filter(|program| wanted.has(&pack.language, &program.name))
    {
        // An arm that is not there proves nothing.
        let expected: Vec<Option<Finding>> = planned
            .iter()
            .filter(|planned| planned.trial.is_some())
            .filter(|planned| planned.row.run.as_ref() == Some(&program.run))
            .map(|planned| planned.row.expected)
            .collect();
        planned.extend(not_proven(&pack.language, &expected).map(|problem| {
            let row = Row {
                language: pack.language.clone(),
                check: Some(program.name.clone()),
                run: Some(program.run.clone()),
                ..Row::default()
            };
            row.with_problem(problem).into()
        }));
    }
    planned
}

fn rows_of_set<'a>(
    files: &dyn FileGateway,
    pack: &'a Pack,
    set: &'a FixtureSet,
    expected: &'a Expected,
    wanted: &Wanted<'_>,
) -> Vec<Planned<'a>> {
    let mut planned = vec![];
    for (name, arms) in &expected.validators {
        if !wanted.has(&pack.language, name) {
            continue;
        }
        let row = Row {
            language: pack.language.clone(),
            check: Some(name.clone()),
            fixture: Some(set.name.clone()),
            ..Row::default()
        };
        let mut programs = pack.programs.iter().filter(|program| program.name == *name).peekable();
        if programs.peek().is_none() {
            let problem = format!(
                "{} names this check, and packs/{}/checks has no executable file of that name.",
                set.file, pack.language
            );
            planned.push(row.with_problem(problem).into());
            continue;
        }
        for program in programs {
            for (arm, expectation) in arms {
                let row = Row {
                    run: Some(program.run.clone()),
                    arm: Some(arm.clone()),
                    expected: Finding::expected(expectation),
                    ..row.clone()
                };
                let folder = set.folder.join(arm);
                planned.push(if files.is_folder(&folder) {
                    let trial = Some(Trial {
                        program,
                        arm: folder,
                        settings: &expected.check_config,
                        expectation,
                    });
                    Planned { row, trial }
                } else {
                    let problem = format!("{} names this arm, and it has no folder.", set.file);
                    row.with_problem(problem).into()
                });
            }
        }
    }
    planned
}

/// Why the arms that a check is tried on do not prove it, from what each expects.
fn not_proven(language: &str, expected: &[Option<Finding>]) -> Option<String> {
    let expects =
        |findings: &[Finding]| expected.iter().flatten().any(|one| findings.contains(one));
    let accepts = expects(&[Finding::Held, Finding::NoFault]);
    let refutes = expects(&[Finding::NotHeld]);
    let missing = match (accepts, refutes) {
        (true, true) => return None,
        _ if expected.is_empty() => {
            return Some(format!(
                "It has no fixtures. Name it in an expected.json in a folder of packs/{language}/fixtures, with an arm that it accepts and one that it refutes."
            ));
        }
        (false, true) => "accepts, with \"followed\" as true or null",
        (true, false) => "refutes, with \"followed\" as false",
        (false, false) => {
            "accepts, with \"followed\" as true or null, and one that it refutes, with \"followed\" as false"
        }
    };
    Some(format!(
        "Its fixtures do not prove that it can both pass and fail. Add an arm that it {missing}."
    ))
}

/// What came of trying the checks.
#[derive(Debug)]
pub struct Calibration {
    /// Every row, in an order that does not depend on how long a check took.
    pub rows: Vec<Row>,
    /// How many programs were looked at.
    pub checks: usize,
    /// How many language packs were looked at.
    pub packs: usize,
}

/// Try the checks of the language packs of a catalogue on their fixtures, side by side.
pub fn calibrate(
    catalogue: &Path,
    wanted: &Wanted<'_>,
    timeout: Duration,
    computer: &dyn Computer,
    programs: &dyn Programs,
) -> Result<Calibration> {
    let files = computer.files();
    let mut packs = packs::read(&*files, catalogue)?;
    wanted.must_be_in(&packs)?;
    packs.retain(|pack| wanted.has_some_of(pack));
    let planned: Vec<Planned<'_>> =
        packs.iter().flat_map(|pack| plan(&*files, pack, wanted)).collect();
    let rows = side_by_side(&planned, programs, |Planned { row, trial }| {
        let Some(trial) = trial else {
            return Ok(row.clone());
        };
        // In full, as the root of a codebase is.
        let codebase = files
            .resolve(&trial.arm)
            .with_context(|| format!("the folder {} cannot be read", trial.arm.display()))?;
        let bench = Bench {
            catalogue,
            codebase: &codebase,
            timeout,
            computer,
            programs,
        };
        let tried = run(&*files, &bench, trial)?;
        Ok(Row {
            found: Some(tried.found),
            identical: tried.identical,
            problems: tried.problems,
            ..row.clone()
        })
    })?;
    Ok(Calibration {
        rows,
        checks: packs
            .iter()
            .flat_map(|pack| pack.programs.iter().map(move |program| (pack, program)))
            .filter(|(pack, program)| wanted.has(&pack.language, &program.name))
            .count(),
        packs: packs.len(),
    })
}

fn run(files: &dyn FileGateway, bench: &Bench<'_>, trial: &Trial<'_>) -> Result<Tried> {
    let run = &trial.program.run;
    match check_program(files, bench.catalogue, run) {
        Ok(file) => {
            let program = Program {
                run,
                file: &file,
                intent: None,
                project: &Project::at_root(BTreeSet::new()),
            };
            arm::try_on(bench, &program, trial.settings, trial.expectation)
        }
        Err(why) => Ok(Tried {
            found: Finding::NoVerdict,
            identical: None,
            problems: vec![close(&why)],
        }),
    }
}
