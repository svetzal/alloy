//! The intents for a codebase that nothing is recorded about.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, GraphStore, Inputs,
    domain::{
        Decision, NoRecordReason, WithoutRecord,
        commands::{Command, stage},
    },
    ecosystems::Project,
    files::MemoryFiles,
    vocab::{self, Kind},
};
use common::{environment_on, fixture_repo, fixtures_in_memory, project};
use std::{collections::BTreeSet, path::Path};

/// A check of an intent for one language.
fn check(language: &str) -> String {
    format!(
        "evidence = [{{ type = \"static-check\", language = \"{language}\", run = \"checks/x\" }}]"
    )
}

fn specializes(key: &str) -> String {
    format!("relations = [{{ type = \"specializes\", target = \"{key}\" }}]")
}

fn model(files: &MemoryFiles, catalogue: &Path, repository: &Path) -> DomainModel {
    let inputs = Inputs {
        atlas: Some(catalogue.into()),
        editable: false,
        repository: Some(repository.into()),
    };
    GraphStore::build(&inputs, environment_on(files)).unwrap().domain().unwrap()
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
    model(&files, Path::new("/world/atlas"), Path::new("/world/sample"))
}

/// The model after the codebase decided about an intent.
fn decided(model: &DomainModel, key: &str, stance: Decision) -> DomainModel {
    let command = Command::TakeStance {
        intent: vocab::instance(Kind::Intent, &[key]),
        stance,
        reason: Some("Because.".into()),
        by: "Robin Example".into(),
        at: "2026-12-04T12:00:00Z".parse().unwrap(),
    };
    let mut draft = Draft::default();
    stage(&command, model, &common::ids(3), &mut draft).unwrap();
    model.with_draft(&draft)
}

/// The intents for a codebase that is one project of these ecosystems.
fn keys(model: &DomainModel, ecosystems: &[&str]) -> Vec<String> {
    keys_of(model, &[project("", ecosystems)])
}

fn keys_of(model: &DomainModel, projects: &[Project]) -> Vec<String> {
    let mut keys: Vec<String> = model
        .intents_for(projects)
        .into_iter()
        .map(|row| vocab::key(&row.iri, Kind::Intent).unwrap())
        .collect();
    keys.sort();
    keys
}

fn told(found: &[WithoutRecord]) -> Vec<(String, NoRecordReason)> {
    found
        .iter()
        .map(|one| (vocab::key(&one.intent, Kind::Intent).unwrap(), one.why))
        .collect()
}

#[test]
fn an_intent_is_for_a_codebase_that_has_every_ecosystem_it_is_nested_in() {
    let model = model_of(&[
        ("team/general", ""),
        ("team/elixir/otp", ""),
        ("team/elixir/phoenix/streams", ""),
        ("team/rust/traits", ""),
    ]);
    assert_eq!(keys(&model, &["elixir"]), ["team/elixir/otp", "team/general"]);
    assert_eq!(
        keys(&model, &["elixir", "phoenix"]),
        [
            "team/elixir/otp",
            "team/elixir/phoenix/streams",
            "team/general"
        ]
    );
    assert_eq!(keys(&model, &["go"]), ["team/general"]);
}

#[test]
fn a_general_intent_gives_way_only_to_one_for_the_codebase() {
    let model = model_of(&[
        ("team/isolate", ""),
        ("team/rust/isolate", &specializes("team/isolate")),
        ("team/elixir/otp", ""),
        ("team/elixir/phoenix/otp", &specializes("team/elixir/otp")),
    ]);
    assert_eq!(keys(&model, &["rust"]), ["team/rust/isolate"]);
    assert_eq!(keys(&model, &["go"]), ["team/isolate"]);
    // Only a general intent gives way.
    assert_eq!(
        keys(&model, &["elixir", "phoenix"]),
        ["team/elixir/otp", "team/elixir/phoenix/otp", "team/isolate"]
    );
}

#[test]
fn a_general_intent_gives_way_only_to_one_that_is_adopted_or_not_decided_about() {
    let model = model_of(&[
        ("team/isolate", ""),
        ("team/rust/isolate", &specializes("team/isolate")),
    ]);
    let rust = [project("", &["rust"])];
    let general = [("team/isolate".to_owned(), NoRecordReason::NoCheck)];
    let specific = [("team/rust/isolate".to_owned(), NoRecordReason::NoCheck)];
    assert_eq!(told(&model.without_record(&rust)), specific);

    let adopted = decided(&model, "team/rust/isolate", Decision::Adopted);
    assert_eq!(keys(&adopted, &["rust"]), ["team/rust/isolate"]);
    assert_eq!(told(&adopted.without_record(&rust)), []);

    for stance in [Decision::Declined, Decision::Deferred] {
        let set_aside = decided(&model, "team/rust/isolate", stance);
        // It is still for the codebase, and no longer stands for the general one.
        assert_eq!(
            keys(&set_aside, &["rust"]),
            ["team/isolate", "team/rust/isolate"],
            "{stance:?}"
        );
        assert_eq!(told(&set_aside.without_record(&rust)), general, "{stance:?}");
    }
}

#[test]
fn what_stands_for_a_general_intent_does_so_only_in_the_projects_it_is_for() {
    let model = model_of(&[
        ("team/isolate", ""),
        ("team/rust/isolate", &specializes("team/isolate")),
        ("team/layers", ""),
        ("team/rust/layers", &specializes("team/layers")),
        ("team/elixir/layers", &specializes("team/layers")),
        ("team/elixir/phoenix/streams", ""),
    ]);
    let rust = || project("", &["rust"]);
    // Nothing for Elixir says what the general intent to isolate says, so it is
    // still for the web app. Each project has its own intent about layers.
    assert_eq!(
        keys_of(&model, &[rust(), project("web", &["elixir"])]),
        [
            "team/elixir/layers",
            "team/isolate",
            "team/rust/isolate",
            "team/rust/layers"
        ]
    );
    // A nested ecosystem needs the one around it in the same project.
    let apart = [project("a", &["elixir"]), project("b", &["phoenix"])];
    assert!(!keys_of(&model, &apart).contains(&"team/elixir/phoenix/streams".into()));
    let together = [rust(), project("web", &["elixir", "phoenix"])];
    assert!(keys_of(&model, &together).contains(&"team/elixir/phoenix/streams".into()));
}

#[test]
fn a_check_counts_only_for_an_ecosystem_of_the_codebase() {
    let model = model_of(&[
        ("team/a", &check("rust")),
        ("team/b", "evidence = [{ type = \"review\", language = \"rust\" }]"),
        // A run of every check runs this one, so it is listed although the
        // Rust intent stands for it.
        ("team/c", &check("rust")),
        ("team/rust/c", &specializes("team/c")),
    ]);
    use NoRecordReason::{NoCheck, NoResult};
    let found = |ecosystem: &str| told(&model.without_record(&[project("", &[ecosystem])]));
    assert_eq!(
        found("rust"),
        [
            ("team/b".to_owned(), NoCheck),
            ("team/rust/c".into(), NoCheck),
            ("team/a".into(), NoResult),
            ("team/c".into(), NoResult),
        ]
    );
    assert_eq!(
        found("go"),
        [
            ("team/a".to_owned(), NoCheck),
            ("team/b".into(), NoCheck),
            ("team/c".into(), NoCheck),
        ]
    );
    assert_eq!(model.checked_languages(), BTreeSet::from(["rust".to_owned()]));
}

#[test]
fn an_intent_that_should_no_longer_guide_work_is_not_listed_even_with_a_check() {
    let with = |status: &str| format!("status = \"{status}\"\n{}", check("rust"));
    let model = model_of(&[
        ("team/active", &with("active")),
        ("team/contradicted", &with("contradicted")),
        ("team/deprecated", &with("deprecated")),
        ("team/rust/superseded", &with("superseded")),
        ("team/superseded", "status = \"superseded\""),
        ("team/unsaid", &check("rust")),
    ]);
    assert_eq!(
        told(&model.without_record(&[project("", &["rust"])])),
        [
            ("team/active".to_owned(), NoRecordReason::NoResult),
            ("team/unsaid".into(), NoRecordReason::NoResult),
        ]
    );
}

#[test]
fn rules_of_a_linter_are_a_check_whatever_the_entry_calls_itself() {
    let entry = |kind: &str, more: &str| {
        format!("evidence = [{{ type = \"{kind}\", language = \"rust\", {more} }}]")
    };
    let model = model_of(&[
        ("team/a", &entry("odd-word", "tool = \"clippy\", rules = [\"panic\"]")),
        ("team/b", &entry("lint", "tool = \"clippy\"")),
        ("team/c", &entry("lint", "rules = [\"panic\"]")),
    ]);
    assert_eq!(
        told(&model.without_record(&[project("", &["rust"])])),
        [
            ("team/b".to_owned(), NoRecordReason::NoCheck),
            ("team/c".into(), NoRecordReason::NoCheck),
            ("team/a".into(), NoRecordReason::NoResult),
        ]
    );
    assert_eq!(model.checked_languages(), BTreeSet::from(["rust".to_owned()]));
}

#[test]
fn an_intent_with_a_decision_or_an_observation_is_not_without_a_record() {
    // The fixture repository has a record about every intent of its catalogue.
    let model = model(&fixtures_in_memory(), &common::atlas(), &fixture_repo());
    assert!(!keys(&model, &["rust"]).is_empty());
    assert_eq!(told(&model.without_record(&[project("", &["rust"])])), []);
}
