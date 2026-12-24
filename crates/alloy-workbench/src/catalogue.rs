//! The catalogue: where its intents and its checks are read from.
//!
//! A command line reads a commit of the catalogue, unless it is told to read the
//! files in the checkout as they are. The desktop app always reads those files. The
//! commit's files are written to a folder in the user's cache, named for what they
//! hold. Each run compares the folder with the commit first, and writes it again when
//! they differ. Git is only read.
use crate::{Error, computer::Computer, error::NAME_THE_CATALOGUE};
use alloy_graph::{Revision, Scope, TreeEntry, env::RevisionGateway};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// The parts of a catalogue that decide what a run does.
const READ: [&str; 5] = ["intents", "claims", "checks", "packs", "ecosystems.toml"];

/// Which state of a checkout to read.
#[derive(Debug, Clone)]
pub enum State {
    /// A commit, by any name git knows it by.
    Commit(String),
    /// The files as they are on disk.
    WorkingFiles,
}

/// A catalogue that can be read.
#[derive(Clone)]
pub struct Catalogue {
    /// The folder its files are read from, in full.
    pub folder: PathBuf,
    /// The commit in `folder`, and the checkout it came from. `None` when
    /// `folder` is the checkout itself.
    commit: Option<(String, PathBuf)>,
    /// The computer that it is on.
    pub(crate) computer: Arc<dyn Computer>,
}

impl Catalogue {
    /// Open the catalogue in a checkout.
    ///
    /// ```
    /// use alloy_workbench::{
    ///     catalogue::{Catalogue, State},
    ///     computer::{Computer, MemoryComputer},
    /// };
    /// use std::{path::Path, sync::Arc};
    ///
    /// // A program gives a `ThisComputer`. This one is in memory.
    /// let memory = MemoryComputer::default();
    /// memory.files.put("/work/catalogue/ecosystems.toml", "");
    /// memory.commit("/work/catalogue");
    /// let computer: Arc<dyn Computer> = Arc::new(memory);
    /// let checkout = Path::new("/work/catalogue");
    ///
    /// // The files as they are, with changes that are not committed.
    /// let edited = Catalogue::open(checkout, &State::WorkingFiles, &computer)?;
    /// assert_eq!(edited.folder, edited.checkout());
    ///
    /// // A commit is copied to the cache, and read from there.
    /// let committed = Catalogue::open(checkout, &State::Commit("HEAD".into()), &computer)?;
    /// assert_ne!(committed.folder, committed.checkout());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn open(
        checkout: &Path,
        state: &State,
        computer: &Arc<dyn Computer>,
    ) -> Result<Self, Error> {
        let checkout = computer.files().resolve(checkout).map_err(|source| Error::Folder {
            folder: format!("the catalogue folder {}", checkout.display()),
            next: NAME_THE_CATALOGUE,
            source,
        })?;
        let State::Commit(named) = state else {
            return Ok(Self {
                folder: checkout,
                commit: None,
                computer: computer.clone(),
            });
        };
        if !computer.is_in_git(&checkout) {
            return Err(Error::NoCommit(format!(
                "{} is not a git checkout, so there is no commit to read the catalogue from. Clone the catalogue with git, or add --working-files to read the files as they are",
                checkout.display()
            )));
        }
        let commit = computer.commit_named(&checkout, named).ok_or_else(|| {
            Error::NoCommit(format!(
                "the catalogue in {} has no commit '{named}'",
                checkout.display()
            ))
        })?;
        let folder = computer.copy_of_commit(&checkout, &commit)?.ok_or_else(|| {
            Error::NoCommit(format!(
                "the files of '{named}' in {} cannot be read from git",
                checkout.display()
            ))
        })?;
        Ok(Self {
            folder,
            commit: Some((commit, checkout)),
            computer: computer.clone(),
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
        self.computer
            .revisions()
            .revision(self.checkout(), Scope::Only(&READ))
            .is_some_and(|revision| !revision.is_clean())
    }

    /// Refuse a folder that is no catalogue, because it has no folder of intents.
    ///
    /// Opening a catalogue does not look, so that whoever only needs its folder can
    /// have it. [`Session`](crate::Session) looks before it reads one.
    ///
    /// ```
    /// use alloy_workbench::{
    ///     catalogue::{Catalogue, State},
    ///     computer::{Computer, MemoryComputer},
    /// };
    /// use std::{path::Path, sync::Arc};
    ///
    /// let memory = MemoryComputer::default();
    /// memory.files.put("/work/notes/README.md", "");
    /// let computer: Arc<dyn Computer> = Arc::new(memory);
    /// let notes = Catalogue::open(Path::new("/work/notes"), &State::WorkingFiles, &computer)?;
    /// let error = notes.must_have_intents().unwrap_err().to_string();
    /// assert!(error.starts_with("the catalogue has no intents folder"));
    /// // It says what to do next.
    /// assert!(error.contains("--catalogue DIR"));
    /// # Ok::<(), alloy_workbench::Error>(())
    /// ```
    pub fn must_have_intents(&self) -> Result<(), Error> {
        if self.computer.files().is_folder(&self.folder.join("intents")) {
            return Ok(());
        }
        Err(Error::NotACatalogue(format!(
            "the catalogue has no intents folder, so it is not a catalogue of intents. {NAME_THE_CATALOGUE}{}",
            self.only_committed()
        )))
    }

    /// What to add when a catalogue that was read at a commit holds nothing to use. The
    /// files on disk can hold it already.
    pub(crate) fn only_committed(&self) -> &'static str {
        if self.is_working_files() {
            ""
        } else {
            ". Only what is committed was read. To read the files as they are, add --working-files"
        }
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
    /// # fn check(catalogue: &Catalogue) -> Result<(), String> {
    /// if !catalogue.is_working_files() {
    ///     return Err("this is a copy of a commit. Open the working files to edit them".into());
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
            None => self.0.computer.revisions().revision(tree, scope),
        }
    }

    fn working_tree(&self, tree: &Path) -> Option<Vec<TreeEntry>> {
        match self.commit_in(tree) {
            Some((commit, checkout)) => {
                self.0.computer.revisions().committed_tree(checkout, commit)
            }
            None => self.0.computer.revisions().working_tree(tree),
        }
    }

    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>> {
        let tree = self.commit_in(tree).map_or(tree, |(_, checkout)| checkout);
        self.0.computer.revisions().committed_tree(tree, commit)
    }

    fn children(&self, tree: &Path, commit: &str) -> Vec<String> {
        let tree = self.commit_in(tree).map_or(tree, |(_, checkout)| checkout);
        self.0.computer.revisions().children(tree, commit)
    }
}
