//! The files smelt reads and writes, all of them inside the codebase.
use alloy_graph::repository::FOLDER;
use anyhow::{Context, Result, bail};
use std::{
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

/// Where a path from the root of the codebase leads, links followed, so that a
/// link stays a link when its file is written. The root is given in full.
/// Fails when the path leads out of the codebase or is not a file's.
pub fn place(root: &Path, path: &str) -> Result<PathBuf> {
    let parts = Path::new(path).components();
    let inside = parts
        .clone()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    let Some(name) = Path::new(path).file_name().filter(|_| inside) else {
        bail!(
            "'{path}' is not a file inside the codebase. Name a file by its path from the root of the codebase, such as AGENTS.md"
        );
    };
    let named = root.join(path);
    let resolved = if fs::symlink_metadata(&named).is_ok() {
        named
            .canonicalize()
            .with_context(|| format!("{path} is a link that leads nowhere"))?
    } else {
        let folder = named.parent().unwrap_or(root);
        folder
            .canonicalize()
            .with_context(|| format!("the folder of {path} cannot be read. Make it first"))?
            .join(name)
    };
    if !resolved.starts_with(root) {
        bail!("{path} leads to a file outside the codebase. Name one inside it with --file");
    }
    if resolved.is_dir() {
        bail!("{path} is a folder. Name a file");
    }
    Ok(resolved)
}

/// Where the section goes. The folders that other tools keep are refused.
pub fn place_for_section(root: &Path, path: &str) -> Result<PathBuf> {
    let resolved = place(root, path)?;
    let kept = [FOLDER, ".git"].into_iter().find(|kept| resolved.starts_with(root.join(kept)));
    if let Some(kept) = kept {
        bail!("{path} is in {kept}, which people and agents do not read from. Name another file");
    }
    // The path is said in the section's first line, which is a comment.
    if path.contains("-->") || path.contains(char::is_control) {
        bail!("{path:?} has a name that cannot be written in a comment. Name another file");
    }
    Ok(resolved)
}

/// The text of a file, or `None` when there is no file.
pub fn read(path: &Path, shown: &str) -> Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).with_context(|| {
            format!("{shown} is not text in UTF-8, so nothing can be added to it")
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("{shown} cannot be read")),
    }
}

/// Write a file in one step, so that it is never half there. One that exists
/// keeps its permissions.
pub fn write(path: &Path, shown: &str, text: &str) -> Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let scratch = path.with_file_name(format!(".{name}.writing"));
    let written = fs::write(&scratch, text)
        .and_then(|()| match fs::metadata(path) {
            Ok(about) => fs::set_permissions(&scratch, about.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| fs::rename(&scratch, path));
    if written.is_err() {
        // What went wrong before matters more than what is left behind.
        let _ = fs::remove_file(&scratch);
    }
    written.with_context(|| format!("{shown} cannot be written"))
}

/// Remove a file.
pub fn remove(path: &Path, shown: &str) -> Result<()> {
    fs::remove_file(path).with_context(|| format!("{shown} cannot be removed"))
}
