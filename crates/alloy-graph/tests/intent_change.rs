//! Intent leads and code follows. When an intent is changed, the code that
//! met it has a new target to reach: it has not been checked against the
//! intent as it is now. These tests change the file of an atlas record, or
//! save an edit, and read how each intent then stands in the codebase.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    Draft, GraphStore, Revision, Statement, TreeEntry,
    domain::{
        ClaimKind, Decision, DomainModel, Outcome, Standing, StandingGroup, StandingKind, Status,
        check::{self, Report},
        commands::{Command, IntentField, stage},
        resolve::Verdict,
    },
    files::{FileGateway, MemoryFiles},
    model::{Literal, NamedNode},
    store::ExportFormat,
    vocab::{self, Kind},
};
use common::{
    CountingIds, FixedRevision, build_to_edit, codebase_with, files_in, found, reports, run, sample,
};
use jiff::Timestamp;
use serde_json::Value;

const GENERAL: &str = "craftsperson/isolate-functional-core";
const RUST: &str = "craftsperson/rust/isolate-functional-core";
const CHANGED: &str = "The intent has changed since this was checked.";

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn noon(day: u32) -> Timestamp {
    format!("2026-12-{day:02}T12:00:00Z").parse().unwrap()
}

/// An atlas of its own, which the test may change, and a repository with no
/// records yet.
struct World {
    files: MemoryFiles,
    store: GraphStore,
    ids: CountingIds,
}

impl World {
    /// Every tree at the clean commit abc123.
    fn new() -> Self {
        Self::standing_as(FixedRevision::at(Some("abc123")))
    }

    fn standing_as(revisions: FixedRevision) -> Self {
        Self::with_records("", revisions)
    }

    /// A repository whose one record file holds the given Turtle.
    fn with_records(turtle: &str, revisions: FixedRevision) -> Self {
        let records: &[(&str, &str)] = if turtle.is_empty() {
            &[]
        } else {
            &[("records.ttl", turtle)]
        };
        let files = codebase_with(records);
        let store = build_to_edit(&files, revisions);
        Self {
            files,
            store,
            ids: common::ids(9),
        }
    }

    /// Build again from the files, as a later start of the program.
    fn reopen(&mut self) {
        self.reopen_as(FixedRevision::at(Some("abc123")));
    }

    fn reopen_as(&mut self, revisions: FixedRevision) {
        self.store = build_to_edit(&self.files, revisions);
    }

    fn model(&self) -> DomainModel {
        self.store.domain().unwrap()
    }

    fn standing(&self, key: &str) -> Standing {
        self.model().standing(&intent(key)).unwrap()
    }

    fn apply(&mut self, command: Command) {
        let mut draft = Draft::default();
        stage(&command, &self.model(), &self.ids, &mut draft).unwrap();
        self.store.commit(&draft).unwrap();
    }

    fn observations(&self) -> String {
        self.files.read(&sample().join(".intent/observations.ttl")).unwrap_or_default()
    }

    /// Change the text of an atlas record, as an edit to the atlas.
    fn rewrite(&self, key: &str, change: impl Fn(&str) -> String) {
        let path = common::atlas().join("intents").join(format!("{key}.toml"));
        let before = self.files.read(&path).unwrap();
        let after = change(&before);
        assert_ne!(before, after, "the record should change");
        self.files.put(path, after);
    }

    /// Record what the five checks of the fixture found.
    fn observe(&mut self) {
        self.observe_what(&reports(&self.model()));
    }

    /// Record what these checks found.
    fn observe_what(&mut self, reports: &[Report]) {
        let (draft, _) = check::draft(reports, &self.model(), &run(4)).unwrap();
        self.store.commit(&draft).unwrap();
    }
}

fn looked(key: &str, outcome: Outcome, day: u32) -> Command {
    Command::RecordObservation {
        intent: intent(key),
        outcome,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Stacey Vetzal".into(),
        at: noon(day),
    }
}

fn decide(key: &str, stance: Decision) -> Command {
    Command::TakeStance {
        intent: intent(key),
        stance,
        reason: None,
        by: "Stacey Vetzal".into(),
        at: noon(1),
    }
}

/// The strategy of the Rust record, reworded.
fn reword_rust(world: &World) {
    world.rewrite(RUST, |record| {
        record.replace(
            "Put gateways behind traits and keep the core free of them.",
            "Put gateways behind traits. No core crate may name an I/O crate, in tests or out.",
        )
    });
}

// 1. An observation keeps a fingerprint of what the intent asked.

#[test]
fn an_observation_keeps_a_fingerprint_of_what_the_intent_asked_when_it_was_made() {
    let mut world = World::new();
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    let asked = world.model().intent_fingerprint(&intent(RUST)).unwrap();
    assert!(asked.starts_with("sha256:") && asked.len() == 71, "{asked}");
    assert!(
        world
            .observations()
            .contains(&format!("    o:intentFingerprint \"{asked}\" ;\n")),
        "{}",
        world.observations()
    );
    let observation = world.standing(RUST).observation.unwrap();
    assert_eq!(observation.intent_fingerprint.as_deref(), Some(asked.as_str()));
    assert!(!observation.intent_changed);

    // It is the same after a reload, and for another intent it is another.
    world.reopen();
    assert_eq!(world.model().intent_fingerprint(&intent(RUST)).unwrap(), asked);
    assert_ne!(world.model().intent_fingerprint(&intent(GENERAL)).unwrap(), asked);
    assert_eq!(world.standing(RUST).kind, StandingKind::HeldUnrecorded);
    // Something that is not an intent asks nothing.
    let claim = vocab::instance(Kind::Claim, &[RUST, "threat"]);
    assert_eq!(world.model().intent_fingerprint(&claim), None);
}

#[test]
fn the_fingerprint_is_of_what_the_record_says_and_not_of_how_its_file_is_laid_out() {
    let mut world = World::new();
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    let asked = world.model().intent_fingerprint(&intent(RUST)).unwrap();
    // The same record with a comment, other spacing and its fields in
    // another order.
    world.rewrite(RUST, |record| {
        let mut lines: Vec<&str> = record.lines().collect();
        let title = lines.remove(1);
        assert!(title.starts_with("title = "));
        // Before the scope line, which is the last field but one.
        lines.insert(lines.len() - 2, title);
        format!("# Reviewed in December.\n\n{}\n\n", lines.join("\n").replace(" = ", "   =  "))
    });
    world.reopen();
    assert_eq!(world.model().intent_fingerprint(&intent(RUST)).unwrap(), asked);
    assert_eq!(world.standing(RUST).kind, StandingKind::HeldUnrecorded);
}

#[test]
fn a_decision_does_not_change_what_an_intent_asks_and_what_the_codebase_states_for_it_does() {
    let mut world = World::new();
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    let asked = world.model().intent_fingerprint(&intent(RUST)).unwrap();

    // Adopting it, with who decided and when, changes nothing it asks.
    world.apply(decide(RUST, Decision::Adopted));
    assert_eq!(world.model().intent_fingerprint(&intent(RUST)).unwrap(), asked);
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);

    // Each thing the codebase states for it is part of what is asked here.
    let mut seen = vec![asked];
    for command in [
        Command::SetLocalScope {
            intent: intent(RUST),
            paths: vec!["crates/pricing".into()],
        },
        Command::AddLocalReason {
            intent: intent(RUST),
            text: "Pricing rules change every quarter.".into(),
            kind: ClaimKind::Expectation,
        },
        Command::SetLocalStrategy {
            intent: intent(RUST),
            text: "Keep the pricing rules in the pricing crate.".into(),
        },
    ] {
        world.apply(command);
        let now = world.model().intent_fingerprint(&intent(RUST)).unwrap();
        assert!(!seen.contains(&now), "each statement changes what is asked");
        seen.push(now);
        assert_eq!(
            world.standing(RUST).kind,
            StandingKind::IntentChanged {
                earlier: Some(Outcome::BorneOut)
            }
        );
    }
    // A check of what is asked now clears it.
    world.apply(looked(RUST, Outcome::BorneOut, 3));
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);

    // A decision to put it off stands first, whatever was checked. Its
    // reason is an expectation the codebase states, so it is part of what
    // is asked here.
    let asked = world.model().intent_fingerprint(&intent(RUST)).unwrap();
    world.apply(Command::TakeStance {
        intent: intent(RUST),
        stance: Decision::Deferred,
        reason: Some("After the billing rewrite.".into()),
        by: "Stacey Vetzal".into(),
        at: noon(4),
    });
    assert_eq!(world.standing(RUST).kind, StandingKind::Deferred);
    assert_ne!(world.model().intent_fingerprint(&intent(RUST)).unwrap(), asked);
}

#[test]
fn a_check_from_before_a_decline_counts_again_once_the_intent_is_adopted_after_all() {
    let mut world = World::new();
    world.apply(decide(RUST, Decision::Adopted));
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    let asked = world.model().intent_fingerprint(&intent(RUST));
    world.apply(Command::TakeStance {
        intent: intent(RUST),
        stance: Decision::Declined,
        reason: Some("One crate.".into()),
        by: "Stacey Vetzal".into(),
        at: noon(3),
    });
    assert_eq!(world.standing(RUST).kind, StandingKind::Declined);

    world.apply(decide(RUST, Decision::Adopted));
    assert_eq!(world.model().intent_fingerprint(&intent(RUST)), asked);
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);
}

// The six fields and the scope say what an intent asks. Nothing else does.

/// How an intent that was found held stands after one edit of its atlas
/// record.
#[track_caller]
fn stands_after_edit(key: &str, from: &str, to: &str) -> StandingKind {
    let mut world = World::new();
    world.apply(looked(key, Outcome::BorneOut, 2));
    // What the store read from the atlas records, so that an edit with no
    // effect cannot pass.
    let statements = |world: &World| {
        let mut out = vec![];
        world.store.export(ExportFormat::NQuads, &mut out).unwrap();
        let mut lines: Vec<String> = String::from_utf8(out)
            .unwrap()
            .lines()
            .filter(|line| line.contains("/id/graph/import."))
            .map(Into::into)
            .collect();
        lines.sort();
        lines
    };
    let before = statements(&world);
    world.rewrite(key, |record| record.replacen(from, to, 1));
    world.reopen();
    assert_ne!(statements(&world), before, "the edit of '{from}' should reach the graph");
    world.standing(key).kind
}

#[test]
fn an_edit_of_any_of_the_six_fields_or_the_scope_changes_what_the_intent_asks() {
    for (from, to) in [
        ("capability = \"Rust business", "capability = \"All business"),
        ("threat = \"Async and", "threat = \"Blocking and"),
        ("expectation = \"Rust", "expectation = \"Most Rust"),
        ("strategy = \"Put", "strategy = \"Always put"),
        ("tradeoff = \"Trait", "tradeoff = \"Most trait"),
        // Each thing an evidence requirement says, and one requirement more.
        ("type = \"static-check\"", "type = \"code_review\""),
        ("description = \"Core", "description = \"All core"),
        ("required = true", "required = false"),
        ("language = \"rust\"", "language = \"toml\""),
        ("core-has-no-io.py", "core-names-no-io.py"),
        ("evidence = [", "evidence = [{ type = \"code_review\" }, "),
        // A field taken away.
        ("threat = \"Async and I/O types leak into domain functions.\"", ""),
        ("project = \"fixture\"", "project = \"another\""),
        ("\"docs/rust.md\"]", "\"docs/rust/core.md\"]"),
        ("\"docs/rust.md\"]", "\"docs/rust.md\", \"docs/more.md\"]"),
    ] {
        assert_eq!(
            stands_after_edit(RUST, from, to),
            StandingKind::IntentChanged {
                earlier: Some(Outcome::BorneOut)
            },
            "{from} to {to}"
        );
    }
}

/// The records of codebases hold these fingerprints. If one of them changes, every
/// check that was ever recorded of such an intent stops counting.
#[test]
fn what_an_intent_asks_has_the_fingerprint_it_always_had() {
    let model = World::new().model();
    for (key, fingerprint) in [
        (
            GENERAL,
            "sha256:a3dd6c2a84f7dd8c8a3835a1a95b77cfb68b9196f41641c40ec9dd833a1866d1",
        ),
        (RUST, "sha256:17063eb785d3a0aa9e27110f418b60602d889f7dc4cc3908cb337c18986a71d4"),
    ] {
        assert_eq!(model.intent_fingerprint(&intent(key)).as_deref(), Some(fingerprint), "{key}");
    }
}

#[test]
fn the_linter_and_each_of_its_rules_are_part_of_what_an_intent_asks() {
    let run = "run = \"checks/rust/core-has-no-io.py\"";
    let lint = "tool = \"clippy\", rules = [\"unwrap_used\", \"panic\"]";
    let changed = StandingKind::IntentChanged {
        earlier: Some(Outcome::BorneOut),
    };
    assert_eq!(stands_after_edit(RUST, run, lint), changed);
    for (from, to, kind) in [
        ("\"panic\"", "\"todo\"", changed),
        ("\"panic\"", "\"panic\", \"todo\"", changed),
        (", \"panic\"", "", changed),
        ("clippy", "dylint", changed),
        // The order of the rules says nothing.
        (
            "\"unwrap_used\", \"panic\"",
            "\"panic\", \"unwrap_used\"",
            StandingKind::HeldUnrecorded,
        ),
    ] {
        let mut world = World::new();
        world.rewrite(RUST, |record| record.replacen(run, lint, 1));
        world.reopen();
        world.apply(looked(RUST, Outcome::BorneOut, 4));
        world.rewrite(RUST, |record| record.replacen(from, to, 1));
        world.reopen();
        assert_eq!(world.standing(RUST).kind, kind, "{from} to {to}");
    }
}

#[test]
fn an_edit_of_anything_else_in_the_record_does_not_change_what_the_intent_asks() {
    for (key, from, to) in [
        // The parent: another one, and none.
        (
            RUST,
            "\"specializes\", target = \"craftsperson/isolate-functional-core\"",
            "\"specializes\", target = \"craftsperson/document-public-items\"",
        ),
        (
            RUST,
            "{ type = \"specializes\", target = \"craftsperson/isolate-functional-core\" },",
            "",
        ),
        // The other relations.
        (RUST, "craftsperson/rust/sparse", "craftsperson/document-public-items"),
        (RUST, "\"related-to\"", "\"supersedes\""),
        (RUST, "\"related-to\"", "\"serves\""),
        (RUST, "id = \"fixture", "id = \"renamed"),
        (RUST, "title = \"Isolate", "title = \"Keep apart"),
        (RUST, "category = \"architecture\"", "category = \"testing\""),
        (RUST, "tags = [\"rust\",", "tags = [\"crates\","),
        (RUST, "status = \"hypothesized\"", "status = \"accepted\""),
        (RUST, "confidence = 1\n", "confidence = 0.4\n"),
        // What a source says, and a source taken away.
        (RUST, "type = \"document\"", "type = \"commit\""),
        (RUST, "docs/rust.md#core", "docs/rust.md#edges"),
        (RUST, "Rust form of the rule.", "Where the rule came from."),
        (RUST, "confidence = 1.0", "confidence = 0.2"),
        (
            GENERAL,
            "{ type = \"document\", ref = \"docs/core.md#rules\", summary = \"States the pure core rule.\", confidence = 1.0 },",
            "",
        ),
        // An example changed, and one more.
        (GENERAL, "def total(lines)", "def whole(lines)"),
        (GENERAL, "[examples.python]", "[examples.go]\ngood = \"x\"\n\n[examples.python]"),
    ] {
        assert_eq!(
            stands_after_edit(key, from, to),
            StandingKind::HeldUnrecorded,
            "{from} to {to}"
        );
    }
}

#[test]
fn another_parent_title_status_or_relation_set_in_the_app_leaves_a_check_as_good_as_it_was() {
    let mut world = World::new();
    let other = intent("craftsperson/document-public-items");
    world.apply(decide(RUST, Decision::Adopted));
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    for command in [
        Command::SetSpecializes {
            intent: intent(RUST),
            parent: Some(other.clone()),
        },
        Command::SetSpecializes {
            intent: intent(RUST),
            parent: None,
        },
        Command::SetIntentText {
            intent: intent(RUST),
            field: IntentField::Title,
            text: "Keep effects out of the core".into(),
        },
        Command::SetStatus {
            intent: intent(RUST),
            status: Some(Status::Accepted),
            confidence: Some(0.5),
        },
        Command::MarkRelated {
            intent: intent(RUST),
            other: other.clone(),
        },
        Command::ReplaceIntent {
            old: other,
            new: intent(RUST),
        },
    ] {
        world.apply(command);
        assert_eq!(world.standing(RUST).kind, StandingKind::Held);
    }
    world.reopen();
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);
    // The target did not move, so a check that fails now has found drift.
    world.apply(looked(RUST, Outcome::NotBorneOut, 3));
    assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: true });
}

#[test]
fn a_property_that_is_not_named_as_covered_does_not_count_wherever_it_is_stated() {
    let mut world = World::new();
    world.apply(decide(RUST, Decision::Adopted));
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    // Written by hand, on the shared intent, on the codebase's own, and on
    // the parts of the shared one. `i:addedLater` is in no ontology.
    let everywhere = [
        "intent:craftsperson.rust.isolate-functional-core",
        "intent:local.sample.craftsperson.rust.isolate-functional-core",
        "capability:craftsperson.rust.isolate-functional-core",
        "claim:craftsperson.rust.isolate-functional-core.threat",
        "evidence:craftsperson.rust.isolate-functional-core.1",
    ]
    .map(|subject| {
        format!(
            "{subject} rdfs:label 'A label' ; dcterms:title 'A title' ; i:status 'deprecated' ;
               i:confidence 0.3 ; prov:wasDerivedFrom source:a ; i:addedLater 'Something' .\n"
        )
    })
    .concat();
    let prefixes = "
@prefix i: <https://vetzal.com/ns/intent#> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix capability: <https://vetzal.com/id/capability/> .
@prefix claim: <https://vetzal.com/id/claim/> .
@prefix evidence: <https://vetzal.com/id/evidence/> .
@prefix source: <https://vetzal.com/id/source/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix dcterms: <http://purl.org/dc/terms/> .
@prefix prov: <http://www.w3.org/ns/prov#> .
";
    world
        .files
        .put(sample().join(".intent/more.ttl"), format!("{prefixes}{everywhere}"));
    world.reopen();
    let local = "SELECT ?x { ?x i:addedLater ?y ; i:stance i:adopted }";
    assert_eq!(common::column(&world.store, local).len(), 1);
    let all = "SELECT DISTINCT ?x { ?x i:addedLater ?y }";
    assert_eq!(common::column(&world.store, all).len(), 5);
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);
}

// 2. When the intent asks something else now, the standing says so.

#[test]
fn an_intent_changed_since_its_check_stands_as_changed_whatever_the_check_found() {
    for (outcome, sentence) in [
        (
            Outcome::BorneOut,
            "It was held under the earlier intent and has not been checked against the current one.",
        ),
        (
            Outcome::NotBorneOut,
            "It was not held under the earlier intent and has not been checked against the current one.",
        ),
        (
            Outcome::Undetermined,
            "The check could not tell whether it was held under the earlier intent, and it has not been checked against the current one.",
        ),
        (
            Outcome::DoesNotApply,
            "The earlier intent was found not to apply here, and it has not been checked against the current one.",
        ),
    ] {
        let mut world = World::new();
        world.apply(decide(RUST, Decision::Adopted));
        world.apply(looked(RUST, outcome, 2));
        reword_rust(&world);
        world.reopen();
        let standing = world.standing(RUST);
        assert_eq!(
            standing.kind,
            StandingKind::IntentChanged {
                earlier: Some(outcome)
            }
        );
        assert_eq!(standing.sentence(), format!("{CHANGED} {sentence}"));
        assert_eq!(standing.group(), StandingGroup::NeedsAttention);
        // What was found then is still there to read.
        let observation = standing.observation.as_ref().unwrap();
        assert_eq!(observation.outcome, Some(outcome));
        assert!(observation.intent_changed);
        // The page of the intent says the same.
        let model = world.model();
        assert_eq!(model.intent(&intent(RUST)).unwrap().here.unwrap().kind, standing.kind);
        assert!(
            model.codebase().unwrap().needs_attention().any(|s| s.intent == intent(RUST)),
            "it needs attention"
        );
    }
}

#[test]
fn an_intent_changed_since_a_held_check_is_no_longer_read_as_adopted_by_that_check() {
    let mut world = World::new();
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    assert_eq!(world.standing(RUST).kind, StandingKind::HeldUnrecorded);
    reword_rust(&world);
    world.reopen();
    assert_eq!(
        world.standing(RUST).kind,
        StandingKind::IntentChanged {
            earlier: Some(Outcome::BorneOut)
        }
    );
}

#[test]
fn a_changed_intent_whose_check_recorded_no_outcome_says_only_that_it_is_unchecked() {
    // Written by hand: it keeps what the intent asked and not what was found.
    let records = CHECKED_AT.replace("o:found o:borneOut ;", "")
        + "  o:intentFingerprint 'sha256:0000000000000000000000000000000000000000000000000000000000000000' .";
    let world = World::with_records(&records, FixedRevision::at(Some("abc123")));
    let standing = world.standing(GENERAL);
    assert_eq!(standing.kind, StandingKind::IntentChanged { earlier: None });
    assert_eq!(
        standing.sentence(),
        format!("{CHANGED} It has not been checked against the current one.")
    );
}

// 3. One intent changes, and only that one. The atlas moving on is not a
// change to the check code.

#[test]
fn editing_one_intent_changes_the_standing_of_that_intent_only() {
    let mut world = World::new();
    world.apply(decide(GENERAL, Decision::Adopted));
    world.apply(decide(RUST, Decision::Adopted));
    world.apply(looked(GENERAL, Outcome::BorneOut, 2));
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    let written = world.observations();

    reword_rust(&world);
    let files = files_in(&world.files, "/");
    // The edit is committed to the atlas, so the atlas is at a new commit.
    // Its check code is as it was.
    let check = || vec![TreeEntry::new("checks/rust/core-has-no-io.py", "c4ec")];
    world.reopen_as(FixedRevision {
        atlas: Some(Revision::At("def456".into())),
        commits: vec![("abc123", "", check()), ("def456", "abc123", check())],
        ..FixedRevision::at(Some("abc123"))
    });
    assert_eq!(
        world.standing(RUST).kind,
        StandingKind::IntentChanged {
            earlier: Some(Outcome::BorneOut)
        }
    );
    let other = world.standing(GENERAL);
    assert_eq!(other.kind, StandingKind::Held);
    assert_eq!(other.group(), StandingGroup::Held);
    assert!(
        !other.stale && !other.needs_recheck(),
        "the atlas moved, the check code did not"
    );
    assert!(!other.observation.as_ref().unwrap().intent_changed);
    // Reading changes no record.
    assert_eq!(world.observations(), written);
    assert_eq!(files_in(&world.files, "/"), files);
}

#[test]
fn an_edit_saved_in_the_app_changes_the_standing_of_the_intent_it_edits_only() {
    let mut world = World::new();
    world.apply(looked(GENERAL, Outcome::BorneOut, 2));
    world.apply(looked(RUST, Outcome::NotBorneOut, 2));
    world.apply(Command::SetIntentText {
        intent: intent(GENERAL),
        field: IntentField::Strategy,
        text: "Keep every decision in a pure function.".into(),
    });
    for _ in 0..2 {
        assert_eq!(
            world.standing(GENERAL).kind,
            StandingKind::IntentChanged {
                earlier: Some(Outcome::BorneOut)
            }
        );
        // The Rust intent specializes the edited one. Its own record did not
        // change, so its check still stands.
        assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: false });
        // The edit is in the file of the intent, so a rebuild reads the same.
        world.reopen();
    }
}

#[test]
fn what_supports_or_contests_a_claim_is_not_a_change_to_the_intents_that_rest_on_it() {
    let mut world = World::new();
    world.apply(looked(GENERAL, Outcome::BorneOut, 2));
    let threat = vocab::instance(Kind::Claim, &[GENERAL, "threat"]);
    let mut contest = Draft::default();
    let note = Literal::new_simple_literal("Fast fakes make tangled logic cheap to test.");
    contest.stage_add(Statement::new(threat.clone(), vocab::k("contestedBy"), note).unwrap());
    let contested = world.model().with_draft(&contest);
    assert_eq!(contested.claim(&threat).unwrap().contested_by.len(), 1);
    assert_eq!(contested.standing(&intent(GENERAL)).unwrap().kind, StandingKind::HeldUnrecorded);
    // Rewording the claim is a change to what the intent rests on.
    world.apply(Command::SetClaimText {
        claim: threat,
        text: "Logic tangled with effects cannot be tested at all.".into(),
    });
    assert!(matches!(world.standing(GENERAL).kind, StandingKind::IntentChanged { .. }));
}

/// The files of an atlas: an intent record, a validator, and a page that no
/// check reads.
fn atlas_files(record: &str, check: &str) -> Vec<TreeEntry> {
    vec![
        TreeEntry::new("intents/craftsperson/rust/isolate-functional-core.toml", record),
        TreeEntry::new("checks/rust/core-has-no-io.py", check),
        TreeEntry::new("conventions/cli-ux.md", "d0c5"),
    ]
}

const CHECKED_AT: &str = "
@prefix i: <https://vetzal.com/ns/intent#> .
@prefix o: <https://vetzal.com/ns/observation#> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix codebase: <https://vetzal.com/id/codebase/> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix dcterms: <http://purl.org/dc/terms/> .
codebase:sample a i:Codebase ; dcterms:title 'Sample service' .
intent:local.sample.x a i:Intent ; i:appliesIn codebase:sample ;
  i:specializes intent:craftsperson.isolate-functional-core ; i:stance i:adopted .
observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
  o:inCodebase codebase:sample ; o:found o:borneOut ;
  o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime ;
";

/// The history of an atlas: a start, a commit that changes an intent record
/// only, and a commit that changes the validator.
fn history() -> Vec<(&'static str, &'static str, Vec<TreeEntry>)> {
    vec![
        ("aaa111", "", atlas_files("1111", "c4ec")),
        ("bbb222", "aaa111", atlas_files("2222", "c4ec")),
        ("ccc333", "bbb222", atlas_files("2222", "ed17ed")),
    ]
}

fn atlas_at(commit: &str) -> FixedRevision {
    FixedRevision {
        atlas: Some(Revision::At(commit.into())),
        commits: history(),
        ..FixedRevision::at(Some("abc123"))
    }
}

#[test]
fn a_change_to_check_code_still_reads_as_stale_and_a_change_to_an_intent_record_does_not() {
    let records = format!("{CHECKED_AT}  o:atAtlasRevision 'aaa111' .");
    // Where it was checked.
    let world = World::with_records(&records, atlas_at("aaa111"));
    let standing = world.standing(GENERAL);
    assert!(!standing.stale && standing.observation.as_ref().unwrap().exact);

    // The atlas moved on by a commit that changed an intent record only.
    let world = World::with_records(&records, atlas_at("bbb222"));
    let standing = world.standing(GENERAL);
    assert_eq!(standing.kind, StandingKind::Held);
    assert!(!standing.stale && !standing.needs_recheck());
    assert_eq!(standing.group(), StandingGroup::Held);

    // The validator changed: the measuring tool is not the one that was used.
    let world = World::with_records(&records, atlas_at("ccc333"));
    let standing = world.standing(GENERAL);
    assert_eq!(standing.kind, StandingKind::Held);
    assert!(standing.stale && standing.needs_recheck());
    assert!(standing.observation.as_ref().unwrap().stale);
    assert_eq!(standing.group(), StandingGroup::NeedsAttention);

    // A validator changed on disk and not yet committed counts the same, and
    // an intent record changed on disk does not.
    let unsaved = |files| FixedRevision {
        atlas: Some(Revision::NextAfter("bbb222".into())),
        on_disk: Some(files),
        ..atlas_at("bbb222")
    };
    let world = World::with_records(&records, unsaved(atlas_files("3333", "c4ec")));
    assert!(!world.standing(GENERAL).stale);
    let world = World::with_records(&records, unsaved(atlas_files("2222", "dra47")));
    assert!(world.standing(GENERAL).stale);
}

#[test]
fn a_check_whose_check_code_cannot_be_read_is_stale_when_the_atlas_is_on_another_commit() {
    // The commit the observation names is not in the history that can be
    // read, so the two cannot be compared.
    let records = format!("{CHECKED_AT}  o:atAtlasRevision 'gone999' .");
    let world = World::with_records(&records, atlas_at("bbb222"));
    assert!(world.standing(GENERAL).stale);
    // A check on the next commit that kept no fingerprint cannot be compared
    // either.
    let records = format!("{CHECKED_AT}  o:nextAfterAtlasRevision 'aaa111' .");
    let world = World::with_records(&records, atlas_at("bbb222"));
    assert!(world.standing(GENERAL).stale);
    let world = World::with_records(&records, atlas_at("aaa111"));
    assert!(!world.standing(GENERAL).stale);
}

#[test]
fn a_check_on_the_next_atlas_commit_keeps_a_fingerprint_of_the_check_code_alone() {
    // The atlas has an intent record and a validator not yet committed.
    let pending = FixedRevision {
        atlas: Some(Revision::NextAfter("aaa111".into())),
        on_disk: Some(atlas_files("2222", "ed17ed")),
        ..atlas_at("aaa111")
    };
    let mut world = World::standing_as(pending.clone());
    world.observe_what(&[found(GENERAL, check::Verdict::Held, Value::Null)]);
    assert!(world.observations().contains(
        "    o:nextAfterAtlasRevision \"aaa111\" ;\n    o:atlasTreeFingerprint \"sha256:"
    ));
    assert!(!world.standing(GENERAL).stale);

    // A commit follows with that validator and another wording of the intent
    // record. The check code is what was checked, so the pointer resolves to
    // it, and the check is not stale. The record on disk did not change, so
    // the intent did not either.
    let committed = |record: &str, check: &str| FixedRevision {
        atlas: Some(Revision::At("ddd444".into())),
        commits: vec![
            ("aaa111", "", atlas_files("1111", "c4ec")),
            ("ddd444", "aaa111", atlas_files(record, check)),
        ],
        ..FixedRevision::at(Some("abc123"))
    };
    world.reopen_as(committed("4444", "ed17ed"));
    let resolutions = world.store.resolutions();
    assert_eq!(resolutions.len(), 1);
    assert_eq!(resolutions[0].verdict, Verdict::Resolved("ddd444".into()));
    let standing = world.standing(GENERAL);
    assert!(!standing.stale);
    assert_eq!(standing.kind, StandingKind::HeldUnrecorded);

    // A commit with another validator is not what was checked.
    world.reopen_as(committed("2222", "0ther"));
    assert_eq!(world.store.resolutions()[0].verdict, Verdict::Differs);
    assert!(world.standing(GENERAL).stale);
}

#[test]
fn a_fingerprint_kept_when_it_covered_the_intent_records_too_reads_as_older_check_code() {
    // Written before the scope was narrowed: a hash over the intent records
    // and the validators. It is not migrated, and it matches nothing.
    let records = format!(
        "{CHECKED_AT}  o:nextAfterAtlasRevision 'aaa111' ;
           o:atlasTreeFingerprint 'sha256:0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f' ."
    );
    let pending = FixedRevision {
        atlas: Some(Revision::NextAfter("aaa111".into())),
        on_disk: Some(atlas_files("1111", "c4ec")),
        ..atlas_at("aaa111")
    };
    let world = World::with_records(&records, pending);
    let standing = world.standing(GENERAL);
    assert!(standing.stale && standing.needs_recheck());
    // It makes no claim about the intent.
    assert_eq!(standing.kind, StandingKind::Held);
    let world = World::with_records(&records, atlas_at("bbb222"));
    assert_eq!(world.store.resolutions()[0].verdict, Verdict::Differs);
}

// 4. An observation without the fingerprint makes no claim.

#[test]
fn an_observation_without_the_fingerprint_makes_no_claim_about_the_intent() {
    let records = format!("{CHECKED_AT}  o:atAtlasRevision 'abc123' .");
    let mut world = World::with_records(&records, FixedRevision::at(Some("abc123")));
    assert_eq!(world.standing(GENERAL).kind, StandingKind::Held);
    world.rewrite(GENERAL, |record| record.replace("pure functions", "plain functions"));
    world.reopen();
    let standing = world.standing(GENERAL);
    assert_eq!(standing.kind, StandingKind::Held);
    assert_eq!(standing.sentence(), "Adopted and held here.");
    let observation = standing.observation.unwrap();
    assert_eq!(observation.intent_fingerprint, None);
    assert!(!observation.intent_changed);
}

#[test]
fn a_run_of_checks_keeps_what_each_intent_asked_so_a_later_edit_shows() {
    let mut world = World::new();
    world.observe();
    assert_eq!(world.observations().matches(" a o:Observation ;").count(), 5);
    // Two of the five intents are not in this atlas, so what they asked is
    // not known.
    assert_eq!(world.observations().matches("o:intentFingerprint \"sha256:").count(), 3);
    reword_rust(&world);
    world.reopen();
    assert_eq!(
        world.standing(RUST).kind,
        StandingKind::IntentChanged {
            earlier: Some(Outcome::NotBorneOut)
        }
    );
    // The check runs again on the intent as it is now.
    world.observe();
    assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: false });
}

// 5. A fresh observation clears it, and a failure then is not drift.

#[test]
fn a_fresh_check_of_a_changed_intent_clears_it_and_a_failure_is_not_held_and_not_drifted() {
    let mut world = World::new();
    world.apply(decide(RUST, Decision::Adopted));
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);
    reword_rust(&world);
    world.reopen();
    assert!(matches!(world.standing(RUST).kind, StandingKind::IntentChanged { .. }));

    // The code does not meet the intent as it is now. It did not move away:
    // the target moved.
    world.apply(looked(RUST, Outcome::NotBorneOut, 5));
    let standing = world.standing(RUST);
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: false });
    assert_eq!(standing.sentence(), "Adopted here, but the latest check found it is not held.");
    let observation = standing.observation.as_ref().unwrap();
    assert!(!observation.held_before && !observation.intent_changed);
    assert!(!world.observations().contains("o:heldBefore"), "{}", world.observations());
    assert_eq!(world.observations().matches(" a o:Observation ;").count(), 1);
    // A later failure of the same intent is still not drift.
    world.apply(looked(RUST, Outcome::NotBorneOut, 6));
    assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: false });
    // Once it is held, it is held, and a failure after that is drift again.
    world.apply(looked(RUST, Outcome::BorneOut, 7));
    assert_eq!(world.standing(RUST).kind, StandingKind::Held);
    world.apply(looked(RUST, Outcome::NotBorneOut, 8));
    assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: true });
}

#[test]
fn drift_under_an_earlier_intent_is_not_carried_to_a_check_of_the_current_one() {
    let mut world = World::new();
    world.apply(decide(RUST, Decision::Adopted));
    world.apply(looked(RUST, Outcome::BorneOut, 2));
    world.apply(looked(RUST, Outcome::NotBorneOut, 3));
    assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: true });
    assert!(world.observations().contains("o:heldBefore true"));

    reword_rust(&world);
    world.reopen();
    assert_eq!(
        world.standing(RUST).kind,
        StandingKind::IntentChanged {
            earlier: Some(Outcome::NotBorneOut)
        }
    );
    world.apply(looked(RUST, Outcome::NotBorneOut, 5));
    assert_eq!(world.standing(RUST).kind, StandingKind::NotHeld { drifted: false });
    assert!(!world.observations().contains("o:heldBefore"));
}

#[test]
fn a_hold_found_by_a_check_with_no_fingerprint_still_counts_as_held_before() {
    // The earlier check makes no claim about the intent it read, so what it
    // found carries over as it always did.
    let records = format!("{CHECKED_AT}  o:atAtlasRevision 'abc123' .");
    let mut world = World::with_records(&records, FixedRevision::at(Some("abc123")));
    world.apply(looked(GENERAL, Outcome::NotBorneOut, 5));
    assert_eq!(world.standing(GENERAL).kind, StandingKind::NotHeld { drifted: true });
}
