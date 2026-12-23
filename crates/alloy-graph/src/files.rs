//! The files of a catalogue and of a codebase, behind one gateway.
//!
//! Everything that this library reads or saves goes through a [`FileGateway`],
//! which it is given. [`DiskFiles`] is the file system. [`MemoryFiles`] holds files
//! in memory, for a test or an example.
use std::{
    io::{self, ErrorKind},
    path::{Path, PathBuf},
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

/// The text of a file. `None` when there is no such file.
pub(crate) fn text_if_there(files: &dyn FileGateway, path: &Path) -> io::Result<Option<String>> {
    match files.read(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
