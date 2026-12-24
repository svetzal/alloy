//! `assay check`: run the checks, show what they found, and record it.
mod entry;
mod text;

use super::Answer;
use crate::{
    checks::{self, Bench, Runner, ToJudge},
    cli::CheckArgs,
    json,
    programs::Programs,
    words::{self, count},
};
use alloy_graph::{
    DomainModel,
    domain::check::{self, Report, Run},
    ecosystems::{Project, of_all},
};
use alloy_workbench::{Common, Session, Settings, computer::Computer, key, session::NO_RECORDS};
use anyhow::{Result, bail};
use entry::{Entry, entries, exit_code};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

/// The name these observations are recorded under.
const VERIFIER: &str = concat!("assay ", env!("CARGO_PKG_VERSION"));

/// Run the checks a person asked for.
pub fn run(
    common: &Common,
    args: &CheckArgs,
    computer: &Arc<dyn Computer>,
    programs: &dyn Programs,
) -> Result<Answer> {
    let before = Session::open(common, computer)?;
    if args.apply.apply {
        before.needs_records()?;
    }
    let settings = Settings::read(&*computer.files(), before.root()?, &before.model)?;
    let projects = before.projects()?;
    let selection = checks::select(&before.model, &projects, &args.intents)?;
    let at = computer.clock().now();
    let found = Runner {
        bench: Bench {
            catalogue: &before.catalogue.folder,
            codebase: before.root()?,
            timeout: Duration::from_secs(args.limit.timeout),
            computer: computer.as_ref(),
            programs,
        },
        settings: &settings,
    }
    .run(&selection.checks)?;
    let reports: Vec<Report> = found.iter().map(|found| found.report.clone()).collect();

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
    let entries = entries(&session.model, &after, found, &selection, &projects);
    let declared = session.codebase()?.declared;
    let files = if declared {
        session.save(&draft, args.apply.apply)?.codebase
    } else {
        vec![]
    };

    let code = exit_code(&entries);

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
    text.push_str(&text::found(&entries, &selection.left_out, !args.intents.is_empty()));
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

fn entry_json(entry: &Entry) -> Value {
    let mut value = json::standing(&entry.after);
    if let Value::Object(fields) = &mut value {
        fields.insert("group".into(), entry.group.name().into());
        match &entry.why {
            Some(why) => {
                fields.insert("why".into(), why.as_str().into());
                fields.insert("looked_at_through".into(), json::through(&entry.looked_at_through))
            }
            None => {
                fields.insert("gave_verdict".into(), entry.gave_verdict.into());
                fields
                    .insert("to_judge".into(), entry.to_judge.iter().map(to_judge_json).collect());
                fields.insert("replaces".into(), json!(entry.replaces))
            }
        };
    }
    value
}

fn to_judge_json(item: &ToJudge) -> Value {
    json!({
        "text": item.text,
        "locations": item.locations.iter().map(|location| json!({
            "path": location.path,
            "line": location.line,
        })).collect::<Vec<_>>(),
    })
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
        [only] if only.is_root() && only.ecosystems.is_empty() => {
            (" for no ecosystem".into(), String::new())
        }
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
