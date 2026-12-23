//! The files of a catalogue and of a codebase, behind one gateway.
//!
//! Everything that this library reads or saves goes through a [`FileGateway`],
//! which it is given. [`DiskFiles`] is the file system. [`MemoryFiles`] holds files
//! in memory, for a test or an example.
use std::{
    io::{self, ErrorKind},
    path::{Component, Path, PathBuf},
};

mod disk;
mod memory;

pub use disk::DiskFiles;
pub use memory::{Content, MemoryFiles};

/// What is at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A file with content.
    File,
    /// A folder.
    Folder,
    /// Something else, such as a socket.
    Other,
}

/// Something that a walk came across.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    /// Where it is: the root of the walk, and the path from there.
    pub path: PathBuf,
    /// True for a folder. A link to a folder is not one, and is not followed.
    pub is_folder: bool,
}

/// Says which folders a walk does not enter. It is asked about a folder below the
/// root of the walk, with true when that folder has a `.git` in it.
pub type Closed = Box<dyn Fn(&Path, bool) -> bool + Send + Sync>;

/// Reads and saves files. An error is the one of the file system, without the path.
pub trait FileGateway: Send + Sync {
    /// The whole text of a file.
    fn read(&self, path: &Path) -> io::Result<String>;

    /// What a file holds, which need not be text.
    fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// Everything directly in a folder, each as the folder with a name added,
    /// in no set order.
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>>;

    /// What a path leads to when links are followed. `None` when that is
    /// nothing, or cannot be reached.
    fn kind(&self, path: &Path) -> Option<FileKind>;

    /// True when a path leads to a folder.
    fn is_folder(&self, path: &Path) -> bool {
        self.kind(path) == Some(FileKind::Folder)
    }

    /// True when something has this path, even a link that leads nowhere.
    fn is_there(&self, path: &Path) -> bool;

    /// The path in full, with every link followed. Fails when it leads
    /// nowhere.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;

    /// True when a path leads to something that can be run as a program.
    fn is_executable(&self, path: &Path) -> bool;

    /// Write a file in one step: whoever reads it finds the old text or the
    /// new one. Its folder is made when needed, and it keeps its permissions. A
    /// link at the path is replaced, not followed.
    fn replace(&self, path: &Path, text: &str) -> io::Result<()>;

    /// Remove a file, or a link. Its folder stays.
    fn remove(&self, path: &Path) -> io::Result<()>;

    /// Everything in a folder and below it, in no set order, without what its
    /// own `.gitignore` files leave out. What is in a closed folder is left
    /// out, and the folder itself is not. A folder that cannot be read is empty.
    fn walk(&self, root: &Path, closed: Closed) -> Vec<Entry>;
}

/// Where a file goes that has to stay in one folder, with every link on the way
/// followed. `root` is given in full, `folder` is the path of the folder from there,
/// and `name` is that of the file from the folder, with `/` between its parts and
/// without its extension. Nothing of it need be there yet.
///
/// `None` when the file would not be one of the folder with that extension, or the
/// folder would not be in the root. It fails when the folder is a link that leads
/// nowhere.
pub(crate) fn place_in(
    files: &dyn FileGateway,
    root: &Path,
    folder: &str,
    name: &str,
    extension: &str,
) -> io::Result<Option<PathBuf>> {
    let parts: Vec<&str> = name.split('/').collect();
    let named = parts.iter().all(|part| {
        let mut components = Path::new(part).components();
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
    });
    if !named {
        return Ok(None);
    }
    let folder = root.join(folder);
    // The first file makes its folder.
    let within = if files.is_there(&folder) {
        files.resolve(&folder)?
    } else {
        folder
    };
    if !within.starts_with(root) {
        return Ok(None);
    }
    let mut path = within.clone();
    let last = parts.len() - 1;
    for (index, part) in parts.into_iter().enumerate() {
        let next = if index == last {
            path.join(format!("{part}.{extension}"))
        } else {
            path.join(part)
        };
        path = if files.is_there(&next) {
            match files.resolve(&next) {
                Ok(path) => path,
                // A link with nothing at its end is there too, and leads nowhere.
                Err(_) => return Ok(None),
            }
        } else {
            next
        };
        if !path.starts_with(&within) {
            return Ok(None);
        }
    }
    let is_one = path.extension().is_some_and(|found| found == extension);
    Ok((is_one && !files.is_folder(&path)).then_some(path))
}

/// The text of a file. `None` when there is no such file.
pub(crate) fn text_if_there(files: &dyn FileGateway, path: &Path) -> io::Result<Option<String>> {
    match files.read(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A codebase with a folder of records, and something outside each.
    fn codebase() -> MemoryFiles {
        MemoryFiles::new([
            ("/code/records/a.ttl", ""),
            ("/code/records/notes/b.ttl", ""),
            ("/code/records/notes.md", ""),
            ("/code/src/a.ttl", ""),
            ("/outside/a.ttl", ""),
        ])
    }

    fn place(files: &MemoryFiles, name: &str) -> io::Result<Option<PathBuf>> {
        place_in(files, Path::new("/code"), "records", name, "ttl")
    }

    #[test]
    fn a_file_goes_in_its_folder_whether_that_is_there_or_not() {
        for files in [codebase(), MemoryFiles::default()] {
            for name in ["a", "new", "notes/b", "new/deeper/c"] {
                let expected = Path::new("/code/records").join(format!("{name}.ttl"));
                assert_eq!(place(&files, name).unwrap(), Some(expected), "{name}");
            }
        }
    }

    #[test]
    fn a_name_that_is_no_path_below_the_folder_has_no_place() {
        for name in [
            "",
            "/a",
            "a/",
            "a//b",
            ".",
            "..",
            "../a",
            "notes/../a",
            "./a",
        ] {
            assert_eq!(place(&codebase(), name).unwrap(), None, "{name:?}");
        }
    }

    #[test]
    fn a_link_that_leads_out_of_the_folder_gives_no_place() {
        for (link, target, name) in [
            ("records", "/outside", "a"),
            ("records", "/outside", "new"),
            ("records/notes", "/outside", "notes/a"),
            ("records/notes", "../src", "notes/new"),
            ("records/notes", "/nowhere", "notes/new"),
            ("records/a.ttl", "/outside/a.ttl", "a"),
            ("records/a.ttl", "../src/a.ttl", "a"),
            ("records/a.ttl", "/outside/new.ttl", "a"),
            // In the folder, but not a file of this sort.
            ("records/a.ttl", "notes.md", "a"),
            ("records/a.ttl", "notes", "a"),
        ] {
            let files = codebase();
            files.put_link(Path::new("/code").join(link), target);
            assert_eq!(place(&files, name).unwrap(), None, "{link} -> {target}");
        }
    }

    #[test]
    fn a_link_that_stays_in_the_folder_is_followed() {
        for (link, target, name, expected) in [
            ("records", "src", "a", "src/a.ttl"),
            ("records", "src", "new", "src/new.ttl"),
            ("records/more", "notes", "b", "records/b.ttl"),
            ("records/more", "notes", "more/b", "records/notes/b.ttl"),
            ("records/a.ttl", "notes/b.ttl", "a", "records/notes/b.ttl"),
        ] {
            let files = codebase();
            files.put_link(Path::new("/code").join(link), target);
            let expected = Path::new("/code").join(expected);
            assert_eq!(place(&files, name).unwrap(), Some(expected), "{link} -> {target}");
        }
    }

    #[test]
    fn a_folder_that_is_a_link_to_nothing_is_an_error() {
        let files = codebase();
        files.put_link("/code/records", "/nowhere");
        assert_eq!(place(&files, "a").unwrap_err().kind(), ErrorKind::NotFound);
    }
}
