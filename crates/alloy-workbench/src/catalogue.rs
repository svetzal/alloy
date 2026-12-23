//! The catalogue: where its intents and its checks are read from.
//!
//! A command line reads a commit of the catalogue, unless it is told to read the
//! files in the checkout as they are. The desktop app always reads those files. The commit's files are written to a folder in the
//! user's cache, named for what they hold. Each run compares the folder with
//! the commit first, and writes it again when they differ. Git is only read.
use alloy_graph::{
    Revision, Scope, TreeEntry,
    env::RevisionGateway,
    git::{self, GitRevision},
};
use anyhow::{Context, Result, anyhow, bail};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

/// The parts of a catalogue that decide what a run does.
const READ: [&str; 5] = ["intents", "claims", "checks", "packs", "ecosystems.toml"];

/// The folder in the user's cache that holds the copies. It has the name of the
/// first command line that wrote there. A copy is named for what it holds, so
/// every command line can read the same one.
const CACHE: &str = "assay/catalogues";

/// Which state of a checkout to read.
#[derive(Debug, Clone)]
pub enum State {
    /// A commit, by any name git knows it by.
    Commit(String),
    /// The files as they are on disk.
    WorkingFiles,
}

/// A catalogue that can be read.
#[derive(Debug, Clone)]
pub struct Catalogue {
    /// The folder its files are read from, in full.
    pub folder: PathBuf,
    /// The commit in `folder`, and the checkout it came from. `None` when
    /// `folder` is the checkout itself.
    commit: Option<(String, PathBuf)>,
}

impl Catalogue {
    /// Open the catalogue in a checkout.
    ///
    /// ```no_run
    /// use alloy_workbench::catalogue::{Catalogue, State, user_cache};
    /// use std::path::Path;
    ///
    /// let checkout = Path::new("catalogue");
    ///
    /// // The files as they are, with changes that are not committed.
    /// let edited = Catalogue::open(checkout, &State::WorkingFiles, user_cache)?;
    /// assert_eq!(edited.folder, edited.checkout());
    ///
    /// // A commit is copied to the cache, and read from there.
    /// let committed = Catalogue::open(checkout, &State::Commit("HEAD".into()), user_cache)?;
    /// assert_ne!(committed.folder, committed.checkout());
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn open(
        checkout: &Path,
        state: &State,
        cache: impl FnOnce() -> Result<PathBuf>,
    ) -> Result<Self> {
        let checkout = checkout.canonicalize().with_context(|| {
            format!("the catalogue folder {} cannot be read", checkout.display())
        })?;
        let State::Commit(named) = state else {
            return Ok(Self {
                folder: checkout,
                commit: None,
            });
        };
        if git::read(&checkout, &["rev-parse", "--git-dir"], b"").is_none() {
            bail!(
                "{} is not a git checkout, so there is no commit to read the catalogue from. Clone the catalogue with git, or add --working-files to read the files as they are",
                checkout.display()
            );
        }
        let name = |revision: String| {
            let line = git::read(
                &checkout,
                &["rev-parse", "--verify", "--end-of-options", &revision],
                b"",
            )?;
            String::from_utf8(line).ok().map(|name| name.trim().to_owned())
        };
        let commit = name(format!("{named}^{{commit}}")).ok_or_else(|| {
            anyhow!("the catalogue in {} has no commit '{named}'", checkout.display())
        })?;
        let files = name(format!("{commit}:./"))
            .and_then(|tree| Some((tree, committed_files(&checkout, &commit)?)));
        let (tree, files) = files.ok_or_else(|| {
            anyhow!("the files of '{named}' in {} cannot be read from git", checkout.display())
        })?;
        let folder = write_once(&cache()?.join(CACHE), &tree, &files)?;
        Ok(Self {
            folder,
            commit: Some((commit, checkout)),
        })
    }

    /// What tells the graph where the catalogue and the codebase stand.
    pub(crate) fn revisions(&self) -> Box<dyn RevisionGateway> {
        Box::new(Revisions(self.clone()))
    }

    /// The checkout, in full.
    ///
    /// Show this folder to a person. Read files from `folder`, which can be a copy in
    /// the cache.
    ///
    /// ```no_run
    /// # use alloy_workbench::catalogue::Catalogue;
    /// # fn show(catalogue: &Catalogue) {
    /// println!("The catalogue is in {}.", catalogue.checkout().display());
    /// let ecosystems = catalogue.folder.join("ecosystems.toml");
    /// # }
    /// ```
    pub fn checkout(&self) -> &Path {
        self.commit.as_ref().map_or(&self.folder, |(_, checkout)| checkout)
    }

    /// Where what is read stands, when the checkout has a history. Files that
    /// decide nothing, such as a page of documentation, do not count.
    ///
    /// ```no_run
    /// # use alloy_workbench::catalogue::Catalogue;
    /// # fn show(catalogue: &Catalogue) {
    /// match catalogue.revision() {
    ///     Some(revision) if revision.is_clean() => println!("Read commit {}.", revision.short()),
    ///     // Only working files can have changes. A commit that is read is always clean.
    ///     Some(revision) => println!("Read commit {} with changes.", revision.short()),
    ///     None => println!("Read a folder that has no history."),
    /// }
    /// # }
    /// ```
    pub fn revision(&self) -> Option<Revision> {
        Revisions(self.clone()).revision(&self.folder, Scope::Only(&READ))
    }

    /// True when the checkout holds changes to the catalogue that are not in
    /// the commit that is read.
    pub(crate) fn leaves_changes_out(&self) -> bool {
        self.commit.is_some() && self.has_uncommitted_changes()
    }

    /// True when the checkout holds changes to the catalogue that are not
    /// committed, whether they are read or not.
    ///
    /// It is false when the checkout has no history to compare with.
    ///
    /// ```no_run
    /// # use alloy_workbench::catalogue::Catalogue;
    /// # fn show(catalogue: &Catalogue) {
    /// if catalogue.has_uncommitted_changes() {
    ///     println!("Commit the catalogue to share your changes.");
    /// }
    /// # }
    /// ```
    pub fn has_uncommitted_changes(&self) -> bool {
        GitRevision
            .revision(self.checkout(), Scope::Only(&READ))
            .is_some_and(|revision| !revision.is_clean())
    }

    /// What to tell a person whose changes are not read.
    ///
    /// There is a notice only when a commit is read. Working files leave nothing out.
    ///
    /// ```no_run
    /// # use alloy_workbench::{Answer, catalogue::Catalogue};
    /// # fn tell(catalogue: &Catalogue, answer: &mut Answer) {
    /// answer.notices.extend(catalogue.left_out_notice());
    /// # }
    /// ```
    pub fn left_out_notice(&self) -> Option<String> {
        self.leaves_changes_out().then(|| {
            "The catalogue has changes that are not committed. They were not used. Add --working-files to use them."
                .into()
        })
    }

    /// True when the files are read as they are in the checkout.
    ///
    /// Only such a catalogue can be edited.
    ///
    /// ```no_run
    /// # use alloy_workbench::catalogue::Catalogue;
    /// # fn check(catalogue: &Catalogue) -> anyhow::Result<()> {
    /// if !catalogue.is_working_files() {
    ///     anyhow::bail!("this is a copy of a commit. Open the working files to edit them");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn is_working_files(&self) -> bool {
        self.commit.is_none()
    }
}

/// Git, with the folder in the cache standing for the commit it holds.
struct Revisions(Catalogue);

impl Revisions {
    fn commit_in(&self, tree: &Path) -> Option<(&str, &Path)> {
        let (commit, checkout) = self.0.commit.as_ref()?;
        (tree == self.0.folder).then_some((commit.as_str(), checkout.as_path()))
    }
}

impl RevisionGateway for Revisions {
    fn revision(&self, tree: &Path, scope: Scope<'_>) -> Option<Revision> {
        match self.commit_in(tree) {
            Some((commit, _)) => Some(Revision::At(commit.to_owned())),
            None => GitRevision.revision(tree, scope),
        }
    }

    fn working_tree(&self, tree: &Path) -> Option<Vec<TreeEntry>> {
        match self.commit_in(tree) {
            Some((commit, checkout)) => GitRevision.committed_tree(checkout, commit),
            None => GitRevision.working_tree(tree),
        }
    }

    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>> {
        let tree = self.commit_in(tree).map_or(tree, |(_, checkout)| checkout);
        GitRevision.committed_tree(tree, commit)
    }

    fn children(&self, tree: &Path, commit: &str) -> Vec<String> {
        let tree = self.commit_in(tree).map_or(tree, |(_, checkout)| checkout);
        GitRevision.children(tree, commit)
    }
}

/// The folder of the user's cache.
///
/// Give the function itself to [`Catalogue::open`], which calls it only to read a
/// commit. Working files can then be read where there is no cache folder.
///
/// ```no_run
/// use alloy_workbench::catalogue::{Catalogue, State, user_cache};
/// use std::path::Path;
///
/// let state = State::Commit("v1.2.0".into());
/// let catalogue = Catalogue::open(Path::new("catalogue"), &state, user_cache)?;
/// assert!(catalogue.folder.starts_with(user_cache()?.canonicalize()?));
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn user_cache() -> Result<PathBuf> {
    let folder = |variable: &str| {
        std::env::var_os(variable)
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
    };
    folder("XDG_CACHE_HOME")
        .or_else(|| folder("LOCALAPPDATA"))
        .or_else(|| folder("HOME").map(|home| home.join(".cache")))
        .ok_or_else(|| {
            anyhow!(
                "there is no cache folder to write the catalogue to. Set XDG_CACHE_HOME to a folder, in full"
            )
        })
}

/// What a file is, apart from what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Plain,
    Program,
    Link,
}

/// The files of a commit under a folder, by their path from it.
type Files = BTreeMap<PathBuf, (Sort, Vec<u8>)>;

/// Read every file of a commit. Another repository inside this one is not a
/// part of it, and is left out.
fn committed_files(checkout: &Path, commit: &str) -> Option<Files> {
    let listing = git::read(checkout, &["ls-tree", "-r", "-z", commit], b"")?;
    let mut entries = vec![];
    for line in listing.split(|byte| *byte == 0).filter(|line| !line.is_empty()) {
        // "<mode> <type> <hash>\t<path>"
        let (about, path) = std::str::from_utf8(line).ok()?.split_once('\t')?;
        let mut fields = about.split(' ');
        let (mode, kind, blob) = (fields.next()?, fields.next()?, fields.next()?);
        let sort = match mode {
            "100755" => Sort::Program,
            "120000" => Sort::Link,
            _ => Sort::Plain,
        };
        let path = PathBuf::from(path);
        if !path.components().all(|part| matches!(part, Component::Normal(_))) {
            return None;
        }
        if kind == "blob" {
            entries.push((path, sort, blob.to_owned()));
        }
    }
    let wanted: String = entries.iter().map(|(_, _, blob)| format!("{blob}\n")).collect();
    let contents = git::read(checkout, &["cat-file", "--batch"], wanted.as_bytes())?;
    let mut rest = contents.as_slice();
    let mut files = Files::new();
    for (path, sort, _) in entries {
        // "<hash> blob <size>\n<content>\n"
        let end = rest.iter().position(|byte| *byte == b'\n')?;
        let size: usize =
            std::str::from_utf8(&rest[..end]).ok()?.rsplit(' ').next()?.parse().ok()?;
        let content = rest.get(end + 1..end + 1 + size)?;
        files.insert(path, (sort, content.to_vec()));
        rest = rest.get(end + 2 + size..)?;
    }
    Some(files)
}

/// The folder `name` under `parent` with exactly these files in it.
fn write_once(parent: &Path, name: &str, files: &Files) -> Result<PathBuf> {
    let problem =
        || format!("the catalogue cannot be written to the cache in {}", parent.display());
    fs::create_dir_all(parent).with_context(problem)?;
    // In full, so it is the same path wherever it is named.
    let folder = parent.canonicalize().with_context(problem)?.join(name);
    if holds(&folder, files) {
        return Ok(folder);
    }
    // Written beside its place and then moved there, so a run that is stopped
    // never leaves half a catalogue.
    let staging = tempfile::tempdir_in(parent).with_context(problem)?;
    let staged = staging.path().join(name);
    for (path, (sort, content)) in files {
        let path = staged.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(problem)?;
        }
        write(&path, *sort, content).with_context(problem)?;
    }
    // Another run can have put it there since, and be using it.
    if holds(&folder, files) {
        return Ok(folder);
    }
    if folder.exists() {
        fs::remove_dir_all(&folder).with_context(problem)?;
    }
    match fs::rename(&staged, &folder) {
        // Another run can have put it there first.
        Err(_) if holds(&folder, files) => Ok(folder),
        done => done.map(|()| folder).with_context(problem),
    }
}

#[cfg(unix)]
fn write(path: &Path, sort: Sort, content: &[u8]) -> std::io::Result<()> {
    use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt, fs::symlink};
    if sort == Sort::Link {
        return symlink(std::ffi::OsStr::from_bytes(content), path);
    }
    fs::write(path, content)?;
    let mode = if sort == Sort::Program { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn write(path: &Path, _: Sort, content: &[u8]) -> std::io::Result<()> {
    fs::write(path, content)
}

/// What is at a path, when it is a file or a link.
#[cfg(unix)]
fn read(path: &Path) -> Option<(Sort, Vec<u8>)> {
    use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt};
    let about = fs::symlink_metadata(path).ok()?;
    if about.is_symlink() {
        return Some((Sort::Link, fs::read_link(path).ok()?.as_os_str().as_bytes().to_vec()));
    }
    let sort = if about.permissions().mode() & 0o100 == 0 {
        Sort::Plain
    } else {
        Sort::Program
    };
    Some((sort, fs::read(path).ok()?))
}

/// True when a folder holds these files and nothing else.
#[cfg(unix)]
fn holds(folder: &Path, files: &Files) -> bool {
    let mut found = 0;
    let mut folders = vec![folder.to_owned()];
    while let Some(inside) = folders.pop() {
        let Ok(entries) = fs::read_dir(inside) else {
            return false;
        };
        for entry in entries {
            let Ok((path, kind)) = entry.and_then(|entry| Ok((entry.path(), entry.file_type()?)))
            else {
                return false;
            };
            if kind.is_dir() {
                folders.push(path);
                continue;
            }
            let wanted = path.strip_prefix(folder).ok().and_then(|path| files.get(path));
            if wanted.is_none() || read(&path).as_ref() != wanted {
                return false;
            }
            found += 1;
        }
    }
    found == files.len()
}

/// Modes and links are not kept here, so what is there cannot be compared
/// with the commit, and it is written again.
#[cfg(not(unix))]
fn holds(_: &Path, _: &Files) -> bool {
    false
}
