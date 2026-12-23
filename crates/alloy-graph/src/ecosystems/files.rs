//! The files of a codebase that can say what it is written in.
//!
//! One walk lists them, so that every signature sees the same files. It gives
//! the same answer to everyone who has the same files: it follows the
//! `.gitignore` files of the codebase, and nothing that a person set for
//! themselves. It works without git.
use crate::files::{Entry, FileGateway};
use glob::Pattern;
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

/// What a walk from this root came across, by the folder that it is in. The root
/// is there when it is empty too.
fn by_folder(root: &Path, listing: Vec<Entry>) -> BTreeMap<PathBuf, Vec<(String, bool)>> {
    let mut folders = BTreeMap::from([(PathBuf::new(), vec![])]);
    for Entry { path, is_folder } in listing {
        let folder = path.parent().and_then(|folder| folder.strip_prefix(root).ok());
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        folders
            .entry(folder.unwrap_or(Path::new("")).to_owned())
            .or_default()
            .push((name, is_folder));
    }
    folders
}

/// What each folder of a codebase holds.
pub(super) struct Files<'a> {
    files: &'a dyn FileGateway,
    root: PathBuf,
    /// The names in each folder, and whether each is a folder. By path from the
    /// root, so that a folder comes before those inside it.
    folders: BTreeMap<PathBuf, Vec<(String, bool)>>,
}

/// True when the content of a folder says nothing about the codebase.
fn is_closed(folder: &Path, is_repository: bool, left_out: &BTreeSet<PathBuf>) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    is_repository
        || name.starts_with('.')
        || NOT_ITS_OWN.contains(&&*name)
        || left_out.contains(folder)
}

impl<'a> Files<'a> {
    /// List the files of a codebase, without what is in the folders left out.
    /// All these paths are in full.
    pub(super) fn of(files: &'a dyn FileGateway, root: &Path, left_out: BTreeSet<PathBuf>) -> Self {
        // A closed folder is itself something that a signature can name, so it is
        // in the listing. The root is open, whatever it is called.
        let closed =
            move |folder: &Path, is_repository| is_closed(folder, is_repository, &left_out);
        let listing = files.walk(root, Box::new(closed));
        Self {
            files,
            root: root.to_owned(),
            folders: by_folder(root, listing),
        }
    }

    /// The folders with something in them, and the root, each before those
    /// inside it.
    pub(super) fn folders(&self) -> impl Iterator<Item = &Path> {
        self.folders.keys().map(PathBuf::as_path)
    }

    fn entries(&self, folder: &Path) -> &[(String, bool)] {
        self.folders.get(folder).map_or(&[], Vec::as_slice)
    }

    /// The text of a file, by its path from this folder, when it is there and
    /// not ignored.
    pub(super) fn text(&self, folder: &Path, path: &str) -> Option<String> {
        self.files.read(&self.find(folder, path)?).ok()
    }

    /// Where a file or folder is, by its path from this folder, when it is
    /// there and not ignored.
    pub(super) fn find(&self, folder: &Path, path: &str) -> Option<PathBuf> {
        let first = Path::new(path).components().find_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        })?;
        let full = self.root.join(folder).join(path);
        (self.entries(folder).iter().any(|(name, _)| *name == first)
            && self.files.kind(&full).is_some())
        .then_some(full)
    }

    /// The files with exactly this name, by their paths from the root.
    pub(super) fn named(&self, name: &str) -> Vec<PathBuf> {
        self.folders
            .iter()
            .filter(|(_, entries)| {
                entries.iter().any(|(entry, is_folder)| !is_folder && entry == name)
            })
            .map(|(folder, _)| folder.join(name))
            .collect()
    }

    /// True when something in this folder has a name that matches.
    pub(super) fn has(&self, folder: &Path, name: &Pattern) -> bool {
        self.entries(folder).iter().any(|(entry, _)| name.matches(entry))
    }

    /// True when a file in this folder or below it has a name that matches.
    pub(super) fn holds(&self, folder: &Path, name: &Pattern) -> bool {
        self.folders
            .range(folder.to_owned()..)
            .take_while(|(below, _)| below.starts_with(folder))
            .flat_map(|(_, entries)| entries)
            .any(|(entry, is_folder)| !is_folder && name.matches(entry))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_closed_by_its_name_by_a_repository_or_by_a_person() {
        let left_out = BTreeSet::from([PathBuf::from("/rates/prototypes")]);
        for (folder, is_repository, closed) in [
            ("/rates/crates", false, false),
            ("/rates/crates", true, true),
            ("/rates/.cache", false, true),
            ("/rates/target", false, true),
            ("/rates/web/node_modules", false, true),
            ("/rates/targets", false, false),
            ("/rates/prototypes", false, true),
            ("/rates/prototypes-kept", false, false),
            ("/rates/web/prototypes", false, false),
        ] {
            assert_eq!(is_closed(Path::new(folder), is_repository, &left_out), closed, "{folder}");
        }
    }

    #[test]
    fn a_listing_is_sorted_by_folder_whatever_its_order() {
        let entry = |path: &str, is_folder| Entry {
            path: path.into(),
            is_folder,
        };
        let listing = vec![
            entry("/rates/web/mix.exs", false),
            entry("/rates/web", true),
            entry("/rates/Cargo.toml", false),
        ];
        let expected = BTreeMap::from([
            (PathBuf::new(), vec![("web".to_owned(), true), ("Cargo.toml".to_owned(), false)]),
            (PathBuf::from("web"), vec![("mix.exs".to_owned(), false)]),
        ]);
        assert_eq!(by_folder(Path::new("/rates"), listing), expected);
        let nothing = BTreeMap::from([(PathBuf::new(), vec![])]);
        assert_eq!(by_folder(Path::new("/rates"), vec![]), nothing);
    }
}
