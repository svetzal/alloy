//! `assay adopt`, `assay decline` and `assay defer`: record what this codebase
//! decided about intents.
use super::Answer;
use crate::{
    json,
    words::{self, line},
};
use alloy_graph::domain::{Decision, Standing, StandingKind, commands::Command};
use alloy_workbench::{Common, Edit, Names, Session, author, key};
use anyhow::{Context, Result};
use chrono::Utc;
use serde_json::{Value, json};

/// A decision to record.
pub struct Request<'a> {
    pub decision: Decision,
    pub intents: &'a [String],
    /// Also every intent that was found held and is not decided about.
    pub held: bool,
    pub reason: Option<&'a str>,
    pub apply: bool,
}

/// Record one decision about each intent named.
pub fn run(common: &Common, request: &Request<'_>) -> Result<Answer> {
    let mut session = Session::open(common)?;
    session.needs_records()?;
    let mut intents = Names::of(&session.model).find_all(request.intents)?;
    if request.held {
        for standing in &session.codebase()?.standings {
            if standing.kind == StandingKind::HeldUnrecorded && !intents.contains(&standing.intent)
            {
                intents.push(standing.intent.clone());
            }
        }
    }
    let by = author(session.root()?)?;
    let at = Utc::now();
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
                value
            }).collect::<Vec<Value>>(),
            "unchanged": unchanged.iter().map(|standing| key(&standing.intent)).collect::<Vec<_>>(),
            "by": by,
            "applied": request.apply,
            "files": files,
        }),
    );
    let text = text(request, &by, &changed, &unchanged, &files);
    Ok(Answer::new(common.json, text, &json, session.notices())
        .planned(!files.is_empty(), request.apply))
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
        return "No check found anything held here that is not decided about.\n".into();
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
