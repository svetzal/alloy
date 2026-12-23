//! Files that are held in memory.
use super::{Closed, Entry, FileGateway, FileKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    io::{self, ErrorKind},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// How many links are followed for one path before it counts as a circle.
const MOST_LINKS: usize = 40;

/// Files in memory, which do what files on disk do. Nothing is read from disk or
/// written to it.
///
/// A clone is a handle on the same files. So a test can keep one, give one to a
/// store, change a file as a person would while the store is open, and look at
/// what a save wrote.
///
/// A path that does not start at `/` is taken from there. The methods of the type
/// itself make the files as a test wants them, and never fail: what is in the way
/// of a new file is taken out. The methods of [`FileGateway`] fail as the
/// file system does.
///
/// `.gitignore` files have no effect on [`FileGateway::walk`] here.
///
/// ```
/// use alloy_graph::files::{FileGateway, MemoryFiles};
/// use std::path::Path;
///
/// let files = MemoryFiles::new([("/rates/README.md", "Rates"), ("/rates/src/main.rs", "")]);
/// let theirs = files.clone();
/// theirs.replace(Path::new("/rates/README.md"), "Rate card")?;
/// assert_eq!(files.read(Path::new("/rates/README.md"))?, "Rate card");
/// // A folder is there because something is in it.
/// assert!(files.is_folder(Path::new("/rates/src")));
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct MemoryFiles(Arc<Mutex<Tree>>);

/// What one path of [`MemoryFiles`] holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A file.
    File {
        /// What is in it.
        bytes: Vec<u8>,
        /// True when it can be run as a program.
        executable: bool,
    },
    /// A link, with the path that it was given.
    Link(PathBuf),
}

#[derive(Debug)]
enum Node {
    Folder,
    File(Vec<u8>),
    Link(PathBuf),
}

/// Everything there is, by its path in full with every link followed. The root is
/// always there, and is not listed.
#[derive(Debug, Default)]
struct Tree {
    nodes: BTreeMap<PathBuf, Node>,
    executable: BTreeSet<PathBuf>,
    unreadable: BTreeSet<PathBuf>,
    unwritable: BTreeSet<PathBuf>,
}

fn from_the_root(path: &Path) -> PathBuf {
    Path::new("/").join(path)
}

fn mark(marked: &mut BTreeSet<PathBuf>, at: PathBuf, on: bool) {
    if on {
        marked.insert(at);
    } else {
        marked.remove(&at);
    }
}

impl MemoryFiles {
    /// These files, each with its path and what it holds, and the folders that
    /// they are in.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::new([("/rates/Cargo.toml", "[package]")]);
    /// assert_eq!(files.read(Path::new("/rates/Cargo.toml"))?, "[package]");
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn new<P: AsRef<Path>, C: Into<Vec<u8>>>(files: impl IntoIterator<Item = (P, C)>) -> Self {
        let made = Self::default();
        for (path, content) in files {
            made.put(path, content);
        }
        made
    }

    /// Put a file here, as a person does with an editor. It takes the place of
    /// what has the path. A file that is there keeps what was set for it.
    ///
    /// The content need not be text.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::{io::ErrorKind, path::Path};
    ///
    /// let files = MemoryFiles::default();
    /// files.put("/rates/notes.md", "Rates");
    /// assert_eq!(files.read(Path::new("/rates/notes.md"))?, "Rates");
    ///
    /// files.put("/rates/notes.md", [0xff]);
    /// let error = files.read(Path::new("/rates/notes.md")).unwrap_err();
    /// assert_eq!(error.kind(), ErrorKind::InvalidData);
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn put(&self, path: impl AsRef<Path>, content: impl Into<Vec<u8>>) {
        let mut tree = self.tree();
        let at = tree.make_way(path.as_ref());
        if !matches!(tree.nodes.get(&at), Some(Node::File(_))) {
            tree.take_out(&at);
        }
        tree.nodes.insert(at, Node::File(content.into()));
    }

    /// Make a folder. One that is there stays as it is.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::default();
    /// files.put_folder("/catalogue/intents");
    /// assert!(files.list(Path::new("/catalogue/intents"))?.is_empty());
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn put_folder(&self, path: impl AsRef<Path>) {
        // Something in a folder makes the folder.
        self.tree().make_way(&path.as_ref().join("x"));
    }

    /// Put a link here, in the place of what has the path. The target can be a
    /// path from the folder of the link, and nothing need be there.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::new([("/rates/README.md", "Rates")]);
    /// files.put_link("/rates/docs/index.md", "../README.md");
    /// assert_eq!(
    ///     files.resolve(Path::new("/rates/docs/index.md"))?,
    ///     Path::new("/rates/README.md")
    /// );
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn put_link(&self, path: impl AsRef<Path>, target: impl Into<PathBuf>) {
        let mut tree = self.tree();
        let at = tree.make_way(path.as_ref());
        tree.take_out(&at);
        tree.nodes.insert(at, Node::Link(target.into()));
    }

    /// Take out a file, a link, or a folder with everything in it. Nothing
    /// happens when there is no such thing.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::new([("/catalogue/packs/rust/pack.toml", "")]);
    /// files.take_out("/catalogue/packs");
    /// assert!(!files.is_there(Path::new("/catalogue/packs/rust/pack.toml")));
    /// assert!(files.is_folder(Path::new("/catalogue")));
    /// ```
    pub fn take_out(&self, path: impl AsRef<Path>) {
        let mut tree = self.tree();
        if let Ok(at) = tree.place(path.as_ref()) {
            tree.take_out(&at);
        }
    }

    /// Every file and link in a folder and below it, by its path from there. Two of
    /// these are the same when nothing was written, made or removed between them.
    ///
    /// It has also what this program may not read.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::new([("/rates/src/main.rs", "fn main() {}")]);
    /// let before = files.contents("/rates");
    /// assert!(before.contains_key(Path::new("src/main.rs")));
    ///
    /// files.replace(Path::new("/rates/README.md"), "Rates")?;
    /// assert_ne!(files.contents("/rates"), before);
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn contents(&self, folder: impl AsRef<Path>) -> BTreeMap<PathBuf, Content> {
        let tree = self.tree();
        let Ok(folder) = tree.follow(folder.as_ref(), MOST_LINKS) else {
            return BTreeMap::new();
        };
        tree.nodes
            .iter()
            .filter_map(|(at, node)| {
                let content = match node {
                    Node::Folder => return None,
                    Node::File(bytes) => Content::File {
                        bytes: bytes.clone(),
                        executable: tree.executable.contains(at),
                    },
                    Node::Link(target) => Content::Link(target.clone()),
                };
                Some((at.strip_prefix(&folder).ok()?.to_owned(), content))
            })
            .collect()
    }

    /// Say whether a file can be run as a program. One that was just put here
    /// cannot.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::new([("/catalogue/checks/lints.sh", "#!/bin/sh")]);
    /// files.set_executable("/catalogue/checks/lints.sh", true);
    /// assert!(files.is_executable(Path::new("/catalogue/checks/lints.sh")));
    /// ```
    pub fn set_executable(&self, path: impl AsRef<Path>, executable: bool) {
        let mut tree = self.tree();
        let at = tree.marked(path.as_ref());
        mark(&mut tree.executable, at, executable);
    }

    /// Say whether this program may read a file, or a folder with everything in
    /// it.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::{io::ErrorKind, path::Path};
    ///
    /// let files = MemoryFiles::new([("/rates/notes.md", "Rates")]);
    /// files.set_readable("/rates/notes.md", false);
    /// let error = files.read(Path::new("/rates/notes.md")).unwrap_err();
    /// assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    /// ```
    pub fn set_readable(&self, path: impl AsRef<Path>, readable: bool) {
        let mut tree = self.tree();
        let at = tree.marked(path.as_ref());
        mark(&mut tree.unreadable, at, !readable);
    }

    /// Say whether writing and removing work at this path, and directly in it
    /// when it is a folder. Nothing need be there yet.
    ///
    /// On disk it is the folder that decides this. Here it can be one file of
    /// several, so that a save fails part way.
    ///
    /// ```
    /// use alloy_graph::files::{FileGateway, MemoryFiles};
    /// use std::path::Path;
    ///
    /// let files = MemoryFiles::new([("/rates/a.md", "A"), ("/rates/b.md", "B")]);
    /// files.set_writable("/rates/b.md", false);
    /// assert!(files.replace(Path::new("/rates/a.md"), "New").is_ok());
    /// assert!(files.replace(Path::new("/rates/b.md"), "New").is_err());
    /// assert_eq!(files.read(Path::new("/rates/b.md"))?, "B");
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn set_writable(&self, path: impl AsRef<Path>, writable: bool) {
        let mut tree = self.tree();
        let at = tree.marked(path.as_ref());
        mark(&mut tree.unwritable, at, !writable);
    }

    fn tree(&self) -> MutexGuard<'_, Tree> {
        // A test that failed while it held the lock left whole files.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Tree {
    fn is_folder(&self, at: &Path) -> bool {
        at.parent().is_none() || matches!(self.nodes.get(at), Some(Node::Folder))
    }

    /// Where a path leads when at most this many links are followed.
    fn follow(&self, path: &Path, links: usize) -> io::Result<PathBuf> {
        let mut at = PathBuf::from("/");
        for part in from_the_root(path).components() {
            if !self.is_folder(&at) {
                return Err(ErrorKind::NotADirectory.into());
            }
            match part {
                Component::Normal(name) => {
                    let next = at.join(name);
                    at = match self.nodes.get(&next) {
                        None => return Err(ErrorKind::NotFound.into()),
                        Some(Node::Link(_)) if links == 0 => {
                            return Err(io::Error::other("too many levels of symbolic links"));
                        }
                        Some(Node::Link(target)) => self.follow(&at.join(target), links - 1)?,
                        Some(_) => next,
                    };
                }
                Component::ParentDir => {
                    at.pop();
                }
                Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
            }
        }
        Ok(at)
    }

    /// Where a path leads, for this program.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        let at = self.follow(path, MOST_LINKS)?;
        if at.ancestors().skip(1).any(|folder| self.unreadable.contains(folder)) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(at)
    }

    /// The place of a path itself: a link there is not followed.
    fn place(&self, path: &Path) -> io::Result<PathBuf> {
        let path = from_the_root(path);
        match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) => {
                let folder = self.resolve(folder)?;
                if self.unreadable.contains(&folder) {
                    return Err(ErrorKind::PermissionDenied.into());
                }
                Ok(folder.join(name))
            }
            _ => self.resolve(&path),
        }
    }

    /// The place that is marked when a person names this path.
    fn marked(&self, path: &Path) -> PathBuf {
        self.follow(path, MOST_LINKS)
            .or_else(|_| self.place(path))
            .unwrap_or_else(|_| from_the_root(path))
    }

    /// The place for something with this path, in a folder that is there. The
    /// folders are made, and what is in the way of one is taken out.
    fn make_way(&mut self, path: &Path) -> PathBuf {
        let path = from_the_root(path);
        let mut at = PathBuf::from("/");
        for part in path.parent().unwrap_or(&path).components() {
            match part {
                Component::Normal(name) => {
                    let next = at.join(name);
                    at = match self.follow(&next, MOST_LINKS) {
                        Ok(found) if self.is_folder(&found) => found,
                        _ => {
                            self.take_out(&next);
                            self.nodes.insert(next.clone(), Node::Folder);
                            next
                        }
                    };
                }
                Component::ParentDir => {
                    at.pop();
                }
                Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
            }
        }
        at.join(path.file_name().unwrap_or(OsStr::new("")))
    }

    fn take_out(&mut self, at: &Path) {
        self.nodes.retain(|path, _| !path.starts_with(at));
        for marked in [
            &mut self.executable,
            &mut self.unreadable,
            &mut self.unwritable,
        ] {
            marked.retain(|path| !path.starts_with(at));
        }
    }

    /// Why nothing can be written in this folder, or the folders for it be made.
    fn check_folder(&self, folder: &Path) -> io::Result<()> {
        let nearest = folder
            .ancestors()
            .find(|folder| self.place(folder).is_ok_and(|at| self.has(&at)))
            .unwrap_or(Path::new("/"));
        let at = self.resolve(nearest)?;
        if !self.is_folder(&at) {
            Err(ErrorKind::NotADirectory.into())
        } else if self.unwritable.contains(&at) || self.unreadable.contains(&at) {
            Err(ErrorKind::PermissionDenied.into())
        } else {
            Ok(())
        }
    }

    fn has(&self, at: &Path) -> bool {
        at.parent().is_none() || self.nodes.contains_key(at)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        let at = self.resolve(folder)?;
        if self.unreadable.contains(&at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        if !self.is_folder(&at) {
            return Err(ErrorKind::NotADirectory.into());
        }
        Ok(self
            .nodes
            .keys()
            .filter(|path| path.parent() == Some(&at))
            .filter_map(|path| Some(folder.join(path.file_name()?)))
            .collect())
    }
}

impl FileGateway for MemoryFiles {
    fn read(&self, path: &Path) -> io::Result<String> {
        // In the words of the standard library, because people are shown them.
        String::from_utf8(self.read_bytes(path)?).map_err(|_| {
            io::Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8")
        })
    }

    fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        let tree = self.tree();
        let at = tree.resolve(path)?;
        if tree.unreadable.contains(&at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let Some(Node::File(content)) = tree.nodes.get(&at) else {
            return Err(ErrorKind::IsADirectory.into());
        };
        Ok(content.clone())
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        self.tree().list(folder)
    }

    fn kind(&self, path: &Path) -> Option<FileKind> {
        let tree = self.tree();
        let at = tree.resolve(path).ok()?;
        Some(if tree.is_folder(&at) {
            FileKind::Folder
        } else {
            FileKind::File
        })
    }

    fn is_there(&self, path: &Path) -> bool {
        let tree = self.tree();
        tree.place(path).is_ok_and(|at| tree.has(&at))
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.tree().resolve(path)
    }

    fn is_executable(&self, path: &Path) -> bool {
        let tree = self.tree();
        tree.resolve(path).is_ok_and(|at| tree.executable.contains(&at))
    }

    fn replace(&self, path: &Path, text: &str) -> io::Result<()> {
        let mut tree = self.tree();
        let path = from_the_root(path);
        tree.check_folder(path.parent().unwrap_or(&path))?;
        let runs = tree.resolve(&path).is_ok_and(|at| tree.executable.contains(&at));
        let at = tree.make_way(&path);
        if tree.is_folder(&at) {
            return Err(ErrorKind::IsADirectory.into());
        }
        if tree.unwritable.contains(&at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        mark(&mut tree.executable, at.clone(), runs);
        tree.nodes.insert(at, Node::File(text.into()));
        Ok(())
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        let mut tree = self.tree();
        let at = tree.place(path)?;
        if !tree.has(&at) {
            return Err(ErrorKind::NotFound.into());
        }
        if tree.is_folder(&at) {
            return Err(ErrorKind::IsADirectory.into());
        }
        let refused = |at: &Path| tree.unwritable.contains(at);
        if refused(&at) || at.parent().is_some_and(refused) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        tree.take_out(&at);
        Ok(())
    }

    fn walk(&self, root: &Path, closed: Closed) -> Vec<Entry> {
        let tree = self.tree();
        let mut found = vec![];
        let mut waiting = vec![root.to_owned()];
        while let Some(folder) = waiting.pop() {
            for path in tree.list(&folder).unwrap_or_default() {
                let is_folder = tree.place(&path).is_ok_and(|at| tree.is_folder(&at));
                if is_folder && !closed(&path, tree.resolve(&path.join(".git")).is_ok()) {
                    waiting.push(path.clone());
                }
                found.push(Entry { path, is_folder });
            }
        }
        found
    }
}
