//! The real computer.
use super::{
    Computer, cache,
    listing::{committed, contents, line, wanted},
};
use crate::Error;
use alloy_graph::{
    env::{Clock, RevisionGateway, SystemClock},
    files::{DiskFiles, FileGateway},
    git::{self, GitRevision},
};
use std::{
    io,
    path::{Path, PathBuf},
};

/// The computer that this program runs on.
#[derive(Debug, Clone, Default)]
pub struct ThisComputer {
    /// The folder for copies. `None` for the user's cache.
    cache: Option<PathBuf>,
}

impl ThisComputer {
    /// This computer, with another folder than the user's cache for the copies of
    /// commits.
    ///
    /// A test on disk uses it, to leave the user's cache alone. A program uses
    /// `ThisComputer::default()`.
    ///
    /// ```
    /// use alloy_workbench::computer::{Computer, ThisComputer};
    /// use std::sync::Arc;
    ///
    /// // Nothing is read or written until the computer is asked for something.
    /// let computer: Arc<dyn Computer> = Arc::new(ThisComputer::with_cache("/tmp/copies"));
    /// ```
    pub fn with_cache(folder: impl Into<PathBuf>) -> Self {
        Self {
            cache: Some(folder.into()),
        }
    }
}

impl Computer for ThisComputer {
    fn files(&self) -> Box<dyn FileGateway> {
        Box::new(DiskFiles)
    }

    fn revisions(&self) -> Box<dyn RevisionGateway> {
        Box::new(GitRevision)
    }

    fn clock(&self) -> Box<dyn Clock> {
        Box::new(SystemClock)
    }

    fn current_folder(&self) -> io::Result<PathBuf> {
        std::env::current_dir()
    }

    fn checkout_around(&self, folder: &Path) -> Option<PathBuf> {
        line(git::read(folder, &["rev-parse", "--show-toplevel"], b"")?).map(PathBuf::from)
    }

    fn is_in_git(&self, folder: &Path) -> bool {
        git::read(folder, &["rev-parse", "--git-dir"], b"").is_some()
    }

    fn commit_named(&self, folder: &Path, name: &str) -> Option<String> {
        object_named(folder, &format!("{name}^{{commit}}"))
    }

    fn copy_of_commit(&self, folder: &Path, commit: &str) -> Result<Option<PathBuf>, Error> {
        let read = || {
            let tree = object_named(folder, &format!("{commit}:./"))?;
            let entries = committed(&git::read(folder, &["ls-tree", "-r", "-z", commit], b"")?)?;
            let printed = git::read(folder, &["cat-file", "--batch"], wanted(&entries).as_bytes())?;
            Some((tree, contents(entries, &printed)?))
        };
        let Some((tree, files)) = read() else {
            return Ok(None);
        };
        let cache = match &self.cache {
            Some(folder) => folder.clone(),
            None => cache::of_the_user(|variable| std::env::var_os(variable))?,
        };
        cache::write_once(&cache.join(cache::COPIES), &tree, &files).map(Some)
    }

    fn name_in_git(&self, folder: &Path) -> Option<String> {
        line(git::read(folder, &["config", "user.name"], b"")?)
    }

    fn user_name(&self) -> Option<String> {
        ["USER", "USERNAME"]
            .into_iter()
            .filter_map(|variable| std::env::var(variable).ok())
            .find(|name| !name.trim().is_empty())
    }

    fn home_folder(&self) -> Option<PathBuf> {
        std::env::home_dir()
    }
}

/// The full name that git gives something.
fn object_named(folder: &Path, name: &str) -> Option<String> {
    line(git::read(folder, &["rev-parse", "--verify", "--end-of-options", name], b"")?)
}
