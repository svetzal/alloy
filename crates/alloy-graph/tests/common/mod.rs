//! Fixed effects and fixture paths shared by the integration tests.
#![allow(dead_code)]
use alloy_graph::{
    Environment, GraphStore, Inputs, Revision, Scope, TreeEntry,
    env::{Clock, IdSource, RevisionGateway},
    repository::FOLDER,
    store::{ExportFormat, QueryOutcome},
};
use chrono::{DateTime, TimeZone, Utc};
use std::{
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
            Scope::Only(_) => self.records.clone(),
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

pub fn environment(seed: u32) -> Environment {
    Environment {
        clock: Box::new(FixedClock),
        ids: Box::new(CountingIds {
            seed,
            next: AtomicU32::new(1),
        }),
        revisions: Box::new(FixedRevision::at(Some("abc123"))),
        agent: "Test Author".into(),
    }
}

pub fn atlas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/atlas")
}

pub fn inputs(journal: &Path) -> Inputs {
    Inputs {
        atlas: atlas(),
        journal: Some(journal.into()),
        repository: None,
    }
}

/// The fixture repository, which is never written to.
pub fn fixture_repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/repo")
}

/// A copy of the fixture repository in `dir`, safe to write to.
pub fn copy_repo(dir: &Path) -> PathBuf {
    let root = dir.join("sample");
    std::fs::create_dir_all(root.join(FOLDER)).unwrap();
    for entry in std::fs::read_dir(fixture_repo().join(FOLDER)).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), root.join(FOLDER).join(entry.file_name())).unwrap();
    }
    root
}

/// A repository in `dir` with the given record files and nothing else.
pub fn repo_with(dir: &Path, files: &[(&str, &str)]) -> PathBuf {
    let root = dir.join("sample");
    std::fs::create_dir_all(root.join(FOLDER)).unwrap();
    for (name, text) in files {
        std::fs::write(root.join(FOLDER).join(name), text).unwrap();
    }
    root
}

/// The fixture atlas with a repository open.
pub fn build_with_repo(journal: &Path, repository: &Path, seed: u32) -> GraphStore {
    build_standing(journal, repository, seed, FixedRevision::at(Some("abc123")))
}

/// The fixture atlas with a repository open, the trees standing as given.
pub fn build_standing(
    journal: &Path,
    repository: &Path,
    seed: u32,
    revisions: FixedRevision,
) -> GraphStore {
    let inputs = Inputs {
        repository: Some(repository.into()),
        ..inputs(journal)
    };
    let env = Environment {
        revisions: Box::new(revisions),
        ..environment(seed)
    };
    GraphStore::build(&inputs, env).unwrap()
}

/// A copy of the fixture atlas in `dir`, safe to change.
pub fn copy_atlas(dir: &Path) -> PathBuf {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let root = dir.join("atlas");
    copy(&atlas(), &root);
    root
}

/// An atlas of the caller's own with a repository open, the trees standing
/// as given.
pub fn build_from(
    atlas: &Path,
    journal: &Path,
    repository: &Path,
    seed: u32,
    revisions: FixedRevision,
) -> GraphStore {
    let inputs = Inputs {
        atlas: atlas.into(),
        journal: Some(journal.into()),
        repository: Some(repository.into()),
    };
    let env = Environment {
        revisions: Box::new(revisions),
        ..environment(seed)
    };
    GraphStore::build(&inputs, env).unwrap()
}

pub fn build(journal: &Path, seed: u32) -> GraphStore {
    GraphStore::build(&inputs(journal), environment(seed)).unwrap()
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
