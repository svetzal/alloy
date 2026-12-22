//! The files of a codebase that can say what it is written in.
//!
//! One walk lists them, so that every signature sees the same files. It gives
//! the same answer to everyone who has the same files: it follows the
//! `.gitignore` files of the codebase, and nothing that a person set for
//! themselves. It works without git.
use glob::Pattern;
use ignore::WalkBuilder;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

/// Folders that are not entered, because their name says that the code in them
/// is not the codebase's own: it was installed, copied, built, or written to
/// test with. Hidden folders, and folders that are a repository of their own,
/// are not entered either.
const NOT_ITS_OWN: [&str; 8] = [
    "node_modules",
    "vendor",
    "third_party",
    "deps",
    "target",
    "_build",
    "fixtures",
    "testdata",
];

struct Entry {
    name: String,
    is_folder: bool,
}

/// What each folder of a codebase holds.
pub(super) struct Files {
    root: PathBuf,
    /// By path from the root, so that a folder comes before those inside it.
    folders: BTreeMap<PathBuf, Vec<Entry>>,
}

/// True when the content of a folder says nothing about the codebase.
fn is_closed(folder: &Path, left_out: &BTreeSet<PathBuf>) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with('.')
        || NOT_ITS_OWN.contains(&&*name)
        || left_out.contains(folder)
        || folder.join(".git").exists()
}

impl Files {
    /// List the files of a codebase, without what is in the folders left out.
    /// All these paths are in full. A folder that cannot be read is empty.
    pub(super) fn of(root: &Path, left_out: BTreeSet<PathBuf>) -> Self {
        let mut folders = BTreeMap::from([(PathBuf::new(), vec![])]);
        let walk = WalkBuilder::new(root)
            .standard_filters(false)
            .git_ignore(true)
            .require_git(false)
            // A closed folder is itself something that a signature can name, so
            // this keeps out what is in it and not the folder. The root is
            // open, whatever it is called.
            .filter_entry(move |entry| {
                entry.depth() < 2
                    || !entry.path().parent().is_some_and(|folder| is_closed(folder, &left_out))
            })
            .build();
        for entry in walk.flatten().filter(|entry| entry.depth() > 0) {
            let folder = entry.path().parent().and_then(|folder| folder.strip_prefix(root).ok());
            folders
                .entry(folder.unwrap_or(Path::new("")).to_owned())
                .or_default()
                .push(Entry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_folder: entry.file_type().is_some_and(|kind| kind.is_dir()),
                });
        }
        Self {
            root: root.to_owned(),
            folders,
        }
    }

    /// The folders with something in them, and the root, each before those
    /// inside it.
    pub(super) fn folders(&self) -> impl Iterator<Item = &Path> {
        self.folders.keys().map(PathBuf::as_path)
    }

    fn entries(&self, folder: &Path) -> &[Entry] {
        self.folders.get(folder).map_or(&[], Vec::as_slice)
    }

    /// Where a file or folder is, by its path from this folder, when it is
    /// there and not ignored.
    pub(super) fn find(&self, folder: &Path, path: &str) -> Option<PathBuf> {
        let first = Path::new(path).components().find_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        })?;
        let full = self.root.join(folder).join(path);
        (self.entries(folder).iter().any(|entry| entry.name == first) && full.exists())
            .then_some(full)
    }

    /// The files with exactly this name, by their paths from the root.
    pub(super) fn named(&self, name: &str) -> Vec<PathBuf> {
        self.folders
            .iter()
            .filter(|(_, entries)| {
                entries.iter().any(|entry| !entry.is_folder && entry.name == name)
            })
            .map(|(folder, _)| folder.join(name))
            .collect()
    }

    /// True when something in this folder has a name that matches.
    pub(super) fn has(&self, folder: &Path, name: &Pattern) -> bool {
        self.entries(folder).iter().any(|entry| name.matches(&entry.name))
    }

    /// True when a file in this folder or below it has a name that matches.
    pub(super) fn holds(&self, folder: &Path, name: &Pattern) -> bool {
        self.folders
            .range(folder.to_owned()..)
            .take_while(|(below, _)| below.starts_with(folder))
            .flat_map(|(_, entries)| entries)
            .any(|entry| !entry.is_folder && name.matches(&entry.name))
    }
}
