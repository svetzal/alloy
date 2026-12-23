//! Who is deciding.
use alloy_graph::git;
use anyhow::{Result, bail};
use std::path::Path;

/// The name a decision about a codebase is recorded with: the one git records
/// for commits there, or the user's.
///
/// ```no_run
/// use alloy_workbench::author;
/// use std::path::Path;
///
/// // Ask before anything is recorded. With no name to be found, this is an error
/// // that says how to set one.
/// let by = author(Path::new("rates"))?;
/// println!("Adopted, as decided by {by}.");
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn author(root: &Path) -> Result<String> {
    let name = |text: String| Some(text.trim().to_owned()).filter(|name| !name.is_empty());
    let known = git::read(root, &["config", "user.name"], b"")
        .and_then(|name| String::from_utf8(name).ok())
        .and_then(name)
        .or_else(|| {
            ["USER", "USERNAME"]
                .into_iter()
                .find_map(|user| name(std::env::var(user).ok()?))
        });
    match known {
        Some(name) => Ok(name),
        None => bail!(
            "a decision is recorded with a name. Set yours with: git config --global user.name \"Your Name\""
        ),
    }
}
