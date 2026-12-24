//! The computer that a front end runs on, behind one gateway.
//!
//! Everything that opening a catalogue and a codebase needs from outside goes
//! through a [`Computer`]: files, the current folder, git, the clock and who uses it.
//! [`ThisComputer`] is the real one. [`MemoryComputer`] is one in memory, for a test
//! or an example. Whoever opens a session says which it means.
//!
//! No method here decides what an answer means. What to tell a person, and whether
//! something is wrong, is for the caller to say, so it is the same on both.
use crate::Error;
use alloy_graph::{
    env::{Clock, RevisionGateway},
    files::FileGateway,
};
use std::{
    io,
    path::{Path, PathBuf},
};

mod cache;
mod listing;
mod memory;
mod this;

pub use memory::MemoryComputer;
pub use this::ThisComputer;

/// What a front end takes from the computer that it runs on. Git is only read.
pub trait Computer: Send + Sync {
    /// Its files.
    fn files(&self) -> Box<dyn FileGateway>;

    /// Where its git checkouts stand.
    fn revisions(&self) -> Box<dyn RevisionGateway>;

    /// Its clock.
    fn clock(&self) -> Box<dyn Clock>;

    /// The folder that the program was started in.
    fn current_folder(&self) -> io::Result<PathBuf>;

    /// The top folder of the git checkout that a folder is in. `None` when it is in
    /// none.
    fn checkout_around(&self, folder: &Path) -> Option<PathBuf>;

    /// True when git keeps a history for a folder, even one with no commit yet.
    fn is_in_git(&self, folder: &Path) -> bool;

    /// The full name of a commit that git knows by this name. `None` when there is
    /// no such commit.
    fn commit_named(&self, folder: &Path, name: &str) -> Option<String>;

    /// The path in full of a copy of a folder as a commit left it, outside the
    /// checkout. `None` when git cannot read the folder there. It is an error when
    /// the copy cannot be written.
    fn copy_of_commit(&self, folder: &Path, commit: &str) -> Result<Option<PathBuf>, Error>;

    /// The name that git records for a person who commits in a checkout, as it was
    /// written. `None` when git has none, or cannot say.
    fn name_in_git(&self, folder: &Path) -> Option<String>;

    /// The name that the person who uses the computer has there. `None` when it is
    /// not known.
    fn user_name(&self) -> Option<String>;

    /// The home folder of that person, as the computer names it. `None` when it is not
    /// known.
    fn home_folder(&self) -> Option<PathBuf>;
}
