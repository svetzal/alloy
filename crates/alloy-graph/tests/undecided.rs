//! The intents for a codebase that nobody decided about, however they stand.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, GraphStore, Inputs,
    domain::{
        Decision, Outcome, StandingKind, Undecided,
        check::{Report, Verdict, draft},
        commands::{Command, stage},
    },
    ecosystems::Project,
    vocab::{self, Kind},
};
use chrono::{TimeZone, Utc};
use common::{environment, project};
use std::{collections::BTreeSet, fs};

const CHECKED: &str = "evidence = [{ language = \"rust\", run = \"checks/x\" }]";

/// A codebase called "sample", and a catalogue.
struct World {
    folder: tempfile::TempDir,
    ids: common::CountingIds,
}

fn specializes(key: &str) -> String {
    format!("relations = [{{ type = \"specializes\", target = \"{key}\" }}]")
}

impl World {
    fn new(records: &[(&str, &str)]) -> Self {
        let world = Self {
            folder: tempfile::tempdir().unwrap(),
            ids: common::ids(3),
        };
        fs::create_dir_all(world.folder.path().join("sample")).unwrap();
        world.teach(records);
        world
    }

    fn teach(&self, records: &[(&str, &str)]) {
        for (key, more) in records {
            let file = self.folder.path().join("atlas/intents").join(format!("{key}.toml"));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, format!("title = \"{key}\"\n{more}\n")).unwrap();
        }
    }

    fn store(&self) -> GraphStore {
        let inputs = Inputs {
            atlas: self.folder.path().join("atlas"),
            editable: false,
            repository: Some(self.folder.path().join("sample")),
        };
        GraphStore::build(&inputs, environment()).unwrap()
    }

    fn model(&self) -> DomainModel {
        self.store().domain().unwrap()
    }

    fn make(&self, command: &Command) {
        let mut store = self.store();
        let mut draft = Draft::default();
        stage(command, &store.domain().unwrap(), &self.ids, &mut draft).unwrap();
        store.commit(&draft).unwrap();
    }

    fn decide(&self, key: &str, stance: Decision) {
        self.make(&Command::TakeStance {
            intent: vocab::instance(Kind::Intent, &[key]),
            stance,
            reason: Some("Because.".into()),
            by: "Robin Example".into(),
            at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
        });
    }

    /// Record what a person saw.
    fn see(&self, key: &str, outcome: Outcome) {
        self.make(&Command::RecordObservation {
            intent: vocab::instance(Kind::Intent, &[key]),
            outcome,
            note: None,
            measures: vec![],
            findings: vec![],
            by: "Robin Example".into(),
            at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
        });
    }

    /// Record what checks found.
    fn check(&self, reports: &[Report]) {
        let mut store = self.store();
        let model = store.domain().unwrap();
        let (drafted, _) = draft(reports, &model, &common::run(4)).unwrap();
        store.commit(&drafted).unwrap();
    }

    fn undecided(&self, projects: &[Project]) -> Vec<Undecided> {
        self.model().undecided(projects)
    }

    fn keys(&self) -> Vec<String> {
        keys(&self.undecided(&[project("", &["rust"])]))
    }
}

fn keys(found: &[Undecided]) -> Vec<String> {
    found.iter().map(|one| vocab::key(&one.intent, Kind::Intent).unwrap()).collect()
}

#[test]
fn only_a_decision_or_the_word_of_a_person_takes_an_intent_off_the_list() {
    let world = World::new(&[
        ("team/adopted", ""),
        ("team/declined", ""),
        ("team/deferred", ""),
        ("team/new", ""),
        ("team/no-bearing", ""),
        ("team/rust/checked", CHECKED),
        ("team/rust/held", CHECKED),
        ("team/rust/not-held", CHECKED),
        ("team/seen", ""),
    ]);
    world.decide("team/adopted", Decision::Adopted);
    world.decide("team/declined", Decision::Declined);
    world.decide("team/deferred", Decision::Deferred);
    world.see("team/no-bearing", Outcome::DoesNotApply);
    world.see("team/seen", Outcome::BorneOut);
    let found = |key: &str, verdict| common::found(key, verdict, serde_json::json!({}));
    world.check(&[
        found("team/rust/checked", Verdict::DoesNotApply),
        found("team/rust/held", Verdict::Held),
        found("team/rust/not-held", Verdict::NotHeld),
    ]);
    // A tool that found nothing to say about an intent decided nothing.
    let checked = vocab::instance(Kind::Intent, &["team/rust/checked"]);
    assert_eq!(world.model().standing(&checked).unwrap().kind, StandingKind::DoesNotApply);
    assert_eq!(
        world.keys(),
        [
            "team/new",
            "team/rust/checked",
            "team/rust/held",
            "team/rust/not-held",
            "team/seen"
        ]
    );
}

#[test]
fn they_are_in_order_of_category_and_say_which_have_a_check_here() {
    let world = World::new(&[
        ("team/b", &format!("category = \"testing\"\n{CHECKED}")),
        ("team/a", "category = \"testing\""),
        ("team/none", ""),
        ("team/z", "category = \"design\""),
    ]);
    let told = |ecosystem: &str| -> Vec<(String, Option<String>, bool)> {
        world
            .undecided(&[project("", &[ecosystem])])
            .into_iter()
            .map(|one| (one.title, one.category, one.has_check))
            .collect()
    };
    let row = |title: &str, category: Option<&str>, has_check| {
        (title.to_owned(), category.map(str::to_owned), has_check)
    };
    let expected = |has_check| {
        [
            row("team/z", Some("design"), false),
            row("team/a", Some("testing"), false),
            row("team/b", Some("testing"), has_check),
            row("team/none", None, false),
        ]
    };
    assert_eq!(told("rust"), expected(true));
    assert_eq!(told("go"), expected(false));
}

#[test]
fn a_general_intent_that_another_stands_for_is_there_only_when_it_has_a_check_here() {
    let retired = format!("status = \"deprecated\"\n{CHECKED}");
    let world = World::new(&[
        ("team/fail-loudly", ""),
        ("team/isolate", CHECKED),
        ("team/old", &retired),
        ("team/rust/fail-loudly", &specializes("team/fail-loudly")),
        ("team/rust/isolate", &specializes("team/isolate")),
        ("team/elixir/otp", ""),
    ]);
    // Its check runs here, so it would go on asking for a decision.
    assert_eq!(world.keys(), ["team/isolate", "team/rust/fail-loudly", "team/rust/isolate"]);
    // With no ecosystem there are the general intents.
    let nothing_known = Project::at_root(BTreeSet::new());
    assert_eq!(keys(&world.undecided(&[nothing_known])), ["team/fail-loudly", "team/isolate"]);
}

#[test]
fn an_intent_that_should_no_longer_guide_work_is_for_no_codebase() {
    for (status, left_out) in [
        ("hypothesized", false),
        ("proposed", false),
        ("accepted", false),
        ("active", false),
        ("deprecated", true),
        ("contradicted", true),
        ("superseded", true),
        // A word that is not a status says nothing against it.
        ("odd", false),
    ] {
        let world = World::new(&[
            ("team/isolate", ""),
            (
                "team/rust/isolate",
                &format!("status = \"{status}\"\n{}", specializes("team/isolate")),
            ),
        ]);
        // One that is left out stands for nothing.
        let expected = if left_out {
            ["team/isolate"]
        } else {
            ["team/rust/isolate"]
        };
        assert_eq!(world.keys(), expected, "{status}");
        // The list of what nothing is recorded about agrees.
        let without: Vec<String> = world
            .model()
            .without_record(&[project("", &["rust"])])
            .into_iter()
            .map(|one| one.title)
            .collect();
        assert_eq!(without, expected, "{status}");
    }
}

#[test]
fn a_catalogue_that_grew_has_only_what_is_new() {
    let world = World::new(&[("team/a", ""), ("team/b", "")]);
    for key in world.keys() {
        world.decide(&key, Decision::Adopted);
    }
    assert_eq!(world.keys(), [""; 0]);
    world.teach(&[("team/c", "")]);
    assert_eq!(world.keys(), ["team/c"]);
}
