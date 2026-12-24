//! The JSON of every command. `book/src/reference/assay.md` describes it. Fields are added to it,
//! and a change that breaks a reader raises [`VERSION`].
use alloy_graph::{
    DomainModel,
    domain::{
        CodebaseView, Decision, Doubt, FindingView, LeftOut, Measure, MeasureValue, NoRecordReason,
        ObservationView, Outcome, Standing, StandingState, WithoutRecord,
    },
};
use alloy_workbench::key;
use serde_json::{Map, Value, json};

/// The version of the shape of these reports.
const VERSION: u32 = 1;

/// A report of one command, with the fields every report has.
pub fn report(name: &str, fields: Value) -> Value {
    let mut report = Map::new();
    report.insert("report".into(), name.into());
    report.insert("version".into(), VERSION.into());
    report.insert("assay".into(), env!("CARGO_PKG_VERSION").into());
    if let Value::Object(fields) = fields {
        report.extend(fields);
    }
    Value::Object(report)
}

/// The codebase and the catalogue a report is about.
pub fn places(model: &DomainModel, codebase: &CodebaseView, working_files: bool) -> [Value; 2] {
    [
        json!({
            "name": codebase.title,
            "description": codebase.description,
            "has_records": codebase.declared,
            "revision": codebase.revision,
        }),
        json!({
            "revision": model.context().atlas_revision,
            "working_files": working_files,
        }),
    ]
}

/// A decision in a word.
pub fn decision(decision: Decision) -> &'static str {
    match decision {
        Decision::Adopted => "adopted",
        Decision::Deferred => "deferred",
        Decision::Declined => "declined",
    }
}

fn outcome(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::BorneOut => "held",
        Outcome::NotBorneOut => "not_held",
        Outcome::Undetermined => "could_not_tell",
        Outcome::DoesNotApply => "does_not_apply",
    }
}

/// Why an intent is left out, in a word.
pub fn left_out(why: LeftOut) -> &'static str {
    match why {
        LeftOut::Declined => "declined",
        LeftOut::Deferred => "deferred",
        LeftOut::DoesNotApply => "does_not_apply",
        LeftOut::Retired => "retired",
    }
}

fn state(state: StandingState) -> &'static str {
    match state {
        StandingState::IntentChanged => "intent_changed",
        StandingState::Drifted => "drifted",
        StandingState::NotHeld => "not_held",
        StandingState::HeldUnrecorded => "held_undecided",
        StandingState::Undetermined => "could_not_tell",
        StandingState::Held => "held",
        StandingState::NotChecked => "not_checked",
        StandingState::Deferred => "deferred",
        StandingState::Declined => "declined",
        StandingState::DoesNotApply => "does_not_apply",
        StandingState::NoRecord => "no_record",
    }
}

fn doubt(doubt: Doubt) -> &'static str {
    match doubt {
        Doubt::IntentChanged => "intent_changed",
        Doubt::OlderCheckCode => "older_check_code",
        Doubt::UncommittedCatalogue => "uncommitted_catalogue",
    }
}

fn measure(measure: &Measure) -> Value {
    let value = match &measure.value {
        MeasureValue::Count(count) => json!(count),
        MeasureValue::Flag(flag) => json!(flag),
        MeasureValue::Number(number) => {
            number.parse::<f64>().map_or_else(|_| json!(number), |number| json!(number))
        }
    };
    json!({"name": measure.name, "value": value})
}

fn finding(finding: &FindingView) -> Value {
    json!({
        "kind": finding.kind,
        "value": finding.value,
        "path": finding.path,
        "line": finding.line,
        "detail": finding.detail,
    })
}

fn observation(view: &ObservationView) -> Value {
    json!({
        "found": view.outcome.map(outcome),
        "by": view.by,
        "at": view.when.map(|when| format!("{when:.0}")),
        "revision": view.revision,
        "catalogue_revision": view.atlas_revision,
        "required": view.required,
        "note": view.note,
        "measures": view.measures.iter().map(measure).collect::<Vec<_>>(),
        "findings": view.findings.iter().map(finding).collect::<Vec<_>>(),
        "doubts": view.doubts().into_iter().map(doubt).collect::<Vec<_>>(),
        "pointer_notes": view.pointer_notes,
    })
}

/// An intent for the codebase that nothing is recorded about.
fn without_record(intent: &WithoutRecord) -> Value {
    json!({
        "key": key(&intent.intent),
        "title": intent.title,
        "category": intent.category,
        "why": match intent.why {
            NoRecordReason::NoCheck => "no_check",
            NoRecordReason::NoResult => "no_result",
        },
    })
}

/// The intents for the codebase that nothing is recorded about.
pub fn all_without_record(intents: &[WithoutRecord]) -> Value {
    intents.iter().map(without_record).collect()
}

/// The intents through which a part of another was looked at. The rest about each is found
/// by its key.
pub fn through(specific: &[Standing]) -> Value {
    specific
        .iter()
        .map(|standing| {
            json!({
                "key": key(&standing.intent),
                "standing": state(standing.kind.into()),
            })
        })
        .collect()
}

/// How an intent stands.
pub fn standing(standing: &Standing) -> Value {
    json!({
        "key": key(&standing.intent),
        "title": standing.title,
        "standing": state(standing.kind.into()),
        "sentence": standing.sentence(),
        "needs_recheck": standing.needs_recheck(),
        "decision": standing.stance.map(|stance| json!({
            "choice": decision(stance),
            "by": standing.decided_by,
            "on": standing.decided_on.map(|day| day.to_string()),
        })),
        "expectations": standing.expectations.iter().map(|claim| &claim.text).collect::<Vec<_>>(),
        "paths": standing.paths,
        "observation": standing.observation.as_ref().map(observation),
    })
}
