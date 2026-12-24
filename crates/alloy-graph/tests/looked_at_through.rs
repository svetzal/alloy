//! The specific intents through which a part of a general one was looked at.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, GraphStore, Inputs,
    domain::{
        Decision, Outcome, StandingKind,
        check::{Verdict, draft},
        commands::{Command, stage},
    },
    ecosystems::Project,
    files::MemoryFiles,
    model::NamedNode,
    vocab::{self, Kind},
};
use common::{environment_on, project};
use serde_json::json;
use std::path::Path;

const GENERAL: &str = "team/isolate";

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn specializes(key: &str) -> String {
    format!("relations = [{{ type = \"specializes\", target = \"{key}\" }}]")
}

/// The model of a catalogue of these records, and a codebase with no records.
fn model_of(records: &[(&str, &str)]) -> DomainModel {
    let files = MemoryFiles::new(records.iter().map(|(key, text)| {
        (
            format!("/world/atlas/intents/{key}.toml"),
            format!("title = \"{key}\"\n{text}\n"),
        )
    }));
    files.put_folder("/world/sample");
    let inputs = Inputs {
        atlas: Some("/world/atlas".into()),
        editable: false,
        repository: Some(Path::new("/world/sample").into()),
    };
    GraphStore::build(&inputs, environment_on(&files)).unwrap().domain().unwrap()
}

fn after(model: &DomainModel, command: &Command) -> DomainModel {
    let mut draft = Draft::default();
    stage(command, model, &common::ids(3), &mut draft).unwrap();
    model.with_draft(&draft)
}

fn decided(model: &DomainModel, key: &str, stance: Decision) -> DomainModel {
    let command = Command::TakeStance {
        intent: intent(key),
        stance,
        reason: Some("Because.".into()),
        by: "Robin Example".into(),
        at: "2026-12-04T12:00:00Z".parse().unwrap(),
    };
    after(model, &command)
}

/// The model after a person looked at an intent.
fn seen(model: &DomainModel, key: &str, outcome: Outcome) -> DomainModel {
    let command = Command::RecordObservation {
        intent: intent(key),
        outcome,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Robin Example".into(),
        at: "2026-12-04T12:00:00Z".parse().unwrap(),
    };
    after(model, &command)
}

/// The model after a check of each of these intents.
fn checked(model: &DomainModel, found: &[(&str, Verdict)]) -> DomainModel {
    let reports: Vec<_> = found
        .iter()
        .map(|(key, verdict)| common::found(key, verdict.clone(), json!({})))
        .collect();
    let (draft, _) = draft(&reports, model, &common::run(4)).unwrap();
    model.with_draft(&draft)
}

/// The keys of what the general intent was looked at through, and how each stands.
fn through(model: &DomainModel, projects: &[Project]) -> Vec<(String, StandingKind)> {
    model
        .looked_at_through(&intent(GENERAL), projects)
        .into_iter()
        .map(|standing| (vocab::key(&standing.intent, Kind::Intent).unwrap(), standing.kind))
        .collect()
}

fn keys(model: &DomainModel, projects: &[Project]) -> Vec<String> {
    through(model, projects).into_iter().map(|(key, _)| key).collect()
}

fn rust() -> [Project; 1] {
    [project("", &["rust"])]
}

/// A general intent, and one for Rust that specializes it.
fn general_and_rust() -> DomainModel {
    model_of(&[(GENERAL, ""), ("team/rust/isolate", &specializes(GENERAL))])
}

#[test]
fn a_general_intent_names_what_was_checked_and_stands_as_it_did() {
    let model = decided(&general_and_rust(), GENERAL, Decision::Adopted);
    // Nobody looked at the specific intent yet.
    assert_eq!(through(&model, &rust()), []);
    let adopted = decided(&model, "team/rust/isolate", Decision::Adopted);
    assert_eq!(through(&adopted, &rust()), []);

    let model = checked(&adopted, &[("team/rust/isolate", Verdict::Held)]);
    assert_eq!(through(&model, &rust()), [("team/rust/isolate".to_owned(), StandingKind::Held)]);
    let general = model.standing(&intent(GENERAL)).unwrap();
    assert_eq!(general.kind, StandingKind::NotObserved);
}

#[test]
fn faults_come_first_and_what_is_held_comes_last() {
    let part = specializes(GENERAL);
    let model = model_of(&[
        (GENERAL, ""),
        ("team/rust/a-held", &part),
        ("team/rust/b-undecided", &part),
        ("team/rust/c-unsure", &part),
        ("team/rust/d-fault", &part),
        ("team/rust/e-drifted", &part),
        ("team/rust/f-fault", &part),
    ]);
    let model = decided(&model, "team/rust/a-held", Decision::Adopted);
    let model = checked(&model, &[("team/rust/e-drifted", Verdict::Held)]);
    let model = checked(
        &model,
        &[
            ("team/rust/a-held", Verdict::Held),
            ("team/rust/b-undecided", Verdict::Held),
            ("team/rust/c-unsure", Verdict::FoundNoFault),
            ("team/rust/d-fault", Verdict::NotHeld),
            ("team/rust/e-drifted", Verdict::NotHeld),
            ("team/rust/f-fault", Verdict::NotHeld),
        ],
    );
    assert_eq!(
        through(&model, &rust()),
        [
            ("team/rust/e-drifted".to_owned(), StandingKind::NotHeld { drifted: true }),
            ("team/rust/d-fault".into(), StandingKind::NotHeld { drifted: false }),
            ("team/rust/f-fault".into(), StandingKind::NotHeld { drifted: false }),
            ("team/rust/c-unsure".into(), StandingKind::Undetermined),
            ("team/rust/b-undecided".into(), StandingKind::HeldUnrecorded),
            ("team/rust/a-held".into(), StandingKind::Held),
        ]
    );
}

#[test]
fn an_intent_that_specializes_through_others_counts_too() {
    let model = model_of(&[
        (GENERAL, ""),
        ("team/middle", &specializes(GENERAL)),
        ("team/rust/leaf", &specializes("team/middle")),
        ("team/rust/other", ""),
    ]);
    let model = checked(
        &model,
        &[
            ("team/rust/leaf", Verdict::Held),
            ("team/rust/other", Verdict::Held),
        ],
    );
    assert_eq!(keys(&model, &rust()), ["team/rust/leaf"]);
    let both = seen(&model, "team/middle", Outcome::BorneOut);
    assert_eq!(keys(&both, &rust()), ["team/middle", "team/rust/leaf"]);
}

#[test]
fn an_intent_that_the_codebase_does_not_look_at_is_left_out() {
    let model = general_and_rust();
    let specific = "team/rust/isolate";
    let held = checked(&model, &[(specific, Verdict::Held)]);
    assert_eq!(keys(&held, &rust()), [specific]);

    assert_eq!(keys(&held, &[project("", &["go"])]), Vec::<String>::new());
    assert_eq!(keys(&held, &[]), Vec::<String>::new());
    for stance in [Decision::Declined, Decision::Deferred] {
        let set_aside = decided(&held, specific, stance);
        assert_eq!(keys(&set_aside, &rust()), Vec::<String>::new(), "{stance:?}");
    }
    let by_a_tool = checked(&model, &[(specific, Verdict::DoesNotApply)]);
    let by_a_person = seen(&model, specific, Outcome::DoesNotApply);
    for does_not_apply in [by_a_tool, by_a_person] {
        assert_eq!(keys(&does_not_apply, &rust()), Vec::<String>::new());
    }
}

#[test]
fn a_retired_intent_is_left_out_until_the_codebase_adopts_it() {
    let retired = format!("status = \"deprecated\"\n{}", specializes(GENERAL));
    let model = model_of(&[(GENERAL, ""), ("team/rust/old", &retired)]);
    let model = checked(&model, &[("team/rust/old", Verdict::Held)]);
    assert_eq!(keys(&model, &rust()), Vec::<String>::new());
    let adopted = decided(&model, "team/rust/old", Decision::Adopted);
    assert_eq!(keys(&adopted, &rust()), ["team/rust/old"]);
}

#[test]
fn an_intent_with_a_check_of_its_own_here_needs_no_others() {
    let check = "evidence = [{ language = \"rust\", run = \"checks/x\" }]";
    let model = model_of(&[
        (GENERAL, check),
        ("team/rust/isolate", &specializes(GENERAL)),
        ("team/go/isolate", &specializes(GENERAL)),
    ]);
    let model = checked(
        &model,
        &[
            ("team/rust/isolate", Verdict::Held),
            ("team/go/isolate", Verdict::Held),
        ],
    );
    assert_eq!(keys(&model, &rust()), Vec::<String>::new());
    // That check does not run on Go.
    assert_eq!(keys(&model, &[project("", &["go"])]), ["team/go/isolate"]);
}

#[test]
fn intents_that_specialize_each_other_are_no_part_of_each_other() {
    let model = model_of(&[
        (GENERAL, &specializes("team/rust/isolate")),
        ("team/rust/isolate", &specializes(GENERAL)),
    ]);
    let model = checked(&model, &[("team/rust/isolate", Verdict::Held)]);
    assert_eq!(keys(&model, &rust()), Vec::<String>::new());
}
