//! `assay status`: how each intent stands, from the records alone.
use super::Answer;
use crate::{
    cli::Common,
    json,
    session::{NO_RECORDS, Session},
    words::{self, count, line},
};
use alloy_graph::domain::{CodebaseView, Standing, StandingGroup};
use anyhow::Result;
use serde_json::{Value, json};

/// Show every intent with a record here.
pub fn run(common: &Common) -> Result<Answer> {
    let session = Session::open(common)?;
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
    let json = json::report(
        "status",
        json!({"codebase": about, "catalogue": catalogue, "intents": intents}),
    );
    let mut notices = session.notices();
    if !codebase.declared {
        notices.push(format!("Nothing is recorded: {NO_RECORDS}"));
    }
    Ok(Answer::new(common.json, text(codebase), &json, notices))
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
