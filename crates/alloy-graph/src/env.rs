//! Effects the core needs from outside: files, time, identifiers and the
//! revisions of the checkouts. Tests supply fixed versions.
use crate::{
    files::FileGateway,
    revision::{Revision, Scope, TreeEntry},
};
use chrono::{DateTime, Utc};
use std::path::Path;
use uuid::Uuid;

/// A source of the current time.
pub trait Clock: Send + Sync {
    /// The current time.
    fn now(&self) -> DateTime<Utc>;
}

/// A source of new identifiers.
pub trait IdSource: Send + Sync {
    /// A new identifier.
    fn next_id(&self) -> Uuid;
}

/// Reads where a checkout stands in its history.
pub trait RevisionGateway: Send + Sync {
    /// The commit the checkout at `tree` is on, and whether the files in
    /// `scope` are as that commit left them. `None` when it has no history.
    fn revision(&self, tree: &Path, scope: Scope<'_>) -> Option<Revision>;

    /// Every file in the checkout at `tree` as it is on disk now: tracked
    /// files and untracked files that are not ignored. Reading it writes
    /// nothing, in the checkout or in its history. `None` when it cannot be
    /// read.
    fn working_tree(&self, tree: &Path) -> Option<Vec<TreeEntry>>;

    /// Every file of a commit, under `tree`. `None` when the commit is not
    /// known.
    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>>;

    /// The commits that have `commit` as a parent and are part of the
    /// history of the current head.
    fn children(&self, tree: &Path, commit: &str) -> Vec<String>;
}

/// The effects handed to a store.
pub struct Environment {
    /// The time that the files were read.
    pub clock: Box<dyn Clock>,
    /// The atlas revision reader.
    pub revisions: Box<dyn RevisionGateway>,
    /// The files of the catalogue and of the open repository.
    pub files: Box<dyn FileGateway>,
}

/// The system clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Random version 4 identifiers.
pub struct RandomIds;

impl IdSource for RandomIds {
    fn next_id(&self) -> Uuid {
        Uuid::new_v4()
    }
}
