//! The files smelt reads and writes, all of them inside the codebase.
use alloy_graph::{files::FileGateway, repository::FOLDER};
use anyhow::{Context, Result, bail};
use std::{
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

/// The file with the details, in the folder of the records.
pub const DETAILS: &str = "guidance.md";

/// Where a path from the root of the codebase leads, links followed, so that a
/// link stays a link when its file is written. The root is given in full.
/// Fails when the path leads out of the codebase or is not a file's.
fn place(files: &dyn FileGateway, root: &Path, path: &str) -> Result<PathBuf> {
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
    let resolved = if files.is_there(&named) {
        files
            .resolve(&named)
            .with_context(|| format!("{path} is a link that leads nowhere"))?
    } else {
        let folder = named.parent().unwrap_or(root);
        files
            .resolve(folder)
            .with_context(|| format!("the folder of {path} cannot be read. Make it first"))?
            .join(name)
    };
    if !resolved.starts_with(root) {
        bail!("{path} leads to a file outside the codebase. Name one inside it with --file");
    }
    if files.is_folder(&resolved) {
        bail!("{path} is a folder. Name a file");
    }
    Ok(resolved)
}

/// Where the section goes. The folders that other tools keep are refused.
pub fn place_for_section(files: &dyn FileGateway, root: &Path, path: &str) -> Result<PathBuf> {
    let resolved = place(files, root, path)?;
    // One of them can be a link to a folder with another name.
    let kept = [FOLDER, ".git"].into_iter().find(|kept| {
        let named = root.join(kept);
        resolved.starts_with(files.resolve(&named).unwrap_or(named))
    });
    if let Some(kept) = kept {
        bail!("{path} is in {kept}, which people and agents do not read from. Name another file");
    }
    // The path is said in the section's first line, which is a comment.
    if path.contains("-->") || path.contains(char::is_control) {
        bail!("{path:?} has a name that cannot be written in a comment. Name another file");
    }
    Ok(resolved)
}

/// Where the details are.
#[derive(Debug)]
pub struct Details {
    /// The file, with links followed.
    pub file: PathBuf,
    /// The link that has the name of the details, when a link does. It goes with
    /// the file: on its own it would lead nowhere.
    pub link: Option<PathBuf>,
}

/// Where the details go. The root is given in full, and the folder of the records
/// is there.
///
/// This file is written and removed whole, so a link may not lead to what can be
/// somebody else's: a file outside the folder of the records, or a record.
pub fn place_for_details(files: &dyn FileGateway, root: &Path) -> Result<Details> {
    let folder = files
        .resolve(&root.join(FOLDER))
        .with_context(|| format!("{FOLDER} cannot be read"))?;
    if !folder.starts_with(root) {
        bail!(
            "{FOLDER} is a link to a folder outside the codebase, and smelt writes nothing there. Put the folder itself in the codebase, in place of the link"
        );
    }
    let named = folder.join(DETAILS);
    if !files.is_there(&named) {
        return Ok(Details {
            file: named,
            link: None,
        });
    }
    let resolved = files.resolve(&named).ok();
    let why = match resolved {
        None => "is a link that leads nowhere".to_owned(),
        Some(path) if !path.starts_with(&folder) => {
            format!("is a link to a file outside {FOLDER}")
        }
        Some(path) if path == named && files.is_folder(&path) => {
            bail!("{FOLDER}/{DETAILS} is a folder, and smelt writes a file there. Move it away")
        }
        Some(path) if files.is_folder(&path) => "is a link to a folder".into(),
        Some(path) if path.extension().is_some_and(|end| end.eq_ignore_ascii_case("ttl")) => {
            "is a link to a file of records".into()
        }
        Some(file) => {
            let link = (file != named).then_some(named);
            return Ok(Details { file, link });
        }
    };
    bail!(
        "{FOLDER}/{DETAILS} {why}, and smelt writes and removes that file whole. Remove the link, or put a file in its place, and run smelt again"
    )
}

/// The text of a file, or `None` when there is no file.
pub fn read(files: &dyn FileGateway, path: &Path, shown: &str) -> Result<Option<String>> {
    match files.read_bytes(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).with_context(|| {
            format!("{shown} is not text in UTF-8, so nothing can be added to it")
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("{shown} cannot be read")),
    }
}

/// Write a file in one step, so that it is never half there. One that exists
/// keeps its permissions.
pub fn write(files: &dyn FileGateway, path: &Path, shown: &str, text: &str) -> Result<()> {
    files.replace(path, text).with_context(|| format!("{shown} cannot be written"))
}

/// Remove a file.
pub fn remove(files: &dyn FileGateway, path: &Path, shown: &str) -> Result<()> {
    files.remove(path).with_context(|| format!("{shown} cannot be removed"))
}
