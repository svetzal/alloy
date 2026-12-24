//! What a codebase decided, as guidance for whoever changes its code.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, GraphStore, Inputs,
    domain::{
        ClaimKind, Decision, Guidance, Guide, LintRules, Outcome,
        commands::{Command, stage},
    },
    files::MemoryFiles,
    vocab::{self, Kind},
};
use common::{environment_on, project};

/// A codebase in `/world/sample`, and in `/world/atlas` the catalogue that its
/// decisions are about.
struct World {
    files: MemoryFiles,
    ids: common::CountingIds,
}

impl World {
    fn new(records: &[(&str, &str)]) -> Self {
        let world = Self {
            files: MemoryFiles::default(),
            ids: common::ids(3),
        };
        world.files.put_folder("/world/sample");
        world.files.put_folder("/world/atlas/intents");
        for (key, text) in records {
            world.teach(key, text);
        }
        world
    }

    fn teach(&self, key: &str, text: &str) {
        self.files.put(format!("/world/atlas/intents/{key}.toml"), text);
    }

    fn store(&self) -> GraphStore {
        let inputs = Inputs {
            atlas: Some("/world/atlas".into()),
            editable: false,
            repository: Some("/world/sample".into()),
        };
        GraphStore::build(&inputs, environment_on(&self.files)).unwrap()
    }

    fn make(&self, command: &Command) {
        let mut store = self.store();
        let mut draft = Draft::default();
        stage(command, &store.domain().unwrap(), &self.ids, &mut draft).unwrap();
        store.commit(&draft).unwrap();
    }

    fn decide(&self, key: &str, stance: Decision, reason: Option<&str>) {
        self.make(&Command::TakeStance {
            intent: vocab::instance(Kind::Intent, &[key]),
            stance,
            reason: reason.map(str::to_owned),
            by: "Robin Example".into(),
            at: "2026-12-04T12:00:00Z".parse().unwrap(),
        });
    }

    fn adopt(&self, keys: &[&str]) {
        for key in keys {
            self.decide(key, Decision::Adopted, None);
        }
    }

    fn narrow(&self, key: &str, paths: &[&str]) {
        self.make(&Command::SetLocalScope {
            intent: vocab::instance(Kind::Intent, &[key]),
            paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        });
    }

    fn model(&self) -> DomainModel {
        self.store().domain().unwrap()
    }

    fn guidance(&self, ecosystems: &[&str]) -> Guidance {
        self.model().guidance(&[project("", ecosystems)])
    }
}

fn titled(title: &str, more: &str) -> String {
    format!("title = \"{title}\"\n{more}\n")
}

fn specializes(key: &str) -> String {
    format!("relations = [{{ type = \"specializes\", target = \"{key}\" }}]")
}

fn titles(guides: &[Guide]) -> Vec<&str> {
    guides.iter().map(|guide| guide.title.as_str()).collect()
}

#[test]
fn what_was_adopted_and_declined_is_guidance_and_nothing_else_is() {
    let world = World::new(&[
        ("team/a", &titled("Adopted", "category = \"testing\"")),
        ("team/b", &titled("Declined", "")),
        ("team/c", &titled("Put off", "")),
        ("team/d", &titled("Held, and undecided", "")),
        ("team/e", &titled("Nobody looked", "")),
    ]);
    world.adopt(&["team/a"]);
    world.decide("team/b", Decision::Declined, Some("This tool is run by hand."));
    world.decide("team/c", Decision::Deferred, Some("After the release."));
    world.make(&Command::RecordObservation {
        intent: vocab::instance(Kind::Intent, &["team/d"]),
        outcome: Outcome::BorneOut,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Robin Example".into(),
        at: "2026-12-04T12:00:00Z".parse().unwrap(),
    });

    let guidance = world.guidance(&["rust"]);

    assert_eq!(titles(&guidance.adopted), ["Adopted"]);
    assert_eq!(titles(&guidance.declined), ["Declined"]);
    assert_eq!(guidance.declined[0].expectations, ["This tool is run by hand."]);
    assert!(guidance.unknown.is_empty());
}

#[test]
fn an_intent_that_is_adopted_after_all_is_not_given_with_the_case_against_it() {
    let world = World::new(&[("team/a", &titled("Trace", ""))]);
    world.decide("team/a", Decision::Declined, Some("No running service needs tracing."));
    world.adopt(&["team/a"]);
    let guidance = world.guidance(&["rust"]);
    assert_eq!(titles(&guidance.adopted), ["Trace"]);
    assert!(guidance.adopted[0].expectations.is_empty());
}

#[test]
fn what_a_check_found_never_changes_the_guidance() {
    let world = World::new(&[("team/a", &titled("Adopted", "strategy = \"Do it.\""))]);
    world.adopt(&["team/a"]);
    let before = world.guidance(&["rust"]);
    for outcome in [
        Outcome::NotBorneOut,
        Outcome::DoesNotApply,
        Outcome::BorneOut,
    ] {
        world.make(&Command::RecordObservation {
            intent: vocab::instance(Kind::Intent, &["team/a"]),
            outcome,
            note: None,
            measures: vec![],
            findings: vec![],
            by: "Robin Example".into(),
            at: "2026-12-05T12:00:00Z".parse().unwrap(),
        });
        assert_eq!(world.guidance(&["rust"]), before, "{outcome:?}");
    }
}

#[test]
fn guidance_is_by_category_and_then_title_with_no_category_last() {
    let world = World::new(&[
        ("team/1", &titled("no category", "")),
        ("team/2", &titled("zebra", "category = \"design\"")),
        ("team/3", &titled("Apple", "category = \"testing\"")),
        ("team/4", &titled("Bear", "category = \"design\"")),
    ]);
    world.adopt(&["team/1", "team/2", "team/3", "team/4"]);
    assert_eq!(titles(&world.guidance(&[]).adopted), ["Bear", "zebra", "Apple", "no category"]);
}

#[test]
fn only_evidence_and_examples_for_the_codebase_are_given() {
    let world = World::new(&[(
        "team/a",
        &titled(
            "Adopted",
            r#"
evidence = [
  { description = "A person reads it." },
  { description = "A Rust check.", language = "rust", run = "checks/a" },
  { description = "A Python check.", language = "python", run = "checks/b" },
]
[examples.rust]
good = "fn good() {}"
[examples.python]
good = "def good(): ..."
"#,
        ),
    )]);
    world.adopt(&["team/a"]);
    let guidance = world.guidance(&["rust"]);
    let guide = &guidance.adopted[0];
    assert_eq!(guide.evidence, ["A person reads it.", "A Rust check."]);
    assert_eq!(guide.examples.len(), 1);
    assert_eq!(guide.examples[0].good.as_deref(), Some("fn good() {}"));
}

#[test]
fn the_rules_of_a_linter_are_given_for_the_ecosystems_of_the_codebase() {
    let world = World::new(&[(
        "team/a",
        &titled(
            "Adopted",
            r#"
evidence = [
  { description = "Nothing panics.", language = "rust", tool = "clippy", rules = ["unwrap_used", "panic"] },
  { description = "Nothing prints.", language = "elixir", tool = "credo", rules = ["IoInspect"] },
  { description = "A Rust check.", language = "rust", run = "checks/a" },
]"#,
        ),
    )]);
    world.adopt(&["team/a"]);
    let guide = &world.guidance(&["rust"]).adopted[0];
    assert_eq!(guide.evidence, ["Nothing panics.", "A Rust check."]);
    let clippy = LintRules {
        tool: "clippy".into(),
        rules: vec!["panic".into(), "unwrap_used".into()],
    };
    assert_eq!(guide.lints, [clippy]);
}

#[test]
fn the_codebases_own_terms_join_the_shared_ones_and_its_strategy_replaces_them() {
    let world = World::new(&[(
        "team/a",
        &titled(
            "Adopted",
            "strategy = \"Shared way.\"\nthreat = \"Shared threat.\"\ntradeoff = \"Shared cost.\"",
        ),
    )]);
    let intent = vocab::instance(Kind::Intent, &["team/a"]);
    world.decide("team/a", Decision::Adopted, Some("Tests run offline."));
    world.narrow("team/a", &["src/api"]);
    world.make(&Command::AddLocalReason {
        intent: intent.clone(),
        text: "Our threat.".into(),
        kind: ClaimKind::Threat,
    });
    world.make(&Command::RecordLocalCost {
        intent: intent.clone(),
        text: "Our cost.".into(),
    });
    world.make(&Command::SetLocalStrategy {
        intent,
        text: "Our way.".into(),
    });
    let guidance = world.guidance(&[]);
    let guide = &guidance.adopted[0];
    assert_eq!(guide.strategy.as_deref(), Some("Our way."));
    assert_eq!(guide.threats, ["Shared threat.", "Our threat."]);
    assert_eq!(guide.costs, ["Shared cost.", "Our cost."]);
    assert_eq!(guide.expectations, ["Tests run offline."]);
    assert_eq!(guide.paths, ["src/api"]);
}

/// A general intent, one for Rust that specializes it through a third that
/// nobody adopted, and both ends adopted.
fn related() -> World {
    let world = World::new(&[
        ("team/fakes", &titled("General", "[examples.rust]\ngood = \"general\"")),
        ("team/middle", &titled("Middle", &specializes("team/fakes"))),
        ("team/rust/fakes", &titled("Specific", &specializes("team/middle"))),
    ]);
    world.adopt(&["team/rust/fakes"]);
    world.decide("team/fakes", Decision::Adopted, Some("Tests run offline."));
    world
}

#[test]
fn an_adopted_intent_stands_for_the_adopted_ones_it_specializes() {
    let guidance = related().guidance(&["rust"]);
    assert_eq!(titles(&guidance.adopted), ["Specific"]);
    let specific = &guidance.adopted[0];
    assert_eq!(specific.stands_for, ["General"]);
    // What the codebase said of the general intent is not lost with it.
    assert_eq!(specific.expectations, ["Tests run offline."]);
    assert_eq!(specific.examples[0].good.as_deref(), Some("general"));
}

#[test]
fn an_intent_that_was_set_aside_stands_for_no_adopted_one() {
    for (stance, declined) in [
        (Decision::Declined, &["Specific"][..]),
        (Decision::Deferred, &[]),
    ] {
        let world = related();
        world.decide("team/rust/fakes", stance, Some("Because."));
        let guidance = world.guidance(&["rust"]);
        assert_eq!(titles(&guidance.adopted), ["General"], "{stance:?}");
        assert_eq!(titles(&guidance.declined), declined, "{stance:?}");
    }
}

#[test]
fn a_general_intent_stays_where_the_specific_one_does_not_apply() {
    let world = related();
    world.narrow("team/rust/fakes", &["src/api"]);
    assert_eq!(titles(&world.guidance(&["rust"]).adopted), ["General", "Specific"]);
    world.narrow("team/fakes", &["src/api/v1"]);
    assert_eq!(titles(&world.guidance(&["rust"]).adopted), ["Specific"]);
}

#[test]
fn a_general_intent_stays_for_a_project_that_the_specific_one_is_not_for() {
    let world = World::new(&[
        ("team/fakes", &titled("General", "")),
        ("team/rust/fakes", &titled("For Rust", &specializes("team/fakes"))),
        ("team/go/fakes", &titled("For Go", &specializes("team/fakes"))),
    ]);
    world.adopt(&["team/fakes", "team/rust/fakes"]);
    let mut projects = [project("", &["rust"]), project("tools", &["go"])];
    let guidance = world.model().guidance(&projects);
    assert_eq!(titles(&guidance.adopted), ["For Rust", "General"]);
    assert!(guidance.adopted[0].stands_for.is_empty());

    // With one for each project, nothing is left for the general one to say.
    world.adopt(&["team/go/fakes"]);
    let guidance = world.model().guidance(&projects);
    assert_eq!(titles(&guidance.adopted), ["For Go", "For Rust"]);
    assert!(guidance.adopted.iter().all(|guide| guide.stands_for == ["General"]));

    projects[1] = project("tools", &["python"]);
    let guidance = world.model().guidance(&projects);
    assert_eq!(titles(&guidance.adopted), ["For Go", "For Rust", "General"]);
}

#[test]
fn a_general_intent_with_a_strategy_of_the_codebases_own_stays() {
    let world = related();
    world.make(&Command::SetLocalStrategy {
        intent: vocab::instance(Kind::Intent, &["team/fakes"]),
        text: "Our way.".into(),
    });
    assert_eq!(titles(&world.guidance(&["rust"]).adopted), ["General", "Specific"]);
}

#[test]
fn intents_that_specialize_each_other_all_stay() {
    let world = World::new(&[
        ("team/a", &titled("A", &specializes("team/b"))),
        ("team/b", &titled("B", &specializes("team/a"))),
    ]);
    world.adopt(&["team/a", "team/b"]);
    assert_eq!(titles(&world.guidance(&[]).adopted), ["A", "B"]);
}

#[test]
fn a_decision_about_an_intent_that_left_the_catalogue_is_named_apart() {
    let world = World::new(&[("team/a", &titled("A", "")), ("team/b", &titled("B", ""))]);
    world.adopt(&["team/a", "team/b"]);
    world.files.take_out("/world/atlas/intents/team/a.toml");
    let guidance = world.guidance(&[]);
    assert_eq!(titles(&guidance.adopted), ["B"]);
    assert_eq!(guidance.unknown, [vocab::instance(Kind::Intent, &["team/a"])]);
}
