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
        Decision, LeftOut, Outcome, StandingKind, Undecided,
        check::{Report, Verdict, draft},
        commands::{Command, stage},
    },
    ecosystems::Project,
    files::MemoryFiles,
    vocab::{self, Kind},
};
use common::{environment_on, project};
use std::collections::BTreeSet;

const CHECKED: &str = "evidence = [{ language = \"rust\", run = \"checks/x\" }]";

/// A codebase in `/world/sample`, and a catalogue in `/world/atlas`.
struct World {
    files: MemoryFiles,
    ids: common::CountingIds,
}

fn specializes(key: &str) -> String {
    format!("relations = [{{ type = \"specializes\", target = \"{key}\" }}]")
}

impl World {
    fn new(records: &[(&str, &str)]) -> Self {
        let world = Self {
            files: MemoryFiles::default(),
            ids: common::ids(3),
        };
        world.files.put_folder("/world/sample");
        world.teach(records);
        world
    }

    fn teach(&self, records: &[(&str, &str)]) {
        for (key, more) in records {
            let file = format!("/world/atlas/intents/{key}.toml");
            self.files.put(file, format!("title = \"{key}\"\n{more}\n"));
        }
    }

    fn store(&self) -> GraphStore {
        let inputs = Inputs {
            atlas: Some("/world/atlas".into()),
            editable: false,
            repository: Some("/world/sample".into()),
        };
        GraphStore::build(&inputs, environment_on(&self.files)).unwrap()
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
            at: "2026-12-04T12:00:00Z".parse().unwrap(),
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
            at: "2026-12-04T12:00:00Z".parse().unwrap(),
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

/// A general intent and one for Rust that specializes it.
fn general_and_specific() -> World {
    World::new(&[
        ("team/isolate", ""),
        ("team/rust/isolate", &format!("{CHECKED}\n{}", specializes("team/isolate"))),
    ])
}

/// How an intent is set aside, in words and as what somebody does.
type SettingAside = (&'static str, fn(&World));

#[test]
fn an_intent_that_was_set_aside_no_longer_stands_for_the_general_one() {
    let set_aside: [SettingAside; 4] = [
        ("declined", |world| world.decide("team/rust/isolate", Decision::Declined)),
        ("put off", |world| world.decide("team/rust/isolate", Decision::Deferred)),
        ("a person said that it does not apply", |world| {
            world.see("team/rust/isolate", Outcome::DoesNotApply);
        }),
        ("adopted, and then a person said so", |world| {
            world.decide("team/rust/isolate", Decision::Adopted);
            world.see("team/rust/isolate", Outcome::DoesNotApply);
        }),
    ];
    for (how, set_it_aside) in set_aside {
        let world = general_and_specific();
        set_it_aside(&world);
        assert_eq!(world.keys(), ["team/isolate"], "{how}");
        // The general one can then be decided about, and nothing is left.
        world.decide("team/isolate", Decision::Adopted);
        assert_eq!(world.keys(), [""; 0], "{how}");
    }
}

#[test]
fn an_adopted_intent_stands_for_the_general_one() {
    let world = general_and_specific();
    world.decide("team/rust/isolate", Decision::Adopted);
    assert_eq!(world.keys(), [""; 0]);
    // Adopted after all, it stands for the general one again.
    world.decide("team/rust/isolate", Decision::Declined);
    world.decide("team/rust/isolate", Decision::Adopted);
    assert_eq!(world.keys(), [""; 0]);
}

#[test]
fn an_undecided_intent_stands_for_the_general_one_whatever_a_check_found() {
    for verdict in [
        Verdict::Held,
        Verdict::NotHeld,
        Verdict::FoundNoFault,
        Verdict::NoVerdict("It crashed.".into()),
        Verdict::DoesNotApply,
    ] {
        let world = general_and_specific();
        let told = format!("{verdict:?}");
        world.check(&[common::found(
            "team/rust/isolate",
            verdict,
            serde_json::json!({}),
        )]);
        assert_eq!(world.keys(), ["team/rust/isolate"], "{told}");
    }
}

#[test]
fn an_intent_that_changed_since_a_person_ruled_it_out_stands_for_the_general_one_again() {
    let world = general_and_specific();
    world.see("team/rust/isolate", Outcome::DoesNotApply);
    assert_eq!(world.keys(), ["team/isolate"]);
    let changed = format!("strategy = \"Another one.\"\n{}", specializes("team/isolate"));
    world.teach(&[("team/rust/isolate", &changed)]);
    // Nobody ruled out what it asks now, so it waits for a decision.
    assert_eq!(world.keys(), ["team/rust/isolate"]);
}

#[test]
fn a_general_intent_is_back_only_when_nothing_stands_for_it_in_one_of_the_projects() {
    let world = World::new(&[
        ("team/isolate", ""),
        ("team/rust/isolate", &specializes("team/isolate")),
        ("team/rust/no-globals", &specializes("team/isolate")),
        ("team/elixir/isolate", &specializes("team/isolate")),
    ]);
    let projects = [project("", &["rust"]), project("web", &["elixir"])];
    let undecided = || keys(&world.undecided(&projects));
    for key in ["team/elixir/isolate", "team/rust/no-globals"] {
        world.decide(key, Decision::Adopted);
    }
    world.decide("team/rust/isolate", Decision::Declined);
    // Another one for Rust still stands for it there.
    assert_eq!(undecided(), [""; 0]);
    world.decide("team/rust/no-globals", Decision::Deferred);
    // The one for Elixir says nothing about the Rust code.
    assert_eq!(undecided(), ["team/isolate"]);
    assert_eq!(keys(&world.undecided(&projects[1..])), [""; 0]);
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
fn a_run_of_every_check_leaves_out_what_should_no_longer_guide_work_unless_it_is_adopted() {
    for status in ["deprecated", "contradicted", "superseded", "active", "odd"] {
        let record = format!("status = \"{status}\"\n{CHECKED}");
        let world = World::new(&[
            ("team/adopted", &record),
            ("team/declined", &record),
            ("team/deferred", &record),
            ("team/found", &record),
            ("team/new", &record),
            ("team/no-bearing", &record),
        ]);
        world.decide("team/adopted", Decision::Adopted);
        world.decide("team/declined", Decision::Declined);
        world.decide("team/deferred", Decision::Deferred);
        world.see("team/no-bearing", Outcome::DoesNotApply);
        world.check(&[common::found(
            "team/found",
            Verdict::Held,
            serde_json::json!({}),
        )]);
        let model = world.model();
        let left_out = |key: &str| model.left_out(&vocab::instance(Kind::Intent, &[key]));
        let retired = (!matches!(status, "active" | "odd")).then_some(LeftOut::Retired);
        for (key, why) in [
            ("team/adopted", None),
            ("team/declined", Some(LeftOut::Declined)),
            ("team/deferred", Some(LeftOut::Deferred)),
            ("team/found", retired),
            ("team/new", retired),
            ("team/no-bearing", Some(LeftOut::DoesNotApply)),
        ] {
            assert_eq!(left_out(key), why, "{key}, {status}");
        }
        // Nobody adopts it either without naming it.
        let held: Vec<String> = model
            .held_undecided()
            .map(|standing| vocab::key(&standing.intent, Kind::Intent).unwrap())
            .collect();
        let both = if retired.is_some() {
            (vec![], vec![])
        } else {
            (vec!["team/found"], vec!["team/found", "team/new"])
        };
        assert_eq!((held, world.keys()), (owned(&both.0), owned(&both.1)), "{status}");
    }
}

fn owned(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| (*key).to_owned()).collect()
}

#[test]
fn with_no_codebase_open_only_the_status_of_an_intent_leaves_it_out() {
    let files = MemoryFiles::new([
        ("/world/atlas/intents/team/a.toml", "title = \"A\""),
        ("/world/atlas/intents/team/b.toml", "title = \"B\"\nstatus = \"deprecated\""),
    ]);
    let inputs = Inputs {
        atlas: Some("/world/atlas".into()),
        editable: false,
        repository: None,
    };
    let model = GraphStore::build(&inputs, environment_on(&files)).unwrap().domain().unwrap();
    let left_out = |key: &str| model.left_out(&vocab::instance(Kind::Intent, &[key]));
    assert_eq!(left_out("team/a"), None);
    assert_eq!(left_out("team/b"), Some(LeftOut::Retired));
    assert_eq!(model.held_undecided().count(), 0);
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
