//! `assay status`: how each intent stands, from the records alone.
use super::Answer;
use crate::{
    json,
    words::{self, count, line},
};
use alloy_graph::domain::{CodebaseView, Standing, StandingGroup};
use alloy_workbench::{Common, Session, computer::Computer, session::NO_RECORDS};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;

/// Show every intent with a record here, and how many more are for this
/// codebase. With `all`, those are listed too.
pub fn run(common: &Common, all: bool, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let session = Session::open(common, computer)?;
    let codebase = session.codebase()?;
    let [about, catalogue] =
        json::places(&session.model, codebase, session.catalogue.is_working_files());
    let intents: Vec<Value> = codebase
        .standings
        .iter()
        .map(|standing| {
            let mut value = json::standing(standing);
            value["group"] = match standing.group() {
                StandingGroup::NeedsAttention => "needs_attention",
                StandingGroup::Held => "held",
                StandingGroup::Planned => "not_checked",
                StandingGroup::SetAside => "set_aside",
                StandingGroup::DoesNotApply => "does_not_apply",
            }
            .into();
            value
        })
        .collect();
    let mut notices = session.notices();
    // How each intent stands can be read whatever the codebase is written in.
    let without_record = match session.projects() {
        Ok(projects) => Some(session.model.without_record(&projects)),
        Err(error) => {
            let error = anyhow::Error::from(error);
            notices
                .push(format!("Which other intents are for this codebase is not known: {error:#}"));
            None
        }
    };
    let json = json::report(
        "status",
        json!({
            "codebase": about,
            "catalogue": catalogue,
            "intents": intents,
            "no_record": without_record.as_deref().map(json::all_without_record),
        }),
    );
    if !codebase.declared {
        notices.push(format!("Nothing is recorded: {NO_RECORDS}"));
    }
    let mut text = text(codebase);
    let without_record = without_record.unwrap_or_default();
    text.push_str(&if all {
        words::list_without_record(&without_record)
    } else {
        words::count_without_record(&without_record)
    });
    Ok(Answer::new(common.json, text, &json, notices))
}

fn text(codebase: &CodebaseView) -> String {
    let mut text = format!("{}\n", codebase.title);
    if let Some(description) = &codebase.description {
        text.push_str(&format!("{description}\n"));
    }
    let mut group = None;
    for standing in &codebase.standings {
        if group != Some(standing.group()) {
            group = Some(standing.group());
            let size = codebase.standings.iter().filter(|other| other.group() == standing.group());
            text.push_str(&format!("\n{} ({})\n", standing.group().heading(), size.count()));
        }
        text.push_str(&one(standing));
    }
    if codebase.standings.is_empty() {
        text.push_str("Nothing is recorded about any intent here yet.\n");
    }
    text
}

fn one(standing: &Standing) -> String {
    let mut sentence = standing.sentence();
    if standing.needs_recheck() {
        sentence.push_str(" Checked with older check code.");
    }
    let mut text = words::heading(standing) + &line(&sentence);
    if let Some(decided) = &standing.decided {
        text.push_str(&line(decided));
    }
    text.push_str(&words::own_terms(standing));
    if let Some(latest) = &standing.observation {
        let mut sentence = latest.sentence();
        if !latest.findings.is_empty() {
            sentence
                .push_str(&format!(" {}.", count(latest.findings.len(), "finding", "findings")));
        }
        text.push_str(&line(&sentence));
        if let Some(measures) = latest.measures_brief() {
            text.push_str(&line(&format!("Counted {measures}.")));
        }
        if let Some(note) = latest.note.as_ref().filter(|_| latest.explains()) {
            text.push_str(&line(note));
        }
        for note in &latest.pointer_notes {
            text.push_str(&line(note));
        }
    }
    text
}
