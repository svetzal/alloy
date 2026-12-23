//! A codebase and a catalogue, read together.
use crate::{
    Common, Places,
    catalogue::{Catalogue, State, user_cache},
    common::{Folder, Folders},
};
use alloy_graph::{
    DomainModel, Draft, Environment, GraphStore, Inputs, Written,
    domain::{
        CodebaseView,
        commands::{self, Command},
    },
    ecosystems::{self, Project},
    env::{RandomIds, SystemClock},
    model::NamedNode,
};
use anyhow::{Context, Result, anyhow, bail};
use std::path::{Path, PathBuf};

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
    pub session: Result<Session>,
}

impl Reading {
    /// Read the catalogue's files as they are on disk. `no_repo` leaves the
    /// codebase out.
    pub fn of_working_files(places: &Places, no_repo: bool) -> Self {
        let session = Session::open_working_files(places, no_repo);
        Self {
            folders: match &session {
                Ok(session) => session.folders(),
                Err(_) => places.tried(no_repo),
            },
            session,
        }
    }
}

impl Session {
    fn open_working_files(places: &Places, no_repo: bool) -> Result<Self> {
        let root = if no_repo {
            None
        } else {
            places.codebase_with_records()?
        };
        let catalogue = Catalogue::open(places.checkout()?, &State::WorkingFiles, user_cache)?;
        Self::read(root, catalogue)
    }

    /// The folders that were read.
    fn folders(&self) -> Folders {
        Folders {
            catalogue: Some(Folder::at(self.catalogue.checkout())),
            codebase: self.root.as_deref().map(Folder::at),
        }
    }

    /// Read the codebase and the catalogue a command names.
    pub fn open(common: &Common) -> Result<Self> {
        let root = common.places.codebase()?;
        let checkout = common.places.checkout()?;
        let state = if common.working_files {
            State::WorkingFiles
        } else {
            State::Commit(common.catalogue_revision.clone().unwrap_or_else(|| "HEAD".into()))
        };
        let catalogue = Catalogue::open(checkout, &state, user_cache)?;
        Self::read(Some(root), catalogue)
    }

    /// Read both again, as they are now.
    pub fn again(&self) -> Result<Self> {
        Self::read(self.root.clone(), self.catalogue.clone())
    }

    /// Read a catalogue, with the codebase at a root or on its own.
    pub(crate) fn read(root: Option<PathBuf>, catalogue: Catalogue) -> Result<Self> {
        if !catalogue.folder.join("intents").is_dir() {
            bail!("the catalogue has no intents folder, so it is not a catalogue of intents");
        }
        let store = build(root.as_deref(), &catalogue)?;
        if store.report().records == 0 {
            bail!("the catalogue has no intent that can be read");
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
    pub fn root(&self) -> Result<&Path> {
        self.root.as_deref().ok_or_else(|| anyhow!(NO_CODEBASE))
    }

    /// The codebase.
    pub fn codebase(&self) -> Result<&CodebaseView> {
        codebase(&self.model)
    }

    /// Refuse to record anything about a codebase that is not described yet.
    pub fn needs_records(&self) -> Result<()> {
        if self.codebase()?.declared {
            return Ok(());
        }
        bail!("{NO_RECORDS}")
    }

    /// The projects of the codebase: the one its settings describe, or those the
    /// catalogue recognizes.
    pub fn projects(&self) -> Result<Vec<Project>> {
        Ok(ecosystems::of_codebase(&self.catalogue.folder, self.root()?, &self.model)?)
    }

    /// Things to tell the person about what was read.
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
    pub fn store(&self) -> &GraphStore {
        &self.store
    }

    /// Say which files a change touches, and write them when asked. A change
    /// to the catalogue goes to the files of its checkout, so it needs a
    /// catalogue that was opened as its working files.
    pub fn save(&mut self, draft: &Draft, apply: bool) -> Result<Written> {
        save(&mut self.store, draft, apply)
    }
}

/// What to do when a codebase has no records.
pub const NO_RECORDS: &str = "this codebase has no records yet. Describe it first, such as: assay init --name \"Rate card\" --description \"Works out what a shipment costs.\" --apply";

const NO_CODEBASE: &str = "no codebase is open";

/// Read a catalogue, with a codebase when there is one.
fn build(root: Option<&Path>, catalogue: &Catalogue) -> Result<GraphStore> {
    let store = GraphStore::build(
        &Inputs {
            atlas: catalogue.folder.clone(),
            editable: catalogue.is_working_files(),
            repository: root.map(Path::to_owned),
        },
        Environment {
            clock: Box::new(SystemClock),
            revisions: catalogue.revisions(),
        },
    )?;
    if let Some(failure) = store.report().repository_failures.first() {
        bail!(
            "the record {} cannot be read: {}. Take it back from git, or correct it",
            failure.path,
            failure.message
        );
    }
    Ok(store)
}

/// Read the records of a codebase and nothing else.
pub fn records_alone(root: &Path) -> Result<(GraphStore, DomainModel)> {
    let nothing = tempfile::tempdir().context("a temporary folder cannot be made")?;
    std::fs::create_dir(nothing.path().join("intents"))
        .context("a temporary folder cannot be made")?;
    let catalogue = Catalogue::open(nothing.path(), &State::WorkingFiles, user_cache)?;
    let store = build(Some(root), &catalogue)?;
    let model = store.domain()?;
    Ok((store, model))
}

/// The codebase a model was read from.
pub fn codebase(model: &DomainModel) -> Result<&CodebaseView> {
    model.codebase().ok_or_else(|| anyhow!(NO_CODEBASE))
}

/// Say which files a change touches, and write them when asked.
pub fn save(store: &mut GraphStore, draft: &Draft, apply: bool) -> Result<Written> {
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
    pub fn new(model: &DomainModel) -> Self {
        Self {
            base: model.clone(),
            model: model.clone(),
            draft: Draft::default(),
        }
    }

    /// Add one command. Returns the resource it creates, or the codebase's own
    /// intent that it is about, when there is one.
    pub fn make(&mut self, command: &Command) -> Result<Option<NamedNode>> {
        let resource = commands::stage(command, &self.model, &RandomIds, &mut self.draft)?;
        self.model = self.base.with_draft(&self.draft);
        Ok(resource)
    }
}
