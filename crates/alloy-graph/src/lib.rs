//! Alloy's intent graph: vocabulary, the TOML to RDF projection, the derived
//! store, edits and the files they are written to, and the rules for how an
//! intent stands in a codebase. The command lines and the desktop app use it,
//! so an intent stands the same way wherever it is looked at. Files,
//! time and the revisions of the checkouts are passed in through
//! [`env::Environment`].
pub mod catalogue;
mod catalogue_files;
mod claim_files;
pub mod domain;
pub mod ecosystems;
pub mod edit;
pub mod env;
pub mod error;
pub mod files;
pub mod git;
mod pack_files;
pub mod projection;
mod record_homes;
mod record_text;
pub mod repository;
pub mod revision;
pub mod statement;
pub mod store;
mod time;
pub mod vocab;

pub use domain::DomainModel;
pub use edit::Draft;
pub use env::Environment;
pub use error::Error;
pub use revision::{Revision, Scope, TreeEntry};
pub use statement::Statement;
pub use store::{GraphStore, Inputs, Written};

/// RDF model types used in this crate's public interface.
pub mod model {
    pub use oxigraph::model::{Literal, NamedNode, Term, Triple};
}
