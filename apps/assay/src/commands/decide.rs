//! `assay adopt`, `assay decline` and `assay defer`: record what this codebase
//! decided about intents.
use super::Answer;
use crate::{
    json,
    words::{self, count, line},
};
use alloy_graph::{
    Error,
    domain::{Decision, Standing, Undecided, close, commands::Command, humanise},
    ecosystems::Project,
};
use alloy_workbench::{Common, Edit, Names, Session, computer::Computer, key};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::Arc};

/// What to do once every intent is adopted.
const NEXT: &str = "
Next:
  assay check    see which of them the code holds
  smelt write    see the guidance for coding agents
";

/// A decision to record.
pub struct Request<'a> {
    pub decision: Decision,
    pub intents: &'a [String],
    /// Also every intent that was found held and is not decided about, as
    /// [`alloy_graph::DomainModel::held_undecided`] says.
    pub held: bool,
    /// Also every intent for this codebase that is not decided about.
    pub all: bool,
    pub reason: Option<&'a str>,
    pub apply: bool,
}

/// Record one decision about each intent named.
pub fn run(common: &Common, request: &Request<'_>, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let mut session = Session::open(common, computer)?;
    session.needs_records()?;
    let mut intents = Names::of(&session.model).find_all(request.intents)?;
    if request.held {
        for standing in session.model.held_undecided() {
            if !intents.contains(&standing.intent) {
                intents.push(standing.intent.clone());
            }
        }
    }
    let mut notices = session.notices();
    let mut recognized = true;
    let undecided = if request.all {
        let (projects, notice) = projects(&session)?;
        recognized = notice.is_none();
        notices.extend(notice);
        session.model.undecided(&projects)
    } else {
        vec![]
    };
    intents.extend(undecided.iter().map(|one| one.intent.clone()));
    let by = session.author()?;
    let at = computer.clock().now();
    let mut edit = Edit::new(&session.model);
    let (mut changed, mut unchanged) = (vec![], vec![]);
    for intent in intents {
        let Some(before) = edit.model.standing(&intent) else {
            continue;
        };
        if before.stance == Some(request.decision) && request.reason.is_none() {
            unchanged.push(before);
            continue;
        }
        let command = Command::TakeStance {
            intent: intent.clone(),
            stance: request.decision,
            reason: request.reason.map(str::to_owned),
            by: by.clone(),
            at,
        };
        edit.make(&command).with_context(|| key(&intent))?;
        if let Some(after) = edit.model.standing(&intent) {
            changed.push((before, after));
        }
    }
    let files = session.save(&edit.draft, request.apply)?.codebase;
    let json = json::report(
        json::decision(request.decision),
        json!({
            "changed": changed.iter().map(|(before, after)| {
                let mut value = json::standing(after);
                value["before"] = before.sentence().into();
                value["no_longer_expected"] = no_longer_expected(before, after).into();
                value
            }).collect::<Vec<Value>>(),
            "unchanged": unchanged.iter().map(|standing| key(&standing.intent)).collect::<Vec<_>>(),
            "by": by,
            "applied": request.apply,
            "files": files,
        }),
    );
    let text = if request.all {
        let mut text = text_of_all(request, &by, &undecided, &files);
        // Neither can say anything before the language is known.
        if request.apply && recognized && !undecided.is_empty() {
            text.push_str(NEXT);
        }
        text
    } else {
        text(request, &by, &changed, &unchanged, &files)
    };
    Ok(Answer::new(common.json, text, &json, notices).planned(!files.is_empty(), request.apply))
}

/// What the codebase expected of an intent before a decision and not after it.
fn no_longer_expected<'a>(before: &'a Standing, after: &Standing) -> Vec<&'a str> {
    before
        .expectations
        .iter()
        .map(|claim| claim.text.as_str())
        .filter(|text| !after.expectations.iter().any(|claim| claim.text == *text))
        .collect()
}

/// The projects of the codebase. When nothing says what it is written in, it is
/// one project with no ecosystem, which only the general intents are for, and
/// there is something to tell the person.
fn projects(session: &Session) -> Result<(Vec<Project>, Option<String>)> {
    session.projects().map(|projects| (projects, None)).or_else(|error| {
        match error.downcast_ref::<Error>() {
            Some(Error::NotRecognized(why)) => Ok((
                vec![Project::at_root(BTreeSet::new())],
                Some(format!(
                    "Only the general intents are here: {why}. When there is no code yet, add the file that starts it, such as Cargo.toml or mix.exs, and run this again for the intents of its language."
                )),
            )),
            _ => Err(error),
        }
    })
}

/// What is said about every intent that was not decided about. There can be more
/// than a hundred, so each has only its title and its key.
fn text_of_all(
    request: &Request<'_>,
    by: &str,
    undecided: &[Undecided],
    files: &[String],
) -> String {
    let total = count(undecided.len(), "intent", "intents");
    let checked = match (undecided.len(), undecided.iter().filter(|one| one.has_check).count()) {
        (0, _) => {
            return "Nothing is left to adopt. Each intent for this codebase has a decision, or a person said that it does not apply.\n".into();
        }
        (1, 0) => "It has no check here.".into(),
        (1, _) => "It has a check here.".into(),
        (_, 0) => "None has a check here.".into(),
        (_, 1) => "1 has a check here.".into(),
        (_, checked) => format!("{checked} have a check here."),
    };
    let mut text = format!(
        "{} {total}, as decided by {by}. {checked}\n",
        if request.apply {
            "Adopted"
        } else {
            "Would adopt"
        }
    );
    if let Some(reason) = request.reason {
        text.push_str(&format!("Reason for each: {}\n", reason.trim()));
    }
    if !request.apply {
        for category in undecided.chunk_by(|a, b| a.category == b.category) {
            let name = category[0].category.as_deref().map_or("No category".into(), humanise);
            text.push_str(&format!("\n{name} ({})\n", category.len()));
            for one in category {
                text.push_str(&format!("  {}\n    {}\n", one.title, key(&one.intent)));
            }
        }
        // The first line is out of sight after a long list.
        text.push_str(&format!("\n{total} in all.\n"));
    }
    text.push_str(
        "To turn one down, now or later: assay decline KEY --reason \"Why it does not fit\" --apply\n",
    );
    text.push_str(&words::files(files, request.apply));
    text
}

fn text(
    request: &Request<'_>,
    by: &str,
    changed: &[(Standing, Standing)],
    unchanged: &[Standing],
    files: &[String],
) -> String {
    let (did, would) = match request.decision {
        Decision::Adopted => ("Adopted", "Would adopt"),
        Decision::Declined => ("Declined", "Would decline"),
        Decision::Deferred => ("Put off", "Would put off"),
    };
    let mut text = String::new();
    if changed.is_empty() && unchanged.is_empty() {
        return "There is nothing to adopt. No check found an intent held here that is not decided about and that should still guide work.\n".into();
    }
    if !changed.is_empty() {
        text.push_str(&format!(
            "{}, as decided by {by}:\n",
            if request.apply { did } else { would }
        ));
    }
    for (before, after) in changed {
        text.push_str(&words::heading(after));
        text.push_str(&line(&format!("Before: {}", before.sentence())));
        text.push_str(&line(&format!("After:  {}", after.sentence())));
        if let Some(reason) = request.reason {
            text.push_str(&line(&format!("Reason: {}", reason.trim())));
        }
        for expectation in no_longer_expected(before, after) {
            text.push_str(&line(&format!("No longer expected here: {}", close(expectation))));
        }
    }
    for standing in unchanged {
        text.push_str(&format!(
            "{} is already {}.\n",
            key(&standing.intent),
            json::decision(request.decision)
        ));
    }
    text.push_str(&words::files(files, request.apply));
    text
}
