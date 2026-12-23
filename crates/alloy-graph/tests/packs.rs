//! Language packs: how a language checks the general intents, said in a file
//! of the language and not in the records of the intents.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, Environment, GraphStore, Inputs, Revision, Statement, TreeEntry,
    domain::{
        Decision, EvidenceView, Guide, NoRecordReason, Outcome, Standing, StandingKind,
        commands::{Command, IntentField, stage},
    },
    files::{FileGateway, FileKind, MemoryFiles},
    model::{NamedNode, Term},
    store::ExportFormat,
    vocab::{self, Kind},
};
use chrono::{TimeZone, Utc};
use common::{
    CountingIds, FixedRevision, ask, environment_on, evidence, new_intent, project, sentences,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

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
run = "packs/rust/checks/say-why.sh"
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
run = "packs/phoenix/checks/say-why.sh"
description = "Each component says why."
"#;

const ECOSYSTEMS: &str = "[rust]\n[elixir]\n[phoenix]\nimplies = ['elixir']\n";

/// A catalogue without packs in `/world/catalogue`, and a codebase with no records
/// in `/world/sample`.
struct World {
    files: MemoryFiles,
    ids: CountingIds,
}

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

/// The files of the catalogue's check code at three commits: with no pack, with
/// one, and with another text in it. The words beside a pack are not code.
fn history() -> Vec<(&'static str, &'static str, Vec<TreeEntry>)> {
    let check = || TreeEntry::new("packs/rust/checks/say-why.sh", "c4ec");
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
            files: MemoryFiles::default(),
            ids: common::ids(5),
        };
        world.write("ecosystems.toml", ECOSYSTEMS);
        world.write(&record(GENERAL), GENERAL_TEXT);
        world.write(&record(OTHER), "title = \"Keep it small\"\n");
        world.write(&record(RUST), "title = \"Do not panic\"\n");
        world.files.put_folder("/world/sample/.intent");
        world
    }

    /// The same with the packs of Rust and Phoenix.
    fn with_packs() -> Self {
        let world = Self::new();
        world.pack("rust", RUST_PACK);
        world.pack("phoenix", PHOENIX_PACK);
        world
    }

    fn write(&self, path: &str, text: &str) {
        self.files.put(in_catalogue(path), text);
    }

    fn take_out(&self, path: &str) {
        self.files.take_out(in_catalogue(path));
    }

    /// Every file there is, with its text.
    fn everything(&self) -> BTreeMap<PathBuf, String> {
        self.files
            .walk(Path::new("/world"), Box::new(|_, _| false))
            .into_iter()
            .filter(|entry| !entry.is_folder)
            .map(|entry| (entry.path.clone(), self.files.read(&entry.path).unwrap()))
            .collect()
    }

    fn pack(&self, name: &str, text: &str) {
        self.write(&pack_path(name), text);
    }

    fn text(&self, path: &str) -> String {
        self.files.read(&in_catalogue(path)).unwrap()
    }

    fn store_at(&self, revisions: FixedRevision) -> GraphStore {
        let inputs = Inputs {
            atlas: Some(in_catalogue("")),
            editable: true,
            repository: Some("/world/sample".into()),
        };
        let env = Environment {
            revisions: Box::new(revisions),
            ..environment_on(&self.files)
        };
        GraphStore::build(&inputs, env).unwrap()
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

/// A path in the catalogue, in full.
fn in_catalogue(path: &str) -> PathBuf {
    Path::new("/world/catalogue").join(path)
}

/// A sound record of an intent for one ecosystem.
fn specific(key: &str) -> String {
    let (_, name) = key.rsplit_once('/').unwrap();
    GENERAL_TEXT
        .replace("id = \"say-why\"", &format!("id = \"{name}\""))
        .replace("title = \"Say why\"", &format!("title = \"{name}\""))
}

/// The path of a record in a pack.
fn in_pack(pack: &str, key: &str) -> String {
    format!("packs/{pack}/intents/{key}.toml")
}

/// The entries of a catalogue with a record and a check in a pack.
fn pack_entries(record: &str, check: &str) -> Vec<TreeEntry> {
    vec![
        TreeEntry::new("intents/team/say-why.toml", "9e4e4a1"),
        TreeEntry::new("packs/rust/intents/team/rust/no-panic.toml", record),
        TreeEntry::new("packs/rust/checks/adherence/src/intents/no_panic.rs", check),
    ]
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
    assert_eq!(of_rust.run.as_deref(), Some("packs/rust/checks/say-why.sh"));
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
    world.take_out("packs");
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
    let before = world.everything();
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
    assert_eq!(world.everything(), before);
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

#[test]
fn a_record_that_moves_to_a_pack_is_the_record_of_the_same_intent() {
    let world = World::new();
    world.write(&record(RUST), &specific(RUST));
    world.save(&[adopt(RUST), seen_held(RUST), adopt(GENERAL)]);
    let seen = |world: &World| {
        let model = world.model();
        let standing = model.standing(&intent(RUST)).unwrap();
        let asked = model.intent_fingerprint(&intent(RUST)).unwrap();
        (standing.kind, standing.stale, asked, said(&world.evidence(RUST)))
    };
    // Where the record comes from is the one thing that differs.
    let but_for_the_path = |world: &World| -> Vec<String> {
        let lines = exported(&world.store());
        lines.into_iter().filter(|line| !line.contains("sourcePath")).collect()
    };
    let (before, all) = (seen(&world), but_for_the_path(&world));
    assert_eq!((before.0, before.1), (StandingKind::Held, false));

    world.write(&in_pack("rust", RUST), &specific(RUST));
    world.take_out(&record(RUST));
    assert_eq!(seen(&world), before);
    assert_eq!(but_for_the_path(&world), all);
    assert!(
        exported(&world.store())
            .iter()
            .any(|line| line.contains(&in_pack("rust", RUST)))
    );
    assert_eq!(world.model().record_path(RUST), in_pack("rust", RUST));
    assert_eq!(world.model().record_path(GENERAL), record(GENERAL));
    // A pack needs no list of checks.
    assert_eq!((world.store().report().records, world.store().report().packs), (3, 0));
}

#[test]
fn a_record_in_a_pack_is_edited_where_it_is() {
    let world = World::with_packs();
    let path = in_pack("rust", RUST);
    world.take_out(&record(RUST));
    world.write(&path, &specific(RUST));
    let mut store = world.store();
    let commands = [
        Command::SetIntentText {
            intent: intent(RUST),
            field: IntentField::Title,
            text: "Never panic".into(),
        },
        Command::RemoveEvidence {
            intent: intent(RUST),
            evidence: vocab::instance(Kind::Evidence, &[RUST, "1"]),
        },
    ];
    let draft = world.draft(&store, &commands);
    assert_eq!(store.would_write(&draft).unwrap().catalogue, std::slice::from_ref(&path));
    assert_eq!(store.commit(&draft).unwrap().catalogue, std::slice::from_ref(&path));
    let text = world.text(&path);
    assert!(text.contains("title = \"Never panic\"") && !text.contains("A person reads it."));
    assert!(!world.files.is_there(&in_catalogue(&record(RUST))));

    // What is refused names the same file.
    let last = Command::RemoveEvidence {
        intent: intent(RUST),
        evidence: world.evidence(RUST)[0].iri.clone(),
    };
    let draft = world.draft(&store, &[last]);
    let refused = store.commit(&draft).unwrap_err().to_string();
    assert_eq!(
        refused,
        format!(
            "Nothing was saved, because {path} would have no evidence, and a record needs that. Say it, or leave that change out."
        )
    );
    world.write(&path, &text.replace("Never panic", "Do not panic"));
    let again = Command::SetIntentText {
        intent: intent(RUST),
        field: IntentField::Title,
        text: "Keep calm".into(),
    };
    let draft = world.draft(&store, &[again]);
    let refused = store.commit(&draft).unwrap_err().to_string();
    assert!(
        refused.starts_with(&format!("{path} changed on disk since it was read")),
        "{refused}"
    );
}

#[test]
fn a_new_intent_goes_in_the_pack_of_its_ecosystem_when_that_holds_records() {
    let world = World::with_packs();
    let create = |world: &World, key: &str| {
        let mut store = world.store();
        let shown = store.domain().unwrap().record_path(key);
        let draft = world.draft(&store, &[Command::CreateIntent(Box::new(new_intent(key, key)))]);
        let written = store.commit(&draft).unwrap().catalogue;
        assert_eq!(written, std::slice::from_ref(&shown));
        assert_eq!(world.files.kind(&in_catalogue(&shown)), Some(FileKind::File));
        assert_eq!(world.model().record_path(key), shown);
        shown
    };
    // The packs have checks and no folder of records.
    assert_eq!(create(&world, "team/rust/one"), "intents/team/rust/one.toml");
    world.files.put_folder(in_catalogue("packs/rust/intents"));
    world.files.put_folder(in_catalogue("packs/elixir/intents"));
    assert_eq!(create(&world, "team/rust/two"), in_pack("rust", "team/rust/two"));
    assert_eq!(
        create(&world, "team/elixir/phoenix/three"),
        in_pack("elixir", "team/elixir/phoenix/three")
    );
    assert_eq!(create(&world, "team/four"), "intents/team/four.toml");
    // Its key is taken, wherever its record is.
    let model = world.model();
    assert_eq!(
        model.check_new_key("team/rust/two").unwrap_err().to_string(),
        "The catalogue has packs/rust/intents/team/rust/two.toml already. Choose another name for the file."
    );
}

#[test]
fn two_records_of_one_intent_are_never_both_read() {
    let world = World::new();
    world.write(&in_pack("rust", RUST), "title = \"In the Rust pack\"\n");
    world.write(&in_pack("elixir", RUST), "title = \"In the Elixir pack\"\n");
    let title = |world: &World| world.model().intent(&intent(RUST)).unwrap().title.value;
    let failures = |world: &World| -> Vec<String> {
        let store = world.store();
        let failures = &store.report().parse_failures;
        failures.iter().map(|one| format!("{}: {}", one.path, one.message)).collect()
    };
    let unused = |path: &str, used: &str| {
        format!(
            "{path}: {used} is the record of the same intent, 'team/rust/no-panic'. That one is used, and this one is not."
        )
    };
    let (rust, elixir) = (in_pack("rust", RUST), in_pack("elixir", RUST));
    assert_eq!(title(&world), "Do not panic");
    assert_eq!(failures(&world), [unused(&elixir, &record(RUST)), unused(&rust, &record(RUST))]);
    assert_eq!(world.store().report().records, 3);
    // Without the one at the root, it is the first by the name of the pack.
    world.take_out(&record(RUST));
    assert_eq!(title(&world), "In the Elixir pack");
    assert_eq!(failures(&world), [unused(&rust, &elixir)]);
}

#[test]
fn a_record_in_a_pack_that_cannot_be_read_is_named_by_its_own_path() {
    let world = World::new();
    world.write(&in_pack("rust", "team/rust/broken"), "title = ");
    let store = world.store();
    let failures = &store.report().parse_failures;
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].path, in_pack("rust", "team/rust/broken"));
    assert_eq!(store.report().records, 3);
}

#[test]
fn an_edit_of_a_record_in_a_pack_does_not_make_checks_older() {
    let world = World::new();
    let at = |commit: &str| FixedRevision {
        atlas: Some(Revision::At(commit.into())),
        commits: vec![
            ("aaa111", "", pack_entries("1111", "c0de")),
            ("bbb222", "aaa111", pack_entries("2222", "c0de")),
            ("ccc333", "bbb222", pack_entries("2222", "0ther")),
        ],
        ..FixedRevision::at(Some("abc123"))
    };
    let mut store = world.store_at(at("aaa111"));
    let draft = world.draft(&store, &[adopt(GENERAL), seen_held(GENERAL)]);
    store.commit(&draft).unwrap();
    let stale = |commit: &str| {
        let model = world.store_at(at(commit)).domain().unwrap();
        model.standing(&intent(GENERAL)).unwrap().stale
    };
    assert!(!stale("aaa111"));
    assert!(!stale("bbb222"));
    // A folder called intents in the code of a check is code.
    assert!(stale("ccc333"));
}
