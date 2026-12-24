//! A codebase and a catalogue, read together.
use crate::{
    Common, Error, Places,
    author::author,
    catalogue::{Catalogue, State},
    common::{Folder, Folders},
    computer::Computer,
};
use alloy_graph::{
    DomainModel, Draft, Environment, GraphStore, Inputs, Written,
    domain::{
        CodebaseView,
        commands::{self, Command},
    },
    ecosystems::{self, Project},
    env::{RandomIds, RevisionGateway},
    model::NamedNode,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// A catalogue, and a codebase when there is one, read at one moment.
pub struct Session {
    root: Option<PathBuf>,
    /// The catalogue.
    pub catalogue: Catalogue,
    store: GraphStore,
    /// What they say.
    pub model: DomainModel,
}

/// One try at reading a catalogue, with a codebase when there is one.
pub struct Reading {
    /// Where it looked, whether it could read what is there or not.
    pub folders: Folders,
    /// What it read, or why it could not.
    pub session: Result<Session, Error>,
}

impl Reading {
    /// Read the catalogue's files as they are on disk. `no_repo` leaves the
    /// codebase out.
    ///
    /// Use it for a window, which shows where it looked even when nothing could be
    /// read. A command line uses [`Session::open`].
    ///
    /// ```no_run
    /// use alloy_workbench::{Places, Printed, Reading, computer::{Computer, ThisComputer}};
    /// use std::sync::Arc;
    ///
    /// let places = Places {
    ///     repo: None,
    ///     catalogue: Some("catalogue".into()),
    /// };
    /// let computer: Arc<dyn Computer> = Arc::new(ThisComputer::default());
    /// let reading = Reading::of_working_files(&places, true, &computer);
    /// if let Some(folder) = &reading.folders.catalogue {
    ///     println!("Catalogue: {}", folder.short);
    /// }
    /// match reading.session {
    ///     Ok(session) => println!("{} intents", session.model.intent_rows().len()),
    ///     // With what led to it, as a command line prints it.
    ///     Err(error) => print!("{}", Printed::of(Err(error)).err),
    /// }
    /// ```
    pub fn of_working_files(places: &Places, no_repo: bool, computer: &Arc<dyn Computer>) -> Self {
        let session = Session::open_working_files(places, no_repo, computer);
        Self {
            folders: match &session {
                Ok(session) => session.folders(),
                Err(_) => places.tried(no_repo, computer.as_ref()),
            },
            session,
        }
    }
}

impl Session {
    fn open_working_files(
        places: &Places,
        no_repo: bool,
        computer: &Arc<dyn Computer>,
    ) -> Result<Self, Error> {
        let root = if no_repo {
            None
        } else {
            places.codebase_with_records(computer.as_ref())?
        };
        let catalogue = Catalogue::open(places.checkout()?, &State::WorkingFiles, computer)?;
        Self::read(root, catalogue)
    }

    /// The folders that were read.
    fn folders(&self) -> Folders {
        let at = |folder: &Path| Folder::at(folder, self.catalogue.computer.as_ref());
        Folders {
            catalogue: Some(at(self.catalogue.checkout())),
            codebase: self.root.as_deref().map(at),
        }
    }

    /// Read the codebase and the catalogue a command names, on this computer or on one
    /// in memory.
    ///
    /// It reads the catalogue at `HEAD`, unless the options say otherwise.
    ///
    /// ```no_run
    /// use alloy_workbench::{Answer, Common, Session, computer::Computer};
    /// use serde_json::json;
    /// use std::sync::Arc;
    ///
    /// /// A command that says what the codebase is called.
    /// fn run(common: &Common, computer: &Arc<dyn Computer>) -> Result<Answer, alloy_workbench::Error> {
    ///     let session = Session::open(common, computer)?;
    ///     let title = &session.codebase()?.title;
    ///     let report = json!({"title": title});
    ///     Ok(Answer::new(common.json, format!("{title}\n"), &report, session.notices()))
    /// }
    /// ```
    pub fn open(common: &Common, computer: &Arc<dyn Computer>) -> Result<Self, Error> {
        let root = common.places.codebase(computer.as_ref())?;
        let checkout = common.places.checkout()?;
        let state = if common.working_files {
            State::WorkingFiles
        } else {
            State::Commit(common.catalogue_revision.clone().unwrap_or_else(|| "HEAD".into()))
        };
        let catalogue = Catalogue::open(checkout, &state, computer)?;
        Self::read(Some(root), catalogue)
    }

    /// Read both again. A catalogue that was opened at a commit is read at that same
    /// commit, and everything else as it is now.
    ///
    /// Use it after something that takes long or that writes. A session does not see
    /// changes to the files by itself.
    ///
    /// ```no_run
    /// # use alloy_workbench::Session;
    /// # fn check(before: &Session, run_the_checks: impl Fn()) -> Result<(), alloy_workbench::Error> {
    /// run_the_checks();
    /// let now = before.again()?;
    /// // This has the commits, and a fingerprint of files that are not committed.
    /// if now.model.context() != before.model.context() {
    ///     println!("The codebase or the catalogue changed while the checks ran.");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn again(&self) -> Result<Self, Error> {
        Self::read(self.root.clone(), self.catalogue.clone())
    }

    /// Read a catalogue, with the codebase at a root or on its own.
    pub(crate) fn read(root: Option<PathBuf>, catalogue: Catalogue) -> Result<Self, Error> {
        if !catalogue.computer.files().is_folder(&catalogue.folder.join("intents")) {
            return Err(Error::NotACatalogue(format!(
                "the catalogue has no intents folder, so it is not a catalogue of intents. Name a checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one{}",
                only_committed(&catalogue)
            )));
        }
        let store = build(
            &Inputs {
                atlas: Some(catalogue.folder.clone()),
                editable: catalogue.is_working_files(),
                repository: root.clone(),
            },
            catalogue.revisions(),
            catalogue.computer.as_ref(),
        )?;
        if store.report().records == 0 {
            return Err(Error::NotACatalogue(format!(
                "the catalogue has no intent that can be read. To see what is wrong with its files, run: assay validate --catalogue DIR{}",
                only_committed(&catalogue)
            )));
        }
        let model = store.domain()?;
        Ok(Self {
            root,
            catalogue,
            store,
            model,
        })
    }

    /// The root of the codebase, in full.
    ///
    /// It is an error when the catalogue was read alone.
    ///
    /// ```no_run
    /// # use alloy_workbench::Session;
    /// # fn show(session: &Session) -> Result<(), alloy_workbench::Error> {
    /// println!("The codebase is in {}.", session.root()?.display());
    /// # Ok(())
    /// # }
    /// ```
    pub fn root(&self) -> Result<&Path, Error> {
        self.root.as_deref().ok_or(Error::NoCodebase)
    }

    /// The name that a decision about the codebase is recorded with: the one git
    /// records for commits there, or the user's.
    ///
    /// Ask before anything is recorded. With no name to be found, this is an error that
    /// says how to set one.
    ///
    /// ```no_run
    /// # use alloy_workbench::Session;
    /// # fn decide(session: &Session) -> Result<(), alloy_workbench::Error> {
    /// let by = session.author()?;
    /// println!("Adopted, as decided by {by}.");
    /// # Ok(())
    /// # }
    /// ```
    pub fn author(&self) -> Result<String, Error> {
        author(self.root()?, self.catalogue.computer.as_ref())
    }

    /// The codebase.
    ///
    /// It is an error when the catalogue was read alone.
    ///
    /// ```no_run
    /// # use alloy_workbench::{Session, key};
    /// # fn show(session: &Session) -> Result<(), alloy_workbench::Error> {
    /// for standing in session.codebase()?.needs_attention() {
    ///     println!("{}: {}", key(&standing.intent), standing.sentence());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn codebase(&self) -> Result<&CodebaseView, Error> {
        codebase(&self.model)
    }

    /// Refuse to record anything about a codebase that is not described yet.
    ///
    /// Call it first in a command that records something. The error says how to
    /// describe the codebase.
    ///
    /// ```no_run
    /// # use alloy_workbench::Session;
    /// # fn adopt(session: &Session) -> Result<(), alloy_workbench::Error> {
    /// session.needs_records()?;
    /// // From here on, there is a codebase to record a decision about.
    /// # Ok(())
    /// # }
    /// ```
    pub fn needs_records(&self) -> Result<(), Error> {
        if self.codebase()?.declared {
            return Ok(());
        }
        Err(Error::NoRecords)
    }

    /// The projects of the codebase: the one its settings describe, or those the
    /// catalogue recognizes.
    ///
    /// It is an error when nothing says what the codebase is written in. A caller that
    /// can go on without that looks for [`alloy_graph::Error::NotRecognized`] in
    /// [`Error::Graph`].
    ///
    /// ```no_run
    /// use alloy_graph::Error::NotRecognized;
    /// use alloy_workbench::Error;
    /// # use alloy_workbench::Session;
    /// # fn show(session: &Session) -> Result<(), alloy_workbench::Error> {
    /// let projects = match session.projects() {
    ///     Ok(projects) => projects,
    ///     Err(Error::Graph(NotRecognized(_))) => vec![],
    ///     Err(error) => return Err(error),
    /// };
    /// for project in &projects {
    ///     println!("{}: {:?}", project.place(), project.ecosystems);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn projects(&self) -> Result<Vec<Project>, Error> {
        Ok(ecosystems::of_codebase(
            &*self.catalogue.computer.files(),
            &self.catalogue.folder,
            self.root()?,
            &self.model,
        )?)
    }

    /// Things to tell the person about what was read.
    ///
    /// They are about records that were left out because they cannot be read, language
    /// packs, and changes that are not committed and were not used. None of them stops a
    /// command.
    ///
    /// ```no_run
    /// # use alloy_workbench::Session;
    /// # fn show(session: &Session) {
    /// for notice in session.notices() {
    ///     eprintln!("{notice}");
    /// }
    /// # }
    /// ```
    pub fn notices(&self) -> Vec<String> {
        let report = self.store.report();
        let mut notices: Vec<String> = report
            .parse_failures
            .iter()
            .map(|failure| {
                format!("The catalogue record {} cannot be read: {}", failure.path, failure.message)
            })
            .collect();
        notices.extend(report.pack_warnings.iter().cloned());
        notices.extend(self.catalogue.left_out_notice());
        notices
    }

    /// The store both were read into.
    ///
    /// Use it for what the model does not have, such as checks that were made before
    /// their commit existed. To write, use [`Session::save`].
    ///
    /// ```no_run
    /// # use alloy_workbench::Session;
    /// # fn settle(session: &mut Session) -> Result<(), alloy_workbench::Error> {
    /// for resolution in session.store().resolutions() {
    ///     println!("{}", resolution.line());
    /// }
    /// let draft = session.store().resolve_draft()?;
    /// session.save(&draft, true)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn store(&self) -> &GraphStore {
        &self.store
    }

    /// Say which files a change touches, and write them when asked. A change
    /// to the catalogue goes to the files of its checkout, so it needs a
    /// catalogue that was opened as its working files.
    ///
    /// ```no_run
    /// # use alloy_graph::domain::commands::Command;
    /// # use alloy_workbench::{Edit, Session};
    /// # fn change(mut session: Session, command: &Command) -> Result<(), alloy_workbench::Error> {
    /// let mut edit = Edit::new(&session.model);
    /// edit.make(command)?;
    ///
    /// // Only a plan. Nothing is written.
    /// let plan = session.save(&edit.draft, false)?;
    /// println!("Would write {:?} and {:?}", plan.catalogue, plan.codebase);
    ///
    /// session.save(&edit.draft, true)?;
    /// // The model is still the one from before the change, so read it again.
    /// let session = session.again()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save(&mut self, draft: &Draft, apply: bool) -> Result<Written, Error> {
        save(&mut self.store, draft, apply)
    }
}

/// What to do when a codebase has no records.
pub const NO_RECORDS: &str = "this codebase has no records yet. Describe it first, such as: assay init --name \"Rate card\" --description \"Works out what a shipment costs.\" --apply";

/// What to add when a catalogue that was read at a commit holds nothing to use. The
/// files on disk can hold it already.
fn only_committed(catalogue: &Catalogue) -> &'static str {
    if catalogue.is_working_files() {
        ""
    } else {
        ". Only what is committed was read. To read the files as they are, add --working-files"
    }
}

/// Read a catalogue, a codebase or both. Records that cannot be read are an error.
fn build(
    inputs: &Inputs,
    revisions: Box<dyn RevisionGateway>,
    computer: &dyn Computer,
) -> Result<GraphStore, Error> {
    let store = GraphStore::build(
        inputs,
        Environment {
            clock: computer.clock(),
            revisions,
            files: computer.files(),
        },
    )?;
    if let Some(failure) = store.report().repository_failures.first() {
        return Err(Error::Record {
            path: failure.path.clone(),
            message: failure.message.clone(),
        });
    }
    Ok(store)
}

/// Read the records of a codebase and nothing else.
///
/// Use it where no catalogue is needed, such as to describe a codebase for the first
/// time. A codebase with no records is not an error.
///
/// ```
/// use alloy_workbench::{computer::MemoryComputer, session::{codebase, records_alone}};
/// use std::path::Path;
///
/// // A program gives a `ThisComputer`. This one is in memory.
/// let computer = MemoryComputer::default();
/// computer.files.put_folder("/work/rates");
/// let (_store, model) = records_alone(Path::new("/work/rates"), &computer)?;
/// let found = codebase(&model)?;
/// assert!(!found.declared);
/// // With no records, the title is the name of the folder.
/// assert_eq!(found.title, "rates");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn records_alone(
    root: &Path,
    computer: &dyn Computer,
) -> Result<(GraphStore, DomainModel), Error> {
    let inputs = Inputs {
        atlas: None,
        editable: false,
        repository: Some(root.to_owned()),
    };
    let store = build(&inputs, computer.revisions(), computer)?;
    let model = store.domain()?;
    Ok((store, model))
}

/// The codebase a model was read from.
///
/// ```
/// use alloy_graph::DomainModel;
/// use alloy_workbench::session::codebase;
///
/// fn heading(model: &DomainModel) -> Result<String, alloy_workbench::Error> {
///     Ok(format!("How intents stand in {}", codebase(model)?.title))
/// }
///
/// // A model of a catalogue alone has no codebase. The error says how to open one.
/// let error = heading(&DomainModel::default()).unwrap_err();
/// assert_eq!(
///     error.to_string(),
///     "no codebase is open. Start again with --repo DIR to open one"
/// );
/// ```
pub fn codebase(model: &DomainModel) -> Result<&CodebaseView, Error> {
    model.codebase().ok_or(Error::NoCodebase)
}

/// Say which files a change touches, and write them when asked.
///
/// Use it with a store that has no [`Session`], such as that of [`records_alone`].
/// A draft with no change in it writes nothing, and is not an error.
///
/// ```
/// use alloy_graph::domain::commands::Command;
/// use alloy_workbench::{Edit, computer::MemoryComputer, session::{records_alone, save}};
/// use std::path::Path;
///
/// let computer = MemoryComputer::default();
/// computer.files.put_folder("/work/rates");
/// let (mut store, model) = records_alone(Path::new("/work/rates"), &computer)?;
/// let mut edit = Edit::new(&model);
/// edit.make(&Command::DescribeCodebase {
///     title: "Rate card".into(),
///     description: "Works out what a shipment costs.".into(),
/// })?;
/// let written = save(&mut store, &edit.draft, true)?;
/// assert_eq!(written.codebase, [".intent/codebase.ttl"]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn save(store: &mut GraphStore, draft: &Draft, apply: bool) -> Result<Written, Error> {
    if draft.is_empty() {
        return Ok(Written::default());
    }
    Ok(if apply {
        store.commit(draft)?
    } else {
        store.would_write(draft)?
    })
}

/// A change put together from several commands, each of which sees what the
/// ones before it did.
pub struct Edit {
    base: DomainModel,
    /// The model with the change made.
    pub model: DomainModel,
    /// The change.
    pub draft: Draft,
}

impl Edit {
    /// No change yet.
    ///
    /// The model that is given stays as it is. The edit has a copy to change.
    ///
    /// ```
    /// use alloy_graph::DomainModel;
    /// use alloy_workbench::Edit;
    ///
    /// // A front end gives the model of its session.
    /// let edit = Edit::new(&DomainModel::default());
    /// assert!(edit.draft.is_empty());
    /// ```
    pub fn new(model: &DomainModel) -> Self {
        Self {
            base: model.clone(),
            model: model.clone(),
            draft: Draft::default(),
        }
    }

    /// Add one command. Returns the resource it creates, or the codebase's own
    /// intent that it is about, when there is one.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, domain::{ClaimKind, commands::Command, shared::NewClaim}};
    /// use alloy_workbench::Edit;
    ///
    /// let mut edit = Edit::new(&DomainModel::default());
    /// let created = edit.make(&Command::CreateClaim(Box::new(NewClaim {
    ///     key: "testing/slow-tests".into(),
    ///     kind: ClaimKind::Threat,
    ///     text: "Tests are slow.".into(),
    ///     case_of: vec![],
    ///     cases: vec![],
    /// })))?;
    /// let claim = created.expect("this command creates a claim");
    ///
    /// // The next command can be about what the one before it created.
    /// let reword = |text: &str| Command::SetClaimText {
    ///     claim: claim.clone(),
    ///     text: text.into(),
    /// };
    /// edit.make(&reword("People stop running slow tests."))?;
    /// assert_eq!(edit.model.claim_text(&claim), "People stop running slow tests.");
    ///
    /// // A command that is refused changes nothing. What was made before it stays.
    /// assert!(edit.make(&reword("")).is_err());
    /// assert_eq!(edit.model.claim_text(&claim), "People stop running slow tests.");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn make(&mut self, command: &Command) -> Result<Option<NamedNode>, Error> {
        let resource = commands::stage(command, &self.model, &RandomIds, &mut self.draft)?;
        self.model = self.base.with_draft(&self.draft);
        Ok(resource)
    }
}
