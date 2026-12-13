//! `assay check`: run the checks, show what they found, and record it.
use super::Answer;
use crate::{
    checks::{self, Progress, Runner, Selection},
    cli::CheckArgs,
    json,
    words::{self, count, line},
};
use alloy_graph::{
    DomainModel,
    domain::{
        Decision, LeftOut, Outcome, Standing,
        check::{self, Report, Run, Verdict},
    },
    ecosystems::{Project, of_all},
};
use alloy_workbench::{Common, Session, Settings, key, session::NO_RECORDS};
use anyhow::{Result, bail};
use chrono::Utc;
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};

/// The name these observations are recorded under.
const VERIFIER: &str = concat!("assay ", env!("CARGO_PKG_VERSION"));

/// What was found, put beside what was decided. The first matters most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    AdoptedNotHeld,
    AdoptedCouldNotTell,
    AdoptedNotChecked,
    UndecidedNotHeld,
    UndecidedCouldNotTell,
    UndecidedHeld,
    AdoptedHeld,
    DoesNotApply,
    SetAside,
}

impl Group {
    const ALL: [Self; 9] = [
        Self::AdoptedNotHeld,
        Self::AdoptedCouldNotTell,
        Self::AdoptedNotChecked,
        Self::UndecidedNotHeld,
        Self::UndecidedCouldNotTell,
        Self::UndecidedHeld,
        Self::AdoptedHeld,
        Self::DoesNotApply,
        Self::SetAside,
    ];

    /// The group of an intent that was checked.
    fn of(standing: &Standing, found: Outcome) -> Self {
        match (standing.stance, found) {
            (Some(Decision::Declined | Decision::Deferred), _) => Self::SetAside,
            (_, Outcome::DoesNotApply) => Self::DoesNotApply,
            (Some(Decision::Adopted), Outcome::NotBorneOut) => Self::AdoptedNotHeld,
            (Some(Decision::Adopted), Outcome::Undetermined) => Self::AdoptedCouldNotTell,
            (Some(Decision::Adopted), Outcome::BorneOut) => Self::AdoptedHeld,
            (None, Outcome::NotBorneOut) => Self::UndecidedNotHeld,
            (None, Outcome::Undetermined) => Self::UndecidedCouldNotTell,
            (None, Outcome::BorneOut) => Self::UndecidedHeld,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::AdoptedNotHeld => "Adopted, and not held",
            Self::AdoptedCouldNotTell => "Adopted, and the check could not tell",
            Self::AdoptedNotChecked => "Adopted, with no check for this codebase: nobody looked",
            Self::UndecidedNotHeld => "Not decided, and not held",
            Self::UndecidedCouldNotTell => "Not decided, and the check could not tell",
            Self::UndecidedHeld => "Not decided, and held",
            Self::AdoptedHeld => "Adopted, and held",
            Self::DoesNotApply => "Does not apply here",
            Self::SetAside => "Declined or put off, and checked because you named it",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::AdoptedNotHeld => "adopted_not_held",
            Self::AdoptedCouldNotTell => "adopted_could_not_tell",
            Self::AdoptedNotChecked => "adopted_not_checked",
            Self::UndecidedNotHeld => "undecided_not_held",
            Self::UndecidedCouldNotTell => "undecided_could_not_tell",
            Self::UndecidedHeld => "undecided_held",
            Self::AdoptedHeld => "adopted_held",
            Self::DoesNotApply => "does_not_apply",
            Self::SetAside => "set_aside",
        }
    }
}

/// One intent in the report.
struct Entry {
    group: Group,
    /// False when the check could not do its work, so it says nothing.
    gave_verdict: bool,
    /// How it stands with what was found recorded.
    after: Standing,
    /// The earlier observation, in a sentence.
    replaces: Option<String>,
    /// Why nobody looked, when nobody did.
    why: Option<String>,
}

impl Entry {
    /// What this intent makes the exit code. A check that found nothing wrong
    /// and cannot show that the intent is held did its work, so it is no reason
    /// to fail a build.
    fn code(&self) -> u8 {
        match self.group {
            Group::AdoptedNotHeld => 1,
            Group::AdoptedCouldNotTell if !self.gave_verdict => 2,
            _ => 0,
        }
    }
}

/// Run the checks a person asked for.
pub fn run(common: &Common, args: &CheckArgs) -> Result<Answer> {
    let before = Session::open(common)?;
    if args.apply.apply {
        before.needs_records()?;
    }
    let settings = Settings::read(before.root()?, &before.model)?;
    let projects = before.projects()?;
    let selection = checks::select(&before.model, &projects, &args.intents)?;
    let progress = Progress::new(selection.checks.len());
    let at = Utc::now();
    let reports = Runner {
        catalogue: &before.catalogue.folder,
        codebase: before.root()?,
        settings: &settings,
        timeout: Duration::from_secs(args.timeout),
    }
    .run(&selection.checks, |done| progress.at(done));
    progress.finish();
    let reports = reports?;

    // What was found is recorded against the files that were looked at.
    let mut session = before.again()?;
    let mut notices = session.notices();
    if stands(&session.model) != stands(&before.model) {
        const CHANGED: &str = "the codebase or the catalogue changed while the checks ran, so there is no telling which files they looked at";
        if args.apply.apply {
            bail!(
                "{CHANGED}. Nothing was written. Run it again when nothing else is changing them"
            );
        }
        notices.push(format!("{}{}.", CHANGED[..1].to_uppercase(), &CHANGED[1..]));
    }
    let run = Run {
        by: VERIFIER.into(),
        at,
    };
    let (draft, summary) = check::draft(&reports, &session.model, &run)?;
    let after = session.model.with_draft(&draft);
    let without_record = after.without_record(&projects);
    let entries = entries(&session.model, &after, &reports, &selection);
    let declared = session.codebase()?.declared;
    let files = if declared {
        session.save(&draft, args.apply.apply)?.codebase
    } else {
        vec![]
    };

    let codes: BTreeSet<u8> = entries.iter().map(Entry::code).collect();
    // An intent that is not held is known not to be. It decides before one
    // whose check gave no verdict.
    let code = [1, 2].into_iter().find(|code| codes.contains(code)).unwrap_or(0);

    let [codebase, catalogue] =
        json::places(&session.model, session.codebase()?, session.catalogue.is_working_files());
    let json = json::report(
        "check",
        json!({
            "codebase": codebase,
            "catalogue": catalogue,
            "ecosystems": of_all(&projects),
            "projects": projects.iter().map(|project| json!({
                "folder": project.place(),
                "ecosystems": project.ecosystems,
            })).collect::<Vec<_>>(),
            "intents": entries.iter().filter(|entry| entry.why.is_none()).map(entry_json).collect::<Vec<_>>(),
            "not_checked": entries.iter().filter(|entry| entry.why.is_some()).map(entry_json).collect::<Vec<_>>(),
            "left_out": selection.left_out.iter().map(|(intent, why)| json!({
                "key": key(intent),
                "title": session.model.title(intent),
                "why": json::left_out(*why),
            })).collect::<Vec<_>>(),
            "no_record": json::all_without_record(&without_record),
            "applied": args.apply.apply,
            "files": files,
            "exit_code": code,
        }),
    );
    let mut text = heading(&session, &projects, reports.len())?;
    text.push_str(&list(&entries));
    text.push_str(&left_out(&session.model, &selection));
    if !reports.is_empty() && declared {
        let what = format!(
            "{}, {} in place of an earlier one",
            count(summary.observations, "observation", "observations"),
            summary.replaced
        );
        text.push_str(&if args.apply.apply {
            format!("\nRecorded {what}. Wrote {}.\n", files.join(", "))
        } else {
            format!("\nWould record {what}, in {}.\n", files.join(", "))
        });
    }
    text.push_str(&words::count_without_record(&without_record));
    let mut answer = Answer::new(common.json, text, &json, notices);
    if !declared {
        answer.notices.push(format!("Nothing can be recorded: {NO_RECORDS}"));
    }
    answer.code = code;
    Ok(answer.planned(declared && !files.is_empty(), args.apply.apply))
}

/// Where the codebase and the catalogue stand, as far as a run depends on it.
fn stands(model: &DomainModel) -> impl PartialEq {
    let context = model.context();
    let codebase = context.codebase.as_ref();
    (
        codebase.map(|codebase| (codebase.revision.clone(), codebase.fingerprint.clone())),
        context.atlas_revision.clone(),
        context.atlas_fingerprint.clone(),
    )
}

fn entries(
    before: &DomainModel,
    after: &DomainModel,
    reports: &[Report],
    selection: &Selection,
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = reports
        .iter()
        .filter_map(|report| {
            let standing = after.standing(&report.intent)?;
            Some(Entry {
                group: Group::of(&standing, report.verdict.outcome()),
                gave_verdict: !matches!(report.verdict, Verdict::NoVerdict(_)),
                after: standing,
                replaces: before
                    .standing(&report.intent)
                    .and_then(|standing| standing.observation)
                    .map(|observation| observation.sentence()),
                why: None,
            })
        })
        .collect();
    entries.extend(selection.not_checked.iter().filter_map(|(intent, why)| {
        Some(Entry {
            group: Group::AdoptedNotChecked,
            gave_verdict: false,
            after: after.standing(intent)?,
            replaces: None,
            why: Some(why.clone()),
        })
    }));
    entries.sort_by_key(|entry| (entry.group, key(&entry.after.intent)));
    entries
}

fn entry_json(entry: &Entry) -> Value {
    let mut value = json::standing(&entry.after);
    if let Value::Object(fields) = &mut value {
        fields.insert("group".into(), entry.group.name().into());
        match &entry.why {
            Some(why) => fields.insert("why".into(), why.as_str().into()),
            None => {
                fields.insert("gave_verdict".into(), entry.gave_verdict.into());
                fields.insert("replaces".into(), json!(entry.replaces))
            }
        };
    }
    value
}

fn heading(session: &Session, projects: &[Project], checked: usize) -> Result<String> {
    let codebase = session.codebase()?;
    let place = |revision: Option<&alloy_graph::Revision>| {
        revision.map_or_else(|| "with no git history".into(), alloy_graph::Revision::words)
    };
    let names = |project: &Project| {
        project.ecosystems.iter().map(String::as_str).collect::<Vec<_>>().join(", ")
    };
    // One project at the root is all of the codebase, so its folder says
    // nothing.
    let (written_in, folders) = match projects {
        [only] if only.is_root() => (format!(" for {}", names(only)), String::new()),
        projects => {
            let line = |project: &Project| {
                let folder = if project.is_root() {
                    "The root".into()
                } else {
                    project.place()
                };
                format!("  {folder}: {}\n", names(project))
            };
            let lines: String = projects.iter().map(line).collect();
            (String::new(), format!("Looked in:\n{lines}"))
        }
    };
    Ok(format!(
        "{}\nChecked {}{written_in}, {}.\nThe catalogue was {}.\n{folders}",
        codebase.title,
        count(checked, "intent", "intents"),
        place(codebase.revision.as_ref()),
        place(session.model.context().atlas_revision.as_ref()),
    ))
}

fn list(entries: &[Entry]) -> String {
    let mut text = String::new();
    for group in Group::ALL {
        let of_group: Vec<&Entry> = entries.iter().filter(|entry| entry.group == group).collect();
        if of_group.is_empty() {
            continue;
        }
        text.push_str(&format!("\n{} ({})\n", group.heading(), of_group.len()));
        for entry in of_group {
            text.push_str(&one(entry));
        }
    }
    text
}

fn one(entry: &Entry) -> String {
    let standing = &entry.after;
    let mut text = words::heading(standing);
    let observation = standing.observation.as_ref();
    if let Some(why) = &entry.why {
        text.push_str(&line(why));
        // A person may have looked, or a tool that no longer does.
        if let Some(observation) = observation {
            text.push_str(&line(&format!("Earlier: {}", observation.sentence())));
        }
        return text;
    }
    let Some(observation) = observation else {
        return text;
    };
    let settled = matches!(entry.group, Group::AdoptedHeld | Group::UndecidedHeld);
    if let Some(note) = observation.note.as_ref().filter(|_| !settled) {
        text.push_str(&line(&if entry.gave_verdict {
            note.clone()
        } else {
            format!("No verdict. {note}")
        }));
    }
    if let Some(measures) = observation.measures_brief().filter(|_| !settled) {
        text.push_str(&line(&format!("Counted {measures}.")));
    }
    for finding in words::findings(observation, false) {
        text.push_str(&line(&format!("  {finding}")));
    }
    if let Some(replaces) = &entry.replaces {
        text.push_str(&line(&format!("Replaces: {replaces}")));
    }
    text
}

fn left_out(model: &DomainModel, selection: &Selection) -> String {
    if selection.left_out.is_empty() {
        return String::new();
    }
    let mut text = format!("\nNot checked ({})\n", selection.left_out.len());
    for (intent, why) in &selection.left_out {
        let why = match why {
            LeftOut::Declined => "This codebase decided against it.",
            LeftOut::Deferred => "Put off for later.",
            LeftOut::DoesNotApply => "A person found that it does not apply here.",
        };
        text.push_str(&format!("  {}\n    {}\n    {why}\n", model.title(intent), key(intent)));
    }
    text
}
