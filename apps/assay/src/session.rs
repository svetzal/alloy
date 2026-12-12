//! A codebase and a catalogue, read together.
use crate::{
    catalogue::{Catalogue, State, user_cache},
    cli::Common,
    ecosystems::Ecosystems,
    settings::{self, Settings},
};
use alloy_graph::{
    DomainModel, Draft, Environment, GraphStore, Inputs,
    domain::{
        CodebaseView,
        commands::{self, Command},
    },
    env::{RandomIds, SystemClock},
    git,
};
use anyhow::{Context, Result, anyhow, bail};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// The root of the codebase a command is about.
pub fn codebase_root(common: &Common) -> Result<PathBuf> {
    if let Some(named) = &common.repo {
        let root = named
            .canonicalize()
            .with_context(|| format!("the folder {} cannot be read", named.display()))?;
        if !root.is_dir() {
            bail!("{} is not a folder", named.display());
        }
        return Ok(root);
    }
    let here = std::env::current_dir().context("the current folder cannot be read")?;
    let top = git::read(&here, &["rev-parse", "--show-toplevel"], b"")
        .and_then(|top| String::from_utf8(top).ok())
        .ok_or_else(|| {
            anyhow!("this folder is not in a git repository. Name the codebase with --repo DIR")
        })?;
    let top = top.trim_end_matches(['\n', '\r']);
    Path::new(top)
        .canonicalize()
        .with_context(|| format!("the folder {top} cannot be read"))
}

/// A codebase and its catalogue, read at one moment.
pub struct Session {
    /// The root of the codebase, in full.
    pub root: PathBuf,
    /// The catalogue.
    pub catalogue: Catalogue,
    store: GraphStore,
    /// What both say.
    pub model: DomainModel,
}

impl Session {
    /// Read the codebase and the catalogue a command names.
    pub fn open(common: &Common) -> Result<Self> {
        let root = codebase_root(common)?;
        let checkout = common.catalogue.as_ref().ok_or_else(|| {
            anyhow!(
                "no catalogue is named. Give a git checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one"
            )
        })?;
        let state = if common.working_files {
            State::WorkingFiles
        } else {
            State::Commit(common.catalogue_revision.clone().unwrap_or_else(|| "HEAD".into()))
        };
        let catalogue = Catalogue::open(checkout, &state, user_cache)?;
        Self::read(root, catalogue)
    }

    /// Read both again, as they are now.
    pub fn again(&self) -> Result<Self> {
        Self::read(self.root.clone(), self.catalogue.clone())
    }

    fn read(root: PathBuf, catalogue: Catalogue) -> Result<Self> {
        if !catalogue.folder.join("intents").is_dir() {
            bail!("the catalogue has no intents folder, so it is not a catalogue of intents");
        }
        let store = build(&root, &catalogue)?;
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

    /// The ecosystems of the codebase, and what the settings say.
    pub fn ecosystems(&self, settings: &Settings) -> Result<BTreeSet<String>> {
        let declared = Ecosystems::read(&self.catalogue.folder)?;
        if let Some(named) = &settings.ecosystems {
            let mut known: Vec<&str> = declared.names().collect();
            let checked: BTreeSet<String> = self
                .model
                .intent_rows()
                .iter()
                .filter_map(|row| self.model.intent(&row.iri))
                .flat_map(|intent| intent.evidence)
                .filter_map(|evidence| evidence.language)
                .collect();
            known.extend(checked.iter().map(String::as_str));
            known.sort_unstable();
            known.dedup();
            settings::known(named, &known)?;
            return Ok(declared.with_implied(named.clone()));
        }
        let found = declared.detect(&self.root)?;
        if found.is_empty() {
            bail!(
                "the catalogue does not recognize what this codebase is written in, so there is no telling which checks to run. Name it in {} at the root of the codebase, such as: ecosystems = [\"rust\"]",
                settings::FILE
            );
        }
        Ok(found)
    }

    /// Things to tell the person about what was read.
    pub fn notices(&self) -> Vec<String> {
        let mut notices: Vec<String> = self
            .store
            .report()
            .parse_failures
            .iter()
            .map(|failure| {
                format!("The catalogue record {} cannot be read: {}", failure.path, failure.message)
            })
            .collect();
        if self.catalogue.leaves_changes_out() {
            notices.push(
                "The catalogue has changes that are not committed. They were not used. Add --working-files to use them."
                    .into(),
            );
        }
        notices
    }

    /// The store both were read into.
    pub fn store(&self) -> &GraphStore {
        &self.store
    }

    /// Say which record files a change touches, and write them when asked.
    pub fn save(&mut self, draft: &Draft, apply: bool) -> Result<Vec<String>> {
        save(&mut self.store, draft, apply)
    }
}

/// What to do when a codebase has no records.
pub const NO_RECORDS: &str = "this codebase has no records yet. Describe it first, such as: assay init --name \"Rate card\" --description \"Works out what a shipment costs.\" --apply";

/// Read a codebase with a catalogue.
fn build(root: &Path, catalogue: &Catalogue) -> Result<GraphStore> {
    let store = GraphStore::build(
        &Inputs {
            atlas: catalogue.folder.clone(),
            journal: None,
            repository: Some(root.to_owned()),
        },
        Environment {
            clock: Box::new(SystemClock),
            ids: Box::new(RandomIds),
            revisions: catalogue.revisions(),
            agent: "assay".into(),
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
    let store = build(root, &catalogue)?;
    let model = store.domain()?;
    Ok((store, model))
}

/// The codebase a model was read from.
pub fn codebase(model: &DomainModel) -> Result<&CodebaseView> {
    model.codebase().ok_or_else(|| anyhow!("the codebase cannot be read"))
}

/// Say which record files a change touches, and write them when asked.
pub fn save(store: &mut GraphStore, draft: &Draft, apply: bool) -> Result<Vec<String>> {
    if draft.is_empty() {
        return Ok(vec![]);
    }
    Ok(if apply {
        store.commit(draft)?.written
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

    /// Add one command. Returns false when it changes nothing.
    pub fn make(&mut self, command: &Command) -> Result<bool> {
        let size = |draft: &Draft| (draft.adds().len(), draft.removes().len());
        let before = size(&self.draft);
        commands::stage(command, &self.model, &RandomIds, &mut self.draft)?;
        if size(&self.draft) == before {
            return Ok(false);
        }
        self.model = self.base.with_draft(&self.draft);
        Ok(true)
    }
}
