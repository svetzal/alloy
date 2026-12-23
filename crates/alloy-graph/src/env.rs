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
    /// read. A file has the same entry here as in [`Self::committed_tree`] of a
    /// commit that has it, also when its name is not text.
    fn working_tree(&self, tree: &Path) -> Option<Vec<TreeEntry>>;

    /// Every file of a commit, under `tree`. `None` when the commit is not
    /// known.
    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>>;

    /// The commits in the history of the current head that come right after
    /// `commit`: those that have it as a parent.
    ///
    /// When `commit` is not in that history, it can have been amended or rebased. The
    /// commits there that it became are then looked at: those with the same author at
    /// the same time. One with the same files stands in for `commit`, and those that
    /// have it as a parent are given. One with other files took in what was to come
    /// next, and is given itself.
    ///
    /// Empty when no commit came after it yet, when nothing in the history is what it
    /// became, and when it is not known.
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
