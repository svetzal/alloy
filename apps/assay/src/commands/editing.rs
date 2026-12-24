//! The catalogue that a person is editing, for the commands that look at a catalogue
//! and need no codebase.
use alloy_graph::{catalogue::is_root, files::FileGateway};
use alloy_workbench::{
    Common,
    catalogue::{Catalogue, State},
    computer::Computer,
};
use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Open the catalogue that is named, or the one around the current folder. Its files on
/// disk are read, because an editor wants to know before the commit. A commit is read
/// when one is named.
pub fn open(common: &Common, computer: &Arc<dyn Computer>) -> Result<Catalogue> {
    let checkout = match &common.places.catalogue {
        Some(named) => named.clone(),
        None => {
            let here = computer.current_folder().context("the current folder cannot be read")?;
            around(&*computer.files(), &here).ok_or_else(|| {
                anyhow!(
                    "no catalogue is named, and this folder is not in one. Name a folder with --catalogue DIR, set ALLOY_CATALOGUE_DIR to one, or run this in a checkout of the catalogue"
                )
            })?
        }
    };
    let state = common.catalogue_revision.clone().map_or(State::WorkingFiles, State::Commit);
    let catalogue = Catalogue::open(&checkout, &state, computer)?;
    catalogue.must_have_intents()?;
    Ok(catalogue)
}

/// The nearest catalogue around this folder. It does not look outside the
/// repository that this folder is in.
fn around(files: &dyn FileGateway, here: &Path) -> Option<PathBuf> {
    for folder in here.ancestors() {
        if is_root(files, folder) {
            return Some(folder.to_owned());
        }
        if files.kind(&folder.join(".git")).is_some() {
            return None;
        }
    }
    None
}

/// Which files were read, in a sentence and in JSON.
pub fn what_was_read(catalogue: &Catalogue) -> (String, Value) {
    let revision = catalogue.revision();
    let json = json!({
        "folder": catalogue.checkout(),
        "revision": revision,
        "working_files": catalogue.is_working_files(),
    });
    let folder = catalogue.checkout().display();
    let sentence = match &revision {
        Some(revision) if !catalogue.is_working_files() => {
            format!("Read commit {} of {folder}.", revision.short())
        }
        Some(revision) if revision.is_clean() => {
            format!(
                "Read the files on disk in {folder}. They are those of commit {}.",
                revision.short()
            )
        }
        Some(_) => {
            format!("Read the files on disk in {folder}, with changes that are not committed.")
        }
        None => format!("Read the files on disk in {folder}."),
    };
    (sentence, json)
}
