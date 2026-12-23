// What the examples in the documentation of the library start from. They
// `include!` this file, so it uses nothing but the public interface.
use alloy_graph::{
    Environment, GraphStore, Inputs, Revision, Scope, TreeEntry,
    env::{Clock, RevisionGateway},
    files::MemoryFiles,
};
use std::path::Path;

/// A clock that stands still.
struct Stopped;

impl Clock for Stopped {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::UNIX_EPOCH
    }
}

/// Folders that are not in git.
struct NoHistory;

impl RevisionGateway for NoHistory {
    fn revision(&self, _: &Path, _: Scope<'_>) -> Option<Revision> {
        None
    }

    fn working_tree(&self, _: &Path) -> Option<Vec<TreeEntry>> {
        None
    }

    fn committed_tree(&self, _: &Path, _: &str) -> Option<Vec<TreeEntry>> {
        None
    }

    fn children(&self, _: &Path, _: &str) -> Vec<String> {
        vec![]
    }
}

/// A catalogue with one intent, open with a codebase that has no records.
#[allow(dead_code, reason = "some examples build the store themselves")]
fn example() -> Result<GraphStore, alloy_graph::Error> {
    let files = MemoryFiles::new([(
        "/catalogue/intents/team/small-modules.toml",
        "title = \"Keep modules small\"",
    )]);
    let inputs = Inputs {
        atlas: Some("/catalogue".into()),
        editable: true,
        repository: Some("/rates".into()),
    };
    let env = Environment {
        clock: Box::new(Stopped),
        revisions: Box::new(NoHistory),
        files: Box::new(files),
    };
    GraphStore::build(&inputs, env)
}
