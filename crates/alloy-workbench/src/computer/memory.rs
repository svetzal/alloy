//! A computer that is held in memory.
use super::Computer;
use crate::Error;
use alloy_graph::{
    Revision, Scope, TreeEntry,
    env::{Clock, RevisionGateway},
    files::{Content, FileGateway, MemoryFiles},
    revision::fingerprint,
};
use jiff::Timestamp;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// The folder for copies of commits, away from what a test puts in the files.
const CACHE: &str = "/cache";

/// Midday on 4 December 2026, in seconds. It is then until a test says otherwise.
const NOW: i64 = 1_796_385_600;

/// The fewest letters that name a commit.
const FEWEST_LETTERS: usize = 4;

/// A computer in memory, which does what a real one does. It reads nothing from
/// disk, starts no git, and its time stands still until somebody sets it. Nobody has a
/// name or a home folder there until one is given.
///
/// A clone is a handle on the same computer. So a test can keep one, give one to
/// what it tests, and change a file or commit in between.
///
/// A checkout here has one line of commits. A commit is known by its full name, by
/// the first letters of it, and as `HEAD`. There is no file that git ignores, and a
/// change to nothing but the mark of a program does not show.
///
/// ```
/// use alloy_graph::files::FileGateway;
/// use alloy_workbench::computer::{Computer, MemoryComputer};
/// use std::path::Path;
///
/// let computer = MemoryComputer::default();
/// let catalogue = Path::new("/work/catalogue");
/// computer.files.put(catalogue.join("ecosystems.toml"), "[rust]");
/// let commit = computer.commit(catalogue);
///
/// // An edit after the commit is not in it.
/// computer.files.put(catalogue.join("ecosystems.toml"), "[elixir]");
/// let copy = computer.copy_of_commit(catalogue, &commit)?.expect("it was just made");
/// assert_eq!(computer.files.read(&copy.join("ecosystems.toml"))?, "[rust]");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct MemoryComputer {
    /// Its files. Change them as a person would.
    pub files: MemoryFiles,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// `None` for the root.
    current_folder: Option<PathBuf>,
    /// The commits of each checkout, the first one first, by its top folder.
    checkouts: BTreeMap<PathBuf, Vec<Commit>>,
    /// The name that git has in a checkout, by its top folder.
    names_in_git: BTreeMap<PathBuf, String>,
    user_name: Option<String>,
    home_folder: Option<PathBuf>,
    /// `None` for [`NOW`].
    time: Option<Timestamp>,
}

#[derive(Debug, Clone)]
struct Commit {
    name: String,
    files: Contents,
}

/// Files and links, by their path from a folder.
type Contents = BTreeMap<PathBuf, Content>;

impl MemoryComputer {
    /// Go to a folder, as `cd` does before a program is started there.
    ///
    /// ```
    /// use alloy_workbench::{Places, computer::MemoryComputer};
    /// use std::path::Path;
    ///
    /// let computer = MemoryComputer::default();
    /// computer.files.put("/work/rates/src/main.rs", "");
    /// computer.start_checkout("/work/rates");
    /// computer.go_to("/work/rates/src");
    ///
    /// let here = Places { repo: None, catalogue: None };
    /// assert_eq!(here.codebase(&computer)?, Path::new("/work/rates"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn go_to(&self, folder: impl Into<PathBuf>) {
        self.state().current_folder = Some(folder.into());
    }

    /// Make a folder a git checkout with no commit, as `git init` does. The folder
    /// is made when needed. One that is a checkout stays as it is.
    ///
    /// ```
    /// use alloy_workbench::computer::{Computer, MemoryComputer};
    /// use std::path::Path;
    ///
    /// let computer = MemoryComputer::default();
    /// computer.start_checkout("/work/rates");
    /// assert!(computer.is_in_git(Path::new("/work/rates")));
    /// assert_eq!(computer.commit_named(Path::new("/work/rates"), "HEAD"), None);
    /// ```
    pub fn start_checkout(&self, folder: impl AsRef<Path>) {
        // Some rules look for this folder, such as those on where a codebase ends.
        self.files.put_folder(folder.as_ref().join(".git"));
        let top = self.in_full(folder.as_ref());
        self.state().checkouts.entry(top).or_default();
    }

    /// Commit every file of a checkout as it is now, and say what the commit is
    /// called. A folder that is not the top of a checkout becomes one.
    ///
    /// ```
    /// use alloy_graph::{Revision, Scope};
    /// use alloy_workbench::computer::{Computer, MemoryComputer};
    /// use std::path::Path;
    ///
    /// let computer = MemoryComputer::default();
    /// computer.files.put("/work/rates/README.md", "Rates");
    /// let commit = computer.commit("/work/rates");
    /// let stands = || computer.revisions().revision(Path::new("/work/rates"), Scope::Whole);
    /// assert_eq!(stands(), Some(Revision::At(commit.clone())));
    ///
    /// computer.files.put("/work/rates/README.md", "Rate card");
    /// assert_eq!(stands(), Some(Revision::NextAfter(commit)));
    /// ```
    pub fn commit(&self, folder: impl AsRef<Path>) -> String {
        self.start_checkout(&folder);
        let top = self.in_full(folder.as_ref());
        let mut state = self.state();
        let files = self.files_of(&state, &top);
        // No two commits have the same name, and the short names differ too.
        let number = state.checkouts.values().map(Vec::len).sum::<usize>() + 1;
        let name = format!("{number:07x}{:033x}", 0);
        state.checkouts.entry(top).or_default().push(Commit {
            name: name.clone(),
            files,
        });
        name
    }

    /// Set the name of whoever commits in a checkout, as `git config user.name` does.
    ///
    /// ```
    /// use alloy_workbench::computer::{Computer, MemoryComputer};
    /// use std::path::Path;
    ///
    /// let computer = MemoryComputer::default();
    /// computer.start_checkout("/work/rates");
    /// computer.set_name_in_git("/work/rates", "Robin Example");
    /// let name = computer.name_in_git(Path::new("/work/rates"));
    /// assert_eq!(name.as_deref(), Some("Robin Example"));
    /// ```
    pub fn set_name_in_git(&self, checkout: impl AsRef<Path>, name: impl Into<String>) {
        let top = self.in_full(checkout.as_ref());
        self.state().names_in_git.insert(top, name.into());
    }

    /// Say who uses the computer: the name that the person has there, and the home
    /// folder. The folder is made when needed.
    ///
    /// ```
    /// use alloy_workbench::computer::{Computer, MemoryComputer};
    /// use std::path::Path;
    ///
    /// let computer = MemoryComputer::default();
    /// assert_eq!(computer.home_folder(), None);
    /// computer.set_user("robin", "/home/robin");
    /// assert_eq!(computer.user_name().as_deref(), Some("robin"));
    /// assert_eq!(computer.home_folder().as_deref(), Some(Path::new("/home/robin")));
    /// ```
    pub fn set_user(&self, name: impl Into<String>, home_folder: impl Into<PathBuf>) {
        let home_folder = home_folder.into();
        self.files.put_folder(&home_folder);
        let mut state = self.state();
        state.user_name = Some(name.into());
        state.home_folder = Some(home_folder);
    }

    /// Set the time. It stands still there until it is set again, also for a clock that
    /// somebody has already.
    ///
    /// ```
    /// use alloy_workbench::computer::{Computer, MemoryComputer};
    /// use jiff::SignedDuration;
    ///
    /// let computer = MemoryComputer::default();
    /// let clock = computer.clock();
    /// let start = clock.now();
    /// computer.set_time(start + SignedDuration::from_hours(1));
    /// assert_eq!(clock.now().duration_since(start), SignedDuration::from_hours(1));
    /// ```
    pub fn set_time(&self, time: Timestamp) {
        self.state().time = Some(time);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A test that failed while it held the lock left a whole state.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn in_full(&self, folder: &Path) -> PathBuf {
        self.files.resolve(folder).unwrap_or_else(|_| folder.to_owned())
    }

    /// The checkout that a folder is in: its top folder, and the way from there.
    fn checkout_of(&self, state: &State, folder: &Path) -> Option<(PathBuf, PathBuf)> {
        let folder = self.files.resolve(folder).ok()?;
        let top = folder.ancestors().find(|top| state.checkouts.contains_key(*top))?;
        let inside = folder.strip_prefix(top).ok()?;
        Some((top.to_owned(), inside.to_owned()))
    }

    /// The files that a checkout has now. What is in another checkout inside it is
    /// not part of it.
    fn files_of(&self, state: &State, top: &Path) -> Contents {
        let others: Vec<&Path> = state
            .checkouts
            .keys()
            .filter_map(|other| other.strip_prefix(top).ok())
            .filter(|other| !other.as_os_str().is_empty())
            .collect();
        let mut files = self.files.contents(top);
        files.retain(|path, _| {
            !path.starts_with(".git") && !others.iter().any(|other| path.starts_with(other))
        });
        files
    }

    /// The commits of the checkout that a folder is in, and the way to the folder
    /// from its top.
    fn history(&self, folder: &Path) -> Option<(Vec<Commit>, PathBuf)> {
        let state = self.state();
        let (top, inside) = self.checkout_of(&state, folder)?;
        Some((state.checkouts.get(&top)?.clone(), inside))
    }

    /// The files of a folder as a commit left them.
    fn committed(&self, folder: &Path, commit: &str) -> Option<Contents> {
        let (commits, inside) = self.history(folder)?;
        Some(below(&find(&commits, commit)?.files, &inside))
    }
}

/// The commit that has this name.
fn find<'a>(commits: &'a [Commit], name: &str) -> Option<&'a Commit> {
    if name == "HEAD" {
        return commits.last();
    }
    commits
        .iter()
        .find(|commit| name.len() >= FEWEST_LETTERS && commit.name.starts_with(name))
}

/// What is in one folder of these files, by its path from there.
fn below(files: &Contents, folder: &Path) -> Contents {
    files
        .iter()
        .filter_map(|(path, content)| {
            Some((path.strip_prefix(folder).ok()?.to_owned(), content.clone()))
        })
        .collect()
}

/// The files as git would list them. The name of a content is the content itself, so
/// it is the same only when the content is.
fn entries(files: &Contents) -> Vec<TreeEntry> {
    files
        .iter()
        .map(|(path, content)| {
            let blob = match content {
                Content::File { bytes, .. } => format!("{bytes:x?}"),
                Content::Link(target) => format!("{target:?}"),
            };
            TreeEntry::new(path.to_string_lossy(), blob)
        })
        .collect()
}

impl Computer for MemoryComputer {
    fn files(&self) -> Box<dyn FileGateway> {
        Box::new(self.files.clone())
    }

    fn revisions(&self) -> Box<dyn RevisionGateway> {
        Box::new(self.clone())
    }

    fn clock(&self) -> Box<dyn Clock> {
        Box::new(self.clone())
    }

    fn current_folder(&self) -> io::Result<PathBuf> {
        Ok(self.state().current_folder.clone().unwrap_or_else(|| "/".into()))
    }

    fn checkout_around(&self, folder: &Path) -> Option<PathBuf> {
        self.checkout_of(&self.state(), folder).map(|(top, _)| top)
    }

    fn is_in_git(&self, folder: &Path) -> bool {
        self.checkout_around(folder).is_some()
    }

    fn commit_named(&self, folder: &Path, name: &str) -> Option<String> {
        let (commits, _) = self.history(folder)?;
        find(&commits, name).map(|commit| commit.name.clone())
    }

    fn copy_of_commit(&self, folder: &Path, commit: &str) -> Result<Option<PathBuf>, Error> {
        let Some((_, inside)) = self.history(folder) else {
            return Ok(None);
        };
        let Some(files) = self.committed(folder, commit).filter(|files| !files.is_empty()) else {
            return Ok(None);
        };
        // Joined to nothing, a path gets a separator at its end.
        let copy: PathBuf = Path::new(CACHE).join(commit).join(inside).components().collect();
        self.files.take_out(&copy);
        for (path, content) in files {
            let path = copy.join(path);
            match content {
                Content::Link(target) => self.files.put_link(path, target),
                Content::File { bytes, executable } => {
                    self.files.put(&path, bytes);
                    self.files.set_executable(&path, executable);
                }
            }
        }
        Ok(Some(copy))
    }

    fn name_in_git(&self, folder: &Path) -> Option<String> {
        let state = self.state();
        let (top, _) = self.checkout_of(&state, folder)?;
        state.names_in_git.get(&top).cloned()
    }

    fn user_name(&self) -> Option<String> {
        self.state().user_name.clone()
    }

    fn home_folder(&self) -> Option<PathBuf> {
        self.state().home_folder.clone()
    }
}

impl RevisionGateway for MemoryComputer {
    fn revision(&self, tree: &Path, scope: Scope<'_>) -> Option<Revision> {
        let head = self.commit_named(tree, "HEAD")?;
        let print = |entries: Vec<TreeEntry>| fingerprint(&entries, scope);
        let committed = print(self.committed_tree(tree, &head)?);
        Some(if print(self.working_tree(tree)?) == committed {
            Revision::At(head)
        } else {
            Revision::NextAfter(head)
        })
    }

    fn working_tree(&self, tree: &Path) -> Option<Vec<TreeEntry>> {
        let state = self.state();
        let (top, inside) = self.checkout_of(&state, tree)?;
        Some(entries(&below(&self.files_of(&state, &top), &inside)))
    }

    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>> {
        self.committed(tree, commit).map(|files| entries(&files))
    }

    fn children(&self, tree: &Path, commit: &str) -> Vec<String> {
        let (commits, _) = self.history(tree).unwrap_or_default();
        commits
            .windows(2)
            .filter(|pair| pair[0].name == commit)
            .map(|pair| pair[1].name.clone())
            .collect()
    }
}

impl Clock for MemoryComputer {
    fn now(&self) -> Timestamp {
        self.state()
            .time
            .unwrap_or_else(|| Timestamp::from_second(NOW).expect("a date in 2026 is in range"))
    }
}
