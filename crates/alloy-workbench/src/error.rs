//! What can go wrong between a front end and the catalogue and codebase that it
//! works on.
use crate::{names::NameError, session::NO_RECORDS, settings::FILE};
use std::{io, path::PathBuf};

/// What to do when the codebase that was named is not one.
pub(crate) const NAME_THE_CODEBASE: &str = "Name the folder of the codebase with --repo DIR";

/// What to do when the catalogue that was named is not one.
pub(crate) const NAME_THE_CATALOGUE: &str =
    "Name a checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one";

/// Why something in this library could not be done.
///
/// Each variant is a thing that a caller can tell apart, and its message is written
/// for the person who asked. What led to it is its
/// [source](std::error::Error::source), and is not in the message. A front end that
/// prints an error prints the sources too, as [`Printed::of`](crate::Printed::of) does.
///
/// Finding an intent by name fails in ways of its own, which are in [`NameError`].
///
/// ```
/// use alloy_workbench::{Error, Places, computer::MemoryComputer};
/// use std::error::Error as _;
///
/// let nowhere = Places {
///     repo: Some("/work/nowhere".into()),
///     catalogue: None,
/// };
/// let error = nowhere.codebase(&MemoryComputer::default()).unwrap_err();
/// assert_eq!(
///     error.to_string(),
///     "the folder /work/nowhere cannot be read. Name the folder of the codebase with --repo DIR"
/// );
/// assert!(error.source().is_some());
/// assert!(matches!(error, Error::Folder { .. }));
/// ```
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A folder that a person named, or started the program in, cannot be read.
    #[error("{folder} cannot be read. {next}")]
    Folder {
        /// The folder, as a person knows it, such as "the current folder".
        folder: String,
        /// What to do about it, as a sentence with no stop at its end.
        next: &'static str,
        /// What the computer said.
        source: io::Error,
    },
    /// Nothing names a catalogue.
    #[error(
        "no catalogue is named. Give a git checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one"
    )]
    NoCatalogue,
    /// The catalogue is there, and the commit to read is not to be had. Its working
    /// files can still be read.
    #[error("{0}")]
    NoCommit(String),
    /// What was named as a catalogue, or the commit of it, holds no intents.
    #[error("{0}")]
    NotACatalogue(String),
    /// The options and the current folder lead to no codebase.
    #[error("{0}")]
    CodebaseNotFound(String),
    /// Something was asked about the codebase, and only a catalogue was read.
    #[error("no codebase is open. Start again with --repo DIR to open one")]
    NoCodebase,
    /// Something is to be recorded about a codebase that is not described yet.
    #[error("{}", NO_RECORDS)]
    NoRecords,
    /// A record of the codebase cannot be read.
    #[error("the record {path} cannot be read: {message}. Take it back from git, or correct it")]
    Record {
        /// The file, from the root of the codebase.
        path: String,
        /// What is wrong with it.
        message: String,
    },
    /// Nobody can be named as the one who decides.
    #[error(
        "a decision is recorded with a name. Set yours with: git config --global user.name \"Your Name\""
    )]
    NoAuthor,
    /// The computer names no folder for a cache.
    #[error(
        "there is no cache folder to write the catalogue to. Set XDG_CACHE_HOME to a folder, in full"
    )]
    NoCache,
    /// The copy of a commit cannot be written.
    #[error("the catalogue cannot be written to the cache in {}", .folder.display())]
    Cache {
        /// The folder for the copies.
        folder: PathBuf,
        /// What the computer said.
        source: io::Error,
    },
    /// The settings of the codebase cannot be used.
    #[error("{} cannot be used", FILE)]
    Settings(#[source] SettingsProblem),
    /// The graph refused something, or could not read it.
    #[error(transparent)]
    Graph(#[from] alloy_graph::Error),
}

/// What is wrong with the settings of a codebase.
#[derive(Debug, thiserror::Error)]
pub enum SettingsProblem {
    /// The file cannot be read.
    #[error(transparent)]
    Unreadable(#[from] io::Error),
    /// It is not TOML, or has something that settings do not have.
    #[error(transparent)]
    Malformed(#[from] toml::de::Error),
    /// A table is for a name that leads to no one intent.
    #[error(transparent)]
    Name(#[from] NameError),
    /// Two tables are for the same intent, by different names.
    #[error("[check.\"{name}\"] is for an intent that has another table")]
    Repeated {
        /// The name in the second table.
        name: String,
    },
}
