//! Language packs: how a language checks the general intents, said in a file
//! of the language and not in the records of the intents.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, GraphStore, Revision, Statement, TreeEntry,
    domain::{
        Decision, EvidenceView, Guide, NoRecordReason, Outcome, Standing, StandingKind,
        commands::{Command, IntentField, stage},
    },
    model::{NamedNode, Term},
    store::ExportFormat,
    vocab::{self, Kind},
};
use chrono::{TimeZone, Utc};
use common::{
    CountingIds, FixedRevision, ask, build_from, evidence, project, repo_with, sentences,
};
use std::{fs, path::PathBuf};

const GENERAL: &str = "team/say-why";
const OTHER: &str = "team/keep-it-small";
const RUST: &str = "team/rust/no-panic";

const GENERAL_TEXT: &str = r#"id = "say-why"
title = "Say why"
category = "words"
status = "accepted"
capability = "A reader learns why."
threat = "A reader undoes a decision."
expectation = "People change code they did not write."
strategy = "Write down why."
tradeoff = "Words have to be kept."
evidence = [
  { type = "review", description = "A person reads it.", required = true },
  { type = "review", description = "Another person reads it.", required = true },
]
"#;

const RUST_PACK: &str = r#"# How Rust is checked.
[[checks]]
intent = "team/say-why"
type = "static-check"
run = "checks/rust/say-why.sh"
description = "Each public item says why."
required = true

[[checks]]
intent = "team/say-why"
type = "lint"
tool = "clippy"
rules = ["missing_docs_in_private_items", "missing_errors_doc"]
description = "Clippy asks for words."
"#;

const PHOENIX_PACK: &str = r#"
[[checks]]
intent = "team/say-why"
type = "static-check"
run = "checks/phoenix/say-why.sh"
description = "Each component says why."
"#;

const ECOSYSTEMS: &str = "[rust]\n[elixir]\n[phoenix]\nimplies = ['elixir']\n";

/// A catalogue without packs, and a codebase that adopted the general intent
/// and has seen it held.
struct World {
    dir: tempfile::TempDir,
    ids: CountingIds,
}

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

/// The files of the catalogue's check code at three commits: with no pack, with
/// one, and with another text in it. The words beside a pack are not code.
fn history() -> Vec<(&'static str, &'static str, Vec<TreeEntry>)> {
    let check = || TreeEntry::new("checks/rust/say-why.sh", "c4ec");
    let pack = |text| TreeEntry::new("packs/rust/pack.toml", text);
    let beside = || {
        [
            TreeEntry::new("packs/rust/README.md", "d0c5"),
            TreeEntry::new("packs/rust/fixtures/a.rs", "5a4e"),
        ]
    };
    vec![
        ("aaa111", "", vec![check()]),
        ("bbb222", "aaa111", vec![check(), pack("1111")]),
        ("ccc333", "bbb222", [vec![check(), pack("1111")], beside().into()].concat()),
        ("ddd444", "ccc333", vec![check(), pack("2222")]),
    ]
}

fn catalogue_at(commit: &str) -> FixedRevision {
    FixedRevision {
        atlas: Some(Revision::At(commit.into())),
        commits: history(),
        ..FixedRevision::at(Some("abc123"))
    }
}

impl World {
    fn new() -> Self {
        let world = Self {
            dir: tempfile::tempdir().unwrap(),
            ids: common::ids(5),
        };
        world.write("ecosystems.toml", ECOSYSTEMS);
        world.write(&record(GENERAL), GENERAL_TEXT);
        world.write(&record(OTHER), "title = \"Keep it small\"\n");
        world.write(&record(RUST), "title = \"Do not panic\"\n");
        repo_with(world.dir.path(), &[]);
        world
    }

    /// The same with the packs of Rust and Phoenix.
    fn with_packs() -> Self {
        let world = Self::new();
        world.pack("rust", RUST_PACK);
        world.pack("phoenix", PHOENIX_PACK);
        world
    }

    fn catalogue(&self) -> PathBuf {
        self.dir.path().join("catalogue")
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.catalogue().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn pack(&self, name: &str, text: &str) {
        self.write(&pack_path(name), text);
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.catalogue().join(path)).unwrap()
    }

    fn store_at(&self, revisions: FixedRevision) -> GraphStore {
        build_from(&self.catalogue(), &self.dir.path().join("sample"), revisions)
    }

    fn store(&self) -> GraphStore {
        self.store_at(catalogue_at("aaa111"))
    }

    fn model(&self) -> DomainModel {
        self.store().domain().unwrap()
    }

    fn evidence(&self, key: &str) -> Vec<EvidenceView> {
        self.model().intent(&intent(key)).unwrap().evidence
    }

    fn save(&self, commands: &[Command]) {
        let mut store = self.store();
        let draft = self.draft(&store, commands);
        store.commit(&draft).unwrap();
    }

    fn draft(&self, store: &GraphStore, commands: &[Command]) -> Draft {
        let (model, mut draft) = (store.domain().unwrap(), Draft::default());
        for command in commands {
            stage(command, &model.with_draft(&draft), &self.ids, &mut draft).unwrap();
        }
        draft
    }

    /// Adopt the general intent and record that it was seen held.
    fn hold(&self) {
        self.save(&[adopt(GENERAL), seen_held(GENERAL)]);
    }

    /// How the general intent stands with the catalogue at a commit.
    fn standing_at(&self, commit: &str) -> Standing {
        let model = self.store_at(catalogue_at(commit)).domain().unwrap();
        model.standing(&intent(GENERAL)).unwrap()
    }
}

fn record(key: &str) -> String {
    format!("intents/{key}.toml")
}

fn pack_path(name: &str) -> String {
    format!("packs/{name}/pack.toml")
}

fn adopt(key: &str) -> Command {
    Command::TakeStance {
        intent: intent(key),
        stance: Decision::Adopted,
        reason: None,
        by: "Robin Example".into(),
        at: Utc.with_ymd_and_hms(2026, 12, 3, 12, 0, 0).unwrap(),
    }
}

fn seen_held(key: &str) -> Command {
    Command::RecordObservation {
        intent: intent(key),
        outcome: Outcome::BorneOut,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Robin Example".into(),
        at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
    }
}

/// Each piece of evidence as "description, language, pack".
fn said(evidence: &[EvidenceView]) -> Vec<String> {
    let or_none = |text: &Option<String>| text.clone().unwrap_or("-".into());
    evidence
        .iter()
        .map(|one| {
            let text = one.description.as_ref().unwrap();
            format!("{}, {}, {}", text.value, or_none(&one.language), or_none(&one.pack))
        })
        .collect()
}

fn of_pack(world: &World, pack: &str) -> EvidenceView {
    let found = world.evidence(GENERAL);
    found.into_iter().find(|one| one.pack.as_deref() == Some(pack)).unwrap()
}

/// The full text of a store, as it is written out.
fn exported(store: &GraphStore) -> Vec<String> {
    let mut out = vec![];
    store.export(ExportFormat::NQuads, &mut out).unwrap();
    let mut lines: Vec<String> =
        String::from_utf8(out).unwrap().lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

#[test]
fn the_checks_of_a_pack_are_evidence_of_the_intent_and_say_where_they_are_from() {
    let world = World::with_packs();
    assert_eq!(
        said(&world.evidence(GENERAL)),
        [
            "A person reads it., -, -",
            "Another person reads it., -, -",
            "Each component says why., phoenix, phoenix",
            "Each public item says why., rust, rust",
            "Clippy asks for words., rust, rust",
        ]
    );
    let of_rust = of_pack(&world, "rust");
    assert_eq!(of_rust.from_pack().as_deref(), Some("from the rust pack"));
    assert_eq!(of_rust.run.as_deref(), Some("checks/rust/say-why.sh"));
    assert_eq!(of_rust.required, Some(true));
    let lint = &world.evidence(GENERAL)[4];
    assert_eq!(lint.tool.as_deref(), Some("clippy"));
    assert_eq!(lint.rules, ["missing_docs_in_private_items", "missing_errors_doc"]);
    assert!(world.evidence(OTHER).is_empty());
    let store = world.store();
    assert_eq!((store.report().packs, store.report().records), (2, 3));
    assert!(store.report().pack_warnings.is_empty());
}

#[test]
fn a_pack_is_kept_apart_from_what_the_intent_asks_and_says_its_file() {
    let store = World::with_packs().store();
    let ask = |pattern: &str| {
        ask(
            &store,
            &format!(
                "PREFIX i: <https://vetzal.com/ns/intent#> PREFIX intent: <https://vetzal.com/id/intent/> ASK {{ {pattern} }}"
            ),
        )
    };
    assert!(ask(
        "GRAPH ?file { ?check a i:EvidenceRequirement ; i:evidenceOf intent:team.say-why }"
    ));
    assert!(ask(
        "GRAPH ?file { ?check i:evidenceOf intent:team.say-why } GRAPH ?about { ?file i:sourcePath 'packs/rust/pack.toml' }"
    ));
    assert!(!ask("?check i:evidenceOf ?one . ?other i:requiresEvidence ?check"));
}

#[test]
fn a_catalogue_without_packs_says_nothing_about_them() {
    let world = World::new();
    let without = exported(&world.store());
    assert!(!without.iter().any(|line| line.contains("/packs.")));
    // Neither a folder with no pack in it, nor any other file, says anything.
    world.write("packs/rust/notes.toml", "not = toml =");
    world.write("packs/README.md", "Words.");
    world.write("packs/rust/deeper/pack.toml", RUST_PACK);
    assert_eq!(exported(&world.store()), without);
    assert_eq!(world.store().report().packs, 0);
    assert!(world.store().report().parse_failures.is_empty());
}

#[test]
fn what_an_intent_asks_is_the_same_with_and_without_a_pack() {
    let world = World::new();
    let asked = |world: &World| world.model().intent_fingerprint(&intent(GENERAL)).unwrap();
    let before = asked(&world);
    world.pack("rust", RUST_PACK);
    assert_eq!(asked(&world), before);
    world.pack("rust", &RUST_PACK.replace("says why", "says a lot"));
    world.pack("phoenix", PHOENIX_PACK);
    assert_eq!(asked(&world), before);
    // The same check in the record of the intent is something it asks.
    let entry = "  { type = \"static-check\", language = \"rust\", run = \"checks/a\" },\n]";
    world.write(&record(GENERAL), &GENERAL_TEXT.replace(']', entry));
    assert_ne!(asked(&world), before);
}

#[test]
fn a_pack_that_comes_changes_or_goes_leaves_the_intent_unchanged() {
    let world = World::new();
    world.hold();
    let held = |commit: &str| {
        let standing = world.standing_at(commit);
        assert_eq!(standing.kind, StandingKind::Held, "{commit}");
        standing.stale
    };
    assert!(!held("aaa111"));
    // It is check code, so an earlier check is older than what checks now. That
    // is all that a pack does, for the language of the codebase or for another.
    world.pack("phoenix", PHOENIX_PACK);
    assert!(held("bbb222"));
    world.pack("phoenix", &PHOENIX_PACK.replace("says why", "explains itself"));
    assert!(held("ddd444"));
    fs::remove_dir_all(world.catalogue().join("packs")).unwrap();
    assert!(!held("aaa111"));
}

#[test]
fn what_is_written_beside_a_pack_does_not_make_a_check_older() {
    let world = World::with_packs();
    world.save(&[adopt(GENERAL)]);
    let mut store = world.store_at(catalogue_at("bbb222"));
    let draft = world.draft(&store, &[seen_held(GENERAL)]);
    store.commit(&draft).unwrap();
    // The words and the samples of a pack came, and then its text changed.
    assert!(!world.standing_at("ccc333").stale);
    assert!(world.standing_at("ddd444").stale);
}

#[test]
fn a_check_of_a_pack_is_for_its_language_and_for_nested_ones() {
    let world = World::with_packs();
    let model = world.model();
    let checked = |ecosystems: &[&str]| {
        let found = model.without_record(&[project("", ecosystems)]);
        found.iter().find(|one| one.intent == intent(GENERAL)).unwrap().why
    };
    assert_eq!(checked(&["rust"]), NoRecordReason::NoResult);
    assert_eq!(checked(&["elixir", "phoenix"]), NoRecordReason::NoResult);
    // Phoenix is more than Elixir, so its pack says nothing about Elixir alone.
    assert_eq!(checked(&["elixir"]), NoRecordReason::NoCheck);
    assert_eq!(model.checked_languages().into_iter().collect::<Vec<_>>(), ["phoenix", "rust"]);
}

#[test]
fn guidance_has_the_checks_of_the_packs_for_the_codebase() {
    let world = World::with_packs();
    world.save(&[adopt(GENERAL)]);
    let model = world.model();
    let guide = |ecosystem: &str| -> Guide {
        let guidance = model.guidance(&[project("", &[ecosystem])]);
        guidance.adopted.into_iter().next().unwrap()
    };
    let (rust, elixir) = (guide("rust"), guide("elixir"));
    assert_eq!(rust.lints.len(), 1);
    assert_eq!(rust.lints[0].tool, "clippy");
    assert!(elixir.lints.is_empty());
}

#[test]
fn a_pack_at_fault_is_left_out_and_everything_else_loads() {
    let world = World::with_packs();
    world.pack("elixir", "checks = [");
    world.pack("fortran", PHOENIX_PACK);
    let stray = "\n[[checks]]\nintent = \"team/gone\"\nrun = \"checks/a\"\n";
    world.pack("rust", &format!("{RUST_PACK}{stray}"));
    let store = world.store();
    let report = store.report();
    let failed: Vec<&str> = report.parse_failures.iter().map(|one| one.path.as_str()).collect();
    assert_eq!(failed, ["packs/elixir/pack.toml", "packs/fortran/pack.toml"]);
    assert_eq!(
        report.pack_warnings,
        [
            "packs/rust/pack.toml: checks[3].intent is left out. The catalogue has no intent 'team/gone'."
        ]
    );
    assert_eq!(world.evidence(GENERAL).len(), 5);
    assert_eq!(report.records, 3);
}

#[test]
fn an_edit_of_the_check_of_a_pack_is_refused_and_names_the_file() {
    let world = World::with_packs();
    let mut store = world.store();
    let model = store.domain().unwrap();
    let check = of_pack(&world, "rust").iri;
    let refusal = "That check is from the rust pack, which is written by hand, so nothing was changed. Change packs/rust/pack.toml instead.";
    for command in [
        Command::EditEvidence {
            evidence: check.clone(),
            input: evidence("review", "Someone reads it.", false),
        },
        Command::RemoveEvidence {
            intent: intent(GENERAL),
            evidence: check.clone(),
        },
    ] {
        let mut draft = Draft::default();
        let error = stage(&command, &model, &world.ids, &mut draft).unwrap_err();
        assert_eq!(error.to_string(), refusal);
        assert!(draft.is_empty());
    }
    // Nor can it be done one statement at a time.
    let link = |subject: &NamedNode, property: &str, object: &NamedNode| {
        Statement::new(subject.clone(), vocab::i(property), Term::from(object.clone())).unwrap()
    };
    let of_general = link(&check, "evidenceOf", &intent(GENERAL));
    let renumbered = vocab::instance(Kind::Evidence, &["packs/rust", GENERAL, "9"]);
    let (mut removed, mut added, mut asked) =
        (Draft::default(), Draft::default(), Draft::default());
    removed.stage_remove(of_general);
    added.stage_add(link(&renumbered, "evidenceOf", &intent(GENERAL)));
    asked.stage_add(link(&intent(GENERAL), "requiresEvidence", &check));
    for draft in [removed, added, asked] {
        assert_eq!(store.would_write(&draft).unwrap_err().to_string(), refusal);
        assert_eq!(store.commit(&draft).unwrap_err().to_string(), refusal);
    }
    assert_eq!(world.text(&pack_path("rust")), RUST_PACK);
    assert_eq!(world.text(&record(GENERAL)), GENERAL_TEXT);
}

#[test]
fn the_rest_of_an_intent_that_a_pack_checks_is_edited_as_before() {
    let world = World::with_packs();
    let own = world.evidence(GENERAL)[0].iri.clone();
    let commands = [
        Command::SetIntentText {
            intent: intent(GENERAL),
            field: IntentField::Title,
            text: "Say why, not what".into(),
        },
        Command::RemoveEvidence {
            intent: intent(GENERAL),
            evidence: own,
        },
        Command::AddEvidence {
            intent: intent(GENERAL),
            input: evidence("test", "A test fails.", true),
        },
    ];
    let store = world.store();
    let draft = world.draft(&store, &commands);
    assert!(!sentences(&store.domain().unwrap(), &draft).join(" ").contains("pack"));
    let checks = said(&world.evidence(GENERAL)).split_off(2);
    world.save(&commands);
    let now = world.evidence(GENERAL);
    assert_eq!(said(&now)[..2], ["Another person reads it., -, -", "A test fails., -, -"]);
    assert_eq!(said(&now)[2..], checks);
    let names: Vec<String> =
        now.iter().map(|one| vocab::key(&one.iri, Kind::Evidence).unwrap()).collect();
    assert_eq!(
        names,
        [
            "team/say-why/1",
            "team/say-why/2",
            "packs/phoenix/team/say-why/1",
            "packs/rust/team/say-why/1",
            "packs/rust/team/say-why/2",
        ]
    );
    let text = world.text(&record(GENERAL));
    assert!(
        text.contains("title = \"Say why, not what\"") && !text.contains("pack"),
        "{text}"
    );
    assert_eq!(world.text(&pack_path("rust")), RUST_PACK);
}

#[test]
fn a_pack_at_fault_does_not_stop_an_edit_of_an_intent() {
    let world = World::with_packs();
    world.pack("elixir", "checks = [");
    let stray = "\n[[checks]]\nintent = \"team/gone\"\nrun = \"checks/a\"\n";
    world.pack("rust", &format!("{RUST_PACK}{stray}"));
    world.save(&[Command::SetIntentText {
        intent: intent(GENERAL),
        field: IntentField::Title,
        text: "Say why, not what".into(),
    }]);
    assert!(world.text(&record(GENERAL)).contains("title = \"Say why, not what\""));
}

#[test]
fn no_intent_can_have_the_folder_of_the_packs_as_its_first() {
    let world = World::new();
    world.write("intents/packs/rust.toml", "title = \"A clash\"\n");
    let store = world.store();
    let failures = &store.report().parse_failures;
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].path, "intents/packs/rust.toml");
    // Another folder of that name is no clash.
    world.write("intents/team/packs/rust.toml", "title = \"No clash\"\n");
    assert_eq!(world.store().report().parse_failures.len(), 1);
}
