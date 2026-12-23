//! Fixed effects and fixture paths shared by the integration tests.
#![allow(dead_code)]
use alloy_graph::{
    DomainModel, Draft, Environment, GraphStore, Inputs, Revision, Scope, Statement, TreeEntry,
    Written,
    domain::{
        ClaimKind, Status,
        check::{Location, Report, Run, Verdict},
        commands::{Command, stage},
        new_intent::{EvidenceInput, NewIntent},
        shared::NewClaim,
    },
    ecosystems::Project,
    env::{Clock, IdSource, RevisionGateway},
    files::{FileGateway, MemoryFiles},
    model::{NamedNode, Term},
    repository::FOLDER,
    store::{ExportFormat, QueryOutcome},
    vocab::{self, Kind},
};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};
use uuid::Uuid;

pub const INTENT: &str = "<https://vetzal.com/id/intent/craftsperson.isolate-functional-core>";
pub const RUST_INTENT: &str =
    "<https://vetzal.com/id/intent/craftsperson.rust.isolate-functional-core>";
pub const SPARSE: &str = "<https://vetzal.com/id/intent/craftsperson.rust.sparse>";
pub const TITLE: &str = "<http://purl.org/dc/terms/title>";

pub struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 9, 30, 0).unwrap()
    }
}

/// Identifiers that count up from a seed, so two stores never collide.
pub struct CountingIds {
    seed: u32,
    next: AtomicU32,
}

impl IdSource for CountingIds {
    fn next_id(&self) -> Uuid {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        Uuid::from_u128((u128::from(self.seed) << 32) | u128::from(n))
    }
}

pub fn ids(seed: u32) -> CountingIds {
    CountingIds {
        seed,
        next: AtomicU32::new(1),
    }
}

/// Where each tree stands, as the test says: the atlas, the code of the
/// open repository, and each of its record files.
#[derive(Clone, Default)]
pub struct FixedRevision {
    pub atlas: Option<Revision>,
    pub code: Option<Revision>,
    pub records: Option<Revision>,
    /// The files on disk, the same for every tree.
    pub on_disk: Option<Vec<TreeEntry>>,
    /// The commits that exist: its name, its parent and its files.
    pub commits: Vec<(&'static str, &'static str, Vec<TreeEntry>)>,
}

impl FixedRevision {
    /// Every tree at the same clean commit, or with no history.
    pub fn at(commit: Option<&str>) -> Self {
        let revision = commit.map(|commit| Revision::At(commit.into()));
        Self {
            atlas: revision.clone(),
            code: revision.clone(),
            records: revision,
            ..Self::default()
        }
    }
}

impl RevisionGateway for FixedRevision {
    fn revision(&self, _tree: &Path, scope: Scope<'_>) -> Option<Revision> {
        match scope {
            Scope::Whole => self.atlas.clone(),
            Scope::Without(_) => self.code.clone(),
            Scope::Only(_) | Scope::OnlyCode { .. } => self.records.clone(),
        }
    }

    fn working_tree(&self, _tree: &Path) -> Option<Vec<TreeEntry>> {
        self.on_disk.clone()
    }

    fn committed_tree(&self, _tree: &Path, commit: &str) -> Option<Vec<TreeEntry>> {
        self.commits
            .iter()
            .find(|(name, ..)| *name == commit)
            .map(|(.., files)| files.clone())
    }

    fn children(&self, _tree: &Path, commit: &str) -> Vec<String> {
        self.commits
            .iter()
            .filter(|(_, parent, _)| *parent == commit)
            .map(|(name, ..)| (*name).to_owned())
            .collect()
    }
}

/// The effects of a test, with these files in memory: a store that is built with
/// them does no I/O.
pub fn environment_on(files: &MemoryFiles) -> Environment {
    Environment {
        clock: Box::new(FixedClock),
        revisions: Box::new(FixedRevision::at(Some("abc123"))),
        files: Box::new(files.clone()),
    }
}

/// Each file with this path in `tests/fixtures`, and its text.
macro_rules! fixture_files {
    ($($path:literal),* $(,)?) => {
        [$(($path, include_str!(concat!("../fixtures/", $path)))),*]
    };
}

/// Every file of the fixture atlas and the fixture repository. A test in
/// `tests/files.rs` says when one is missing.
pub const FIXTURES: [(&str, &str); 9] = fixture_files![
    "atlas/intents/craftsperson/broken.toml",
    "atlas/intents/craftsperson/document-public-items.toml",
    "atlas/intents/craftsperson/isolate-functional-core.toml",
    "atlas/intents/craftsperson/odd-relation.toml",
    "atlas/intents/craftsperson/rust/isolate-functional-core.toml",
    "atlas/intents/craftsperson/rust/sparse.toml",
    "repo/.intent/codebase.ttl",
    "repo/.intent/intents.ttl",
    "repo/.intent/observations.ttl",
];

/// The fixture atlas and the fixture repository in memory, at the paths that
/// they have on disk, so [`fixture`] and [`fixture_repo`] name them. They are the
/// caller's own, and safe to write to.
pub fn fixtures_in_memory() -> MemoryFiles {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    MemoryFiles::new(FIXTURES.map(|(path, text)| (folder.join(path), text)))
}

pub fn atlas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/atlas")
}

/// The fixture atlas, which is never written to.
pub fn fixture() -> Inputs {
    Inputs {
        atlas: Some(atlas()),
        editable: false,
        repository: None,
    }
}

/// A project in this folder of a codebase, with no other around it.
pub fn project(folder: &str, ecosystems: &[&str]) -> Project {
    Project {
        folder: folder.into(),
        ..Project::at_root(ecosystems.iter().map(|name| (*name).to_owned()).collect())
    }
}

/// The fixture repository, which is never written to.
pub fn fixture_repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/repo")
}

/// A codebase in memory, named "sample".
pub fn sample() -> PathBuf {
    "/world/sample".into()
}

/// The fixture atlas in memory, and the [`sample`] codebase with these record files
/// and nothing else.
pub fn codebase_with(records: &[(&str, &str)]) -> MemoryFiles {
    let files = fixtures_in_memory();
    files.put_folder(sample().join(FOLDER));
    for (name, text) in records {
        files.put(sample().join(FOLDER).join(name), *text);
    }
    files
}

/// The fixture atlas in memory, and the [`sample`] codebase with the records of the
/// fixture repository.
pub fn fixture_codebase() -> MemoryFiles {
    let records: Vec<_> = FIXTURES
        .iter()
        .filter_map(|(path, text)| Some((path.strip_prefix("repo/.intent/")?, *text)))
        .collect();
    codebase_with(&records)
}

/// The fixture atlas, which is only read, with the [`sample`] codebase open.
pub fn build_with_repo(files: &MemoryFiles) -> GraphStore {
    let inputs = Inputs {
        repository: Some(sample()),
        ..fixture()
    };
    GraphStore::build(&inputs, environment_on(files)).unwrap()
}

/// The fixture atlas, to edit, with the [`sample`] codebase open, the trees standing
/// as given.
pub fn build_to_edit(files: &MemoryFiles, revisions: FixedRevision) -> GraphStore {
    let inputs = Inputs {
        editable: true,
        repository: Some(sample()),
        ..fixture()
    };
    let env = Environment {
        revisions: Box::new(revisions),
        ..environment_on(files)
    };
    GraphStore::build(&inputs, env).unwrap()
}

/// Every file in a folder and below it, with what it holds. Two of these are the
/// same when nothing was written, made or removed there.
pub fn files_in(files: &MemoryFiles, folder: impl AsRef<Path>) -> BTreeMap<PathBuf, String> {
    files
        .walk(folder.as_ref(), Box::new(|_, _| false))
        .into_iter()
        .filter(|entry| !entry.is_folder)
        .map(|entry| (entry.path.clone(), files.read(&entry.path).unwrap()))
        .collect()
}

/// The fixture atlas alone, which is only read.
pub fn build_fixture() -> GraphStore {
    GraphStore::build(&fixture(), environment_on(&fixtures_in_memory())).unwrap()
}

pub fn ask(store: &GraphStore, sparql: &str) -> bool {
    match store.query(sparql).unwrap() {
        QueryOutcome::Boolean(answer) => answer,
        other => panic!("expected a boolean, got {other:?}"),
    }
}

/// The first column of a SELECT as plain text, sorted.
pub fn column(store: &GraphStore, sparql: &str) -> Vec<String> {
    match store.query(sparql).unwrap() {
        QueryOutcome::Solutions { rows, .. } => {
            let mut values: Vec<String> = rows
                .into_iter()
                .map(|row| match row.into_iter().next().flatten() {
                    Some(alloy_graph::model::Term::Literal(literal)) => literal.value().to_owned(),
                    Some(term) => term.to_string(),
                    None => String::new(),
                })
                .collect();
            values.sort();
            values
        }
        other => panic!("expected solutions, got {other:?}"),
    }
}

/// Every quad as a sorted list of N-Quads lines.
pub fn quads(store: &GraphStore) -> Vec<String> {
    let mut out = vec![];
    store.export(ExportFormat::NQuads, &mut out).unwrap();
    let mut lines: Vec<String> =
        String::from_utf8(out).unwrap().lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

/// A run of checks on the given day of December 2026.
pub fn run(day: u32) -> Run {
    Run {
        by: "assay 1.2.0".into(),
        at: Utc.with_ymd_and_hms(2026, 12, day, 12, 0, 0).unwrap(),
    }
}

/// What a check found, with nothing said about it.
pub fn found(key: &str, verdict: Verdict, signals: Value) -> Report {
    Report {
        intent: vocab::instance(Kind::Intent, &[key]),
        answers: None,
        required: Some(true),
        verdict,
        evidence: vec![],
        signals: signals.as_object().cloned().unwrap_or_default(),
        locations: vec![],
    }
}

/// What five checks found: two intents held that the fixture atlas does not
/// have, the Rust intent not held, one that does not apply and one the check
/// could not tell.
pub fn reports(model: &DomainModel) -> Vec<Report> {
    let place = |path: &str, line| Location {
        path: path.into(),
        line,
    };
    let rust = "craftsperson/rust/isolate-functional-core";
    let rust_intent = vocab::instance(Kind::Intent, &[rust]);
    vec![
        found(
            "craftsperson/rust/centralize-curated-lint-policy",
            Verdict::Held,
            json!({
                "cargo_lint_tables": ["clippy", "rust"],
                "cargo_lints": {"clippy": ["all"], "rust": ["unsafe_code"]},
                "crate_level_lint_attributes": ["allow (dead_code)"],
                "members_without_lint_inheritance": []
            }),
        ),
        Report {
            locations: vec![place("tests/common/mod.rs", Some(23))],
            ..found(
                "craftsperson/rust/prefer-fakes-at-boundaries",
                Verdict::Held,
                json!({
                    "owned_traits": ["Clock", "IdSource", "RevisionGateway"],
                    "test_fakes": [
                        {"trait": "Clock", "type": "FixedClock", "where": "tests/common/mod.rs:23"},
                        {"trait": "IdSource", "type": "CountingIds", "where": "tests/common/mod.rs:35"},
                        {"trait": "RevisionGateway", "type": "FixedRevision", "where": "tests/common/mod.rs:51"}
                    ]
                }),
            )
        },
        Report {
            answers: model.intent(&rust_intent).map(|intent| intent.evidence[0].iri.clone()),
            evidence: vec![
                "1 core crate depends on an I/O crate".into(),
                "2 crates read.".into(),
            ],
            locations: vec![
                place("crates/pricing/Cargo.toml", Some(14)),
                place("crates/tax/Cargo.toml", None),
            ],
            ..found(
                rust,
                Verdict::NotHeld,
                json!({
                    "core_crates": ["pricing", "tax"],
                    "core_crates_with_io_dependencies": [{
                        "crate": "pricing",
                        "dependency": "reqwest",
                        "where": "crates/pricing/Cargo.toml:14"
                    }]
                }),
            )
        },
        Report {
            required: Some(false),
            ..found("craftsperson/rust/sparse", Verdict::DoesNotApply, json!({}))
        },
        found(
            "craftsperson/isolate-functional-core",
            Verdict::NoVerdict("KeyError: 'business_rule_pattern'".into()),
            json!({}),
        ),
    ]
}

/// The same five, with every intent that was not held now held.
pub fn passing(model: &DomainModel) -> Vec<Report> {
    let mut reports = reports(model);
    for report in &mut reports {
        if report.verdict == Verdict::NotHeld {
            report.verdict = Verdict::Held;
        }
    }
    reports
}

/// A store with edits laid over it.
///
/// Some things that the model understands have no place in a file, such as an
/// intent with two threats. They are laid over what the store holds, as they
/// are before a save, and so is every edit of a catalogue that is only read.
/// An edit that has a place in the files is saved.
pub struct Desk {
    pub store: GraphStore,
    pub edits: Draft,
    pub ids: CountingIds,
    last: Draft,
}

impl Desk {
    pub fn new(store: GraphStore) -> Self {
        Self {
            store,
            edits: Draft::default(),
            ids: ids(9),
            last: Draft::default(),
        }
    }

    pub fn model(&self) -> DomainModel {
        self.store.domain().unwrap().with_draft(&self.edits)
    }

    /// Stage a command on top of what the draft already holds.
    pub fn stage(&self, draft: &mut Draft, command: &Command) -> Option<NamedNode> {
        stage(command, &self.model().with_draft(draft), &self.ids, draft).unwrap()
    }

    /// Stage one command and keep it.
    pub fn apply(&mut self, command: Command) -> Option<NamedNode> {
        let mut draft = Draft::default();
        let created = self.stage(&mut draft, &command);
        self.keep(draft);
        created
    }

    /// Save edits, or lay them over the store when no file has a place for
    /// them.
    pub fn keep(&mut self, draft: Draft) {
        if self.store.would_write(&draft).is_ok_and(|files| files != Written::default()) {
            self.store.commit(&draft).unwrap();
        } else {
            for statement in draft.removes() {
                self.edits.stage_remove(statement.clone());
            }
            for statement in draft.adds() {
                self.edits.stage_add(statement.clone());
            }
        }
        self.last = draft;
    }

    /// The edit that takes the latest one back.
    pub fn undone(&self) -> Draft {
        let mut back = Draft::default();
        for statement in self.last.adds() {
            back.stage_remove(statement.clone());
        }
        for statement in self.last.removes() {
            back.stage_add(statement.clone());
        }
        back
    }

    /// The sentences of the latest edit.
    pub fn told(&self) -> Vec<String> {
        sentences(&self.model(), &self.last)
    }

    /// The message of a command that must be refused. The draft stays empty.
    pub fn refusal(&self, command: Command) -> String {
        let mut draft = Draft::default();
        let error = stage(&command, &self.model(), &self.ids, &mut draft).unwrap_err();
        assert!(draft.is_empty(), "a refused command staged something");
        error.to_string()
    }

    /// State something that no command states.
    pub fn say(&mut self, statements: impl IntoIterator<Item = (NamedNode, NamedNode, Term)>) {
        let mut draft = Draft::default();
        for (subject, predicate, object) in statements {
            draft.stage_add(Statement::new(subject, predicate, object).unwrap());
        }
        self.keep(draft);
    }

    /// Take back something that no command takes back.
    pub fn unsay(&mut self, subject: &NamedNode, predicate: NamedNode, object: &NamedNode) {
        let mut draft = Draft::default();
        draft.stage_remove(Statement::new(subject.clone(), predicate, object.clone()).unwrap());
        self.keep(draft);
    }

    /// A claim that stands on its own and that no intent uses.
    pub fn new_claim(&mut self, text: &str, kind: ClaimKind) -> NamedNode {
        let name = self.ids.next_id().to_string();
        self.apply(Command::CreateClaim(Box::new(NewClaim {
            key: ["made", &name].join("/"),
            kind,
            text: text.into(),
            case_of: vec![],
            cases: vec![],
        })))
        .unwrap()
    }

    /// Rest an intent on a claim that is there.
    pub fn rest(&mut self, intent: &NamedNode, claim: &NamedNode) {
        self.say([(intent.clone(), vocab::i("restsOn"), claim.clone().into())]);
    }
}

pub fn sentences(model: &DomainModel, draft: &Draft) -> Vec<String> {
    model.describe_draft(draft).into_iter().map(|sentence| sentence.text).collect()
}

/// A new intent that a catalogue would take.
pub fn new_intent(key: &str, title: &str) -> NewIntent {
    let name = key.rsplit('/').next().unwrap();
    NewIntent {
        key: key.into(),
        id: ["fixture.intent.", name].concat(),
        title: title.into(),
        category: "architecture".into(),
        status: Status::Proposed,
        confidence: None,
        capability: "Anyone can find their way around.".into(),
        threat: "A large module hides its mistakes.".into(),
        expectation: "Modules are read more than written.".into(),
        strategy: "Split a module when it has two reasons to change.".into(),
        tradeoff: "There are more files.".into(),
        evidence: evidence("review", "A reviewer names the one reason.", true),
    }
}

pub fn evidence(kind: &str, description: &str, required: bool) -> EvidenceInput {
    EvidenceInput {
        kind: kind.into(),
        description: description.into(),
        required: Some(required),
    }
}
