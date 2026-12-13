//! Alloy's intent graph: vocabulary, the TOML to RDF projection, the journal,
//! the derived store, edit operations and the rules for how an intent stands
//! in a codebase. The command lines and the desktop app use it, so an
//! intent stands the same way wherever it is looked at. Time, identifiers, the atlas
//! revision and the author name are passed in through [`env::Environment`].
pub mod catalogue;
mod catalogue_files;
mod disk;
pub mod domain;
pub mod ecosystems;
pub mod edit;
pub mod env;
pub mod error;
pub mod git;
pub mod journal;
pub mod projection;
mod record_text;
pub mod repository;
pub mod revision;
pub mod statement;
pub mod store;
pub mod vocab;

pub use domain::DomainModel;
pub use edit::Draft;
pub use env::Environment;
pub use error::Error;
pub use journal::ChangeSet;
pub use revision::{Revision, Scope, TreeEntry};
pub use statement::Statement;
pub use store::{GraphStore, Inputs, Written};

/// RDF model types used in this crate's public interface.
pub mod model {
    pub use oxigraph::model::{Literal, NamedNode, Term, Triple};
}
