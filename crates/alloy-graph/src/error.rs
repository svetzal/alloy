//! The error type of the core library.
use std::path::PathBuf;

/// Everything that can go wrong in the core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file or directory could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// A journal line is not a valid change set.
    #[error("{path}: line {line}: {message}")]
    Journal {
        /// The journal file.
        path: PathBuf,
        /// One-based line number.
        line: usize,
        /// What is wrong with the line.
        message: String,
    },
    /// An ontology file is not valid Turtle.
    #[error("ontology {name}: {message}")]
    Ontology {
        /// Which ontology.
        name: String,
        /// The parser message.
        message: String,
    },
    /// Text is not a valid IRI, literal or statement.
    #[error("{0}")]
    InvalidTerm(String),
    /// A SPARQL query failed to parse or run.
    #[error("{0}")]
    Query(String),
    /// A change set with no adds and no removes was committed.
    #[error("the change set is empty")]
    EmptyChangeSet,
    /// No change set has the given id.
    #[error("no change set has the id {0}")]
    UnknownChangeSet(uuid::Uuid),
    /// A command was refused. The message is written for the person editing.
    #[error("{0}")]
    Command(String),
    /// What was asked for is missing or cannot be read. The message is written
    /// for the person who asked.
    #[error("{0}")]
    Reading(String),
    /// The store failed.
    #[error("store: {0}")]
    Store(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub(crate) fn store(error: impl std::fmt::Display) -> Self {
        Self::Store(error.to_string())
    }
}
