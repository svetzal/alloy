//! The fixtures as text in the test program, so that a test reads no file to have them.
//! The tests of `apps/desktop/` use this file too.

/// Each file with this path in `tests/fixtures`, and its text.
macro_rules! fixture_files {
    ($($path:literal),* $(,)?) => {
        [$(($path, include_str!(concat!("../fixtures/", $path)))),*]
    };
}

/// Every file of the fixture atlas and the fixture repository. A test in
/// `tests/files.rs` says when one is missing.
pub const FIXTURES: [(&str, &str); 9] = fixture_files![
    "atlas/intents/craftsperson/broken.toml",
    "atlas/intents/craftsperson/document-public-items.toml",
    "atlas/intents/craftsperson/isolate-functional-core.toml",
    "atlas/intents/craftsperson/odd-relation.toml",
    "atlas/intents/craftsperson/rust/isolate-functional-core.toml",
    "atlas/intents/craftsperson/rust/sparse.toml",
    "repo/.intent/codebase.ttl",
    "repo/.intent/intents.ttl",
    "repo/.intent/observations.ttl",
];
