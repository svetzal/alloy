//! The store: a derived, in-memory view built from the ontology, the atlas
//! projection and the open repository's own records.
//!
//! Nothing here is the source of truth. Dropping the store and building it
//! again from the same inputs gives the same quads.
use crate::{
    catalogue::Texts,
    catalogue_files::{self, Change, Changes},
    domain::{
        self, DomainModel, T,
        resolve::{self, Candidate, Resolution, Tree},
    },
    edit::Draft,
    env::Environment,
    error::Error,
    files,
    projection::{self, AtlasProjection, CatalogueFile, ParseFailure},
    record_homes::RecordHomes,
    repository::{self, RecordFile},
    revision::{self, Revision, Scope},
    statement::Statement,
    vocab::{self, Kind},
};
use chrono::SecondsFormat;
use oxigraph::{
    io::{RdfFormat, RdfParser, RdfSerializer},
    model::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term, Triple},
    sparql::{QueryResults, SparqlEvaluator},
    store::Store,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

const KNOWLEDGE_TTL: &str = include_str!("../ontology/knowledge.ttl");
const INTENT_TTL: &str = include_str!("../ontology/intent.ttl");
const OBSERVATION_TTL: &str = include_str!("../ontology/observation.ttl");

/// Where the store reads its inputs.
#[derive(Debug, Clone)]
pub struct Inputs {
    /// Root of the atlas checkout. Records are under `intents/`, the claims
    /// with a file of their own under `claims/`, and the language packs under
    /// `packs/`. `None` reads the open repository's own records alone.
    pub atlas: Option<PathBuf>,
    /// True when `atlas` holds the files that people edit, so that an edit to
    /// the catalogue is written to them. A copy of what a commit holds is only
    /// read.
    pub editable: bool,
    /// Root of the repository whose own records are open, when one is. Its
    /// records are the Turtle files under `.intent/`.
    pub repository: Option<PathBuf>,
}

/// What happened while the store was built.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildReport {
    /// Atlas records projected.
    pub records: usize,
    /// Claim files projected.
    pub claims: usize,
    /// Language packs projected.
    pub packs: usize,
    /// Files of the atlas that could not be read.
    pub parse_failures: Vec<ParseFailure>,
    /// Parts of records and claim files that were skipped.
    pub warnings: Vec<String>,
    /// Parts of language packs that were skipped, such as a check of an intent
    /// that is not there. People are told, because a check that is left out
    /// looks like one that the catalogue does not have.
    pub pack_warnings: Vec<String>,
    /// The folder name of the open repository, when one is open.
    pub repository: Option<String>,
    /// Record files of the open repository that could not be read.
    pub repository_failures: Vec<ParseFailure>,
}

/// The result of a SPARQL query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryOutcome {
    /// Rows of a SELECT. A cell is `None` when the variable is unbound.
    Solutions {
        /// Variable names in column order.
        variables: Vec<String>,
        /// One vector of cells per row.
        rows: Vec<Vec<Option<Term>>>,
    },
    /// The answer of an ASK.
    Boolean(bool),
    /// The triples of a CONSTRUCT or DESCRIBE.
    Graph(Vec<Triple>),
}

/// Output formats of [`GraphStore::export`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// TriG, with the common prefixes declared.
    TriG,
    /// N-Quads.
    NQuads,
}

/// The files of a save, by the repository they are in. Each is relative to the
/// root of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Written {
    /// The records and the claim files of the catalogue.
    pub catalogue: Vec<String>,
    /// The records of the open codebase.
    pub codebase: Vec<String>,
}

/// The open repository: where it is and which record files it has.
struct OpenRepository {
    root: PathBuf,
    name: String,
    revision: Option<Revision>,
    fingerprint: Option<String>,
    files: Vec<RecordFile>,
}

/// The edits of a draft, by what holds what they are about.
#[derive(Default)]
struct Homes {
    catalogue: Changes,
    codebase_adds: Vec<Statement>,
    codebase_removes: Vec<Statement>,
}

/// A file to write, and how it is named to a person.
struct FileToWrite {
    shown: String,
    path: PathBuf,
    /// `None` when the file is to be removed.
    text: Option<String>,
}

/// Everything that a save does, worked out before anything is written.
struct SavePlan {
    catalogue: Vec<FileToWrite>,
    codebase: Option<RecordPlan>,
}

/// What edits do to the open repository's record files.
#[derive(Default)]
struct RecordPlan {
    /// Statements taken out of a record graph.
    lost: Vec<Quad>,
    /// Statements put into one.
    gained: Vec<Quad>,
    /// Record files that do not exist yet.
    new_files: Vec<RecordFile>,
    /// Every file an edit touches, with the text it comes to.
    files: Vec<PlannedFile>,
}

/// A record file that an edit touches.
struct PlannedFile {
    stem: String,
    file: FileToWrite,
    /// False when the file on disk holds this text already.
    changes: bool,
}

fn changed_on_disk(file: &str) -> String {
    format!(
        "{file} changed on disk since it was read, so nothing was written. Read it again, then make the change again."
    )
}

impl SavePlan {
    /// The files that change.
    fn files(&self) -> Written {
        Written {
            catalogue: self.catalogue.iter().map(|file| file.shown.clone()).collect(),
            codebase: self.codebase.iter().flat_map(RecordPlan::changed).collect(),
        }
    }
}

impl RecordPlan {
    fn changed(&self) -> Vec<String> {
        let changed = self.files.iter().filter(|planned| planned.changes);
        changed.map(|planned| planned.file.shown.clone()).collect()
    }
}

/// The derived store, and where its files are.
///
/// In the examples, `example()` opens a catalogue with one intent, and a codebase
/// called "rates" that has no records.
pub struct GraphStore {
    store: Store,
    inputs: Inputs,
    env: Arc<Environment>,
    texts: Texts,
    record_homes: RecordHomes,
    report: BuildReport,
    atlas_revision: Option<Revision>,
    atlas_fingerprint: Option<String>,
    atlas_checks: Option<String>,
    checks_at: BTreeMap<String, String>,
    resolutions: Vec<Resolution>,
    repository: Option<OpenRepository>,
}

/// The files of a repository that are its code: everything but its records.
const CODE: Scope<'static> = Scope::Without(repository::FOLDER);

/// The files of the atlas that are its check code: the validators, and the
/// packs that say which of them check a general intent in a language. A
/// fingerprint of the atlas covers these and nothing else, so a commit that
/// changes only other files still matches what was checked. What is written
/// about the checks and the samples they are tried on do not count. The intent
/// records are not here, nor are those in a pack: what an intent asked when it was checked is kept on
/// the observation, one intent at a time, so that a change to one intent says
/// nothing about a check of another.
const CHECKED: Scope<'static> = Scope::OnlyCode {
    under: &["checks", "packs"],
    except: &["packs/*/intents"],
};

/// The fingerprint of a checkout as it is on disk, taken only when it is on
/// the next commit after the one it names.
fn pending_fingerprint(
    env: &Environment,
    tree: &Path,
    stands: Option<&Revision>,
    scope: Scope<'_>,
) -> Option<String> {
    stands
        .filter(|revision| !revision.is_clean())
        .and_then(|_| env.revisions.working_tree(tree))
        .map(|entries| revision::fingerprint(&entries, scope))
}

/// The fingerprint of the files in scope where a checkout stands: those of
/// its commit when it is at one, and those on disk when it is on the next
/// commit after one.
fn standing_fingerprint(
    env: &Environment,
    tree: &Path,
    stands: &Revision,
    scope: Scope<'_>,
) -> Option<String> {
    let entries = if stands.is_clean() {
        env.revisions.committed_tree(tree, stands.commit())
    } else {
        env.revisions.working_tree(tree)
    }?;
    Some(revision::fingerprint(&entries, scope))
}

fn timestamp_literal(time: &chrono::DateTime<chrono::Utc>) -> Literal {
    Literal::new_typed_literal(
        time.to_rfc3339_opts(SecondsFormat::AutoSi, true),
        vocab::xsd("dateTime"),
    )
}

fn text(value: &str) -> Literal {
    Literal::new_simple_literal(value)
}

impl GraphStore {
    /// Build the store: ontology, then the atlas projection, then the open
    /// repository's records.
    ///
    /// A program reads the files on disk, and asks git where they stand:
    ///
    /// ```no_run
    /// use alloy_graph::{
    ///     Environment, GraphStore, Inputs, env::SystemClock, files::DiskFiles, git::GitRevision,
    /// };
    ///
    /// let store = GraphStore::build(
    ///     &Inputs {
    ///         atlas: Some("catalogue".into()),
    ///         // These are the files that people edit, so a save may write to them.
    ///         editable: true,
    ///         repository: Some("rates".into()),
    ///     },
    ///     Environment {
    ///         clock: Box::new(SystemClock),
    ///         revisions: Box::new(GitRevision),
    ///         files: Box::new(DiskFiles),
    ///     },
    /// )?;
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    ///
    /// A test gives it files in memory, with a clock and a history of its own:
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let files = MemoryFiles::new([
    ///     ("/catalogue/intents/team/small-modules.toml", "title = \"Keep modules small\""),
    ///     ("/catalogue/intents/team/broken.toml", "title = "),
    /// ]);
    /// let store = GraphStore::build(
    ///     &Inputs {
    ///         atlas: Some("/catalogue".into()),
    ///         editable: false,
    ///         repository: None,
    ///     },
    ///     Environment {
    ///         clock: Box::new(Stopped),
    ///         revisions: Box::new(NoHistory),
    ///         files: Box::new(files),
    ///     },
    /// )?;
    /// assert_eq!(store.report().records, 1);
    /// // A file that cannot be read does not stop the build. The report names it.
    /// assert_eq!(store.report().parse_failures[0].path, "intents/team/broken.toml");
    /// # Ok(())
    /// # }
    /// ```
    pub fn build(inputs: &Inputs, env: Environment) -> Result<Self, Error> {
        Self::read(inputs, Arc::new(env))
    }

    fn read(inputs: &Inputs, env: Arc<Environment>) -> Result<Self, Error> {
        let store = Store::new().map_err(Error::store)?;
        for (name, body) in [
            ("knowledge", KNOWLEDGE_TTL),
            ("intent", INTENT_TTL),
            ("observation", OBSERVATION_TTL),
        ] {
            let turtle = format!("{}{body}", vocab::ontology_prefix_header());
            let parser = RdfParser::from_format(RdfFormat::Turtle)
                .without_named_graphs()
                .with_default_graph(vocab::ontology_graph());
            store.load_from_slice(parser, &turtle).map_err(|e| Error::Ontology {
                name: name.into(),
                message: e.to_string(),
            })?;
        }

        let atlas = inputs.atlas.as_deref();
        let projection = match atlas {
            Some(atlas) => projection::project_atlas(&*env.files, atlas)?,
            None => AtlasProjection::default(),
        };
        let provenance = GraphName::from(vocab::provenance_graph());
        let activity = vocab::import_activity();
        let rdf_type = vocab::rdf("type");
        let mut quads = projection.quads;
        let mut record = |subject: &NamedNode, predicate: NamedNode, object: Term| {
            quads.push(Quad::new(subject.clone(), predicate, object, provenance.clone()));
        };
        record(&activity, rdf_type.clone(), vocab::prov("Activity").into());
        record(
            &activity,
            vocab::prov("startedAtTime"),
            timestamp_literal(&env.clock.now()).into(),
        );
        let atlas_revision = atlas.and_then(|atlas| env.revisions.revision(atlas, Scope::Whole));
        if let Some(revision) = &atlas_revision {
            record(
                &activity,
                vocab::revision_property(revision, false),
                text(revision.commit()).into(),
            );
        }
        let concepts = vocab::concepts_graph();
        record(&concepts, rdf_type.clone(), vocab::prov("Entity").into());
        record(&concepts, vocab::prov("wasGeneratedBy"), activity.into());

        let mut repository_failures = vec![];
        let mut repository = None;
        let mut loaded: Vec<Quad> = vec![];
        if let Some(root) = &inputs.repository {
            let records = repository::read(&*env.files, root)?;
            let reading = vocab::repository_activity();
            // The records are about the code. Editing them is not a change
            // to what they describe.
            let revision = env.revisions.revision(root, CODE);
            let fingerprint = pending_fingerprint(&env, root, revision.as_ref(), CODE);
            record(&reading, rdf_type.clone(), vocab::prov("Activity").into());
            record(
                &reading,
                vocab::prov("startedAtTime"),
                timestamp_literal(&env.clock.now()).into(),
            );
            if let Some(revision) = &revision {
                record(
                    &reading,
                    vocab::revision_property(revision, false),
                    text(revision.commit()).into(),
                );
            }
            for file in records.files.iter().filter(|file| file.readable) {
                let stands = env.revisions.revision(root, Scope::Only(&[&file.relative_path()]));
                loaded.extend(file_provenance(file, stands.as_ref()));
            }
            loaded.extend(records.quads);
            repository_failures = records.failures;
            let name = env
                .files
                .resolve(root)
                .unwrap_or_else(|_| root.clone())
                .file_name()
                .map_or_else(|| "repository".into(), |name| name.to_string_lossy().into_owned());
            repository = Some(OpenRepository {
                root: root.clone(),
                name,
                revision,
                fingerprint,
                files: records.files,
            });
        }
        quads.extend(loaded);
        store.extend(quads).map_err(Error::store)?;

        let atlas_checks = atlas
            .zip(atlas_revision.as_ref())
            .and_then(|(atlas, stands)| standing_fingerprint(&env, atlas, stands, CHECKED));
        let atlas_fingerprint = atlas_checks
            .clone()
            .filter(|_| atlas_revision.as_ref().is_some_and(|stands| !stands.is_clean()));
        let mut built = Self {
            store,
            inputs: inputs.clone(),
            env,
            texts: projection.texts,
            record_homes: projection.homes,
            report: BuildReport {
                records: projection.records,
                claims: projection.claims,
                packs: projection.packs,
                parse_failures: projection.failures,
                warnings: projection.warnings,
                pack_warnings: projection.pack_warnings,
                repository: repository.as_ref().map(|open| open.name.clone()),
                repository_failures,
            },
            atlas_revision,
            atlas_fingerprint,
            atlas_checks,
            checks_at: BTreeMap::new(),
            resolutions: vec![],
            repository,
        };
        built.settle()?;
        Ok(built)
    }

    /// Save a draft. An edit to what the shared catalogue says is written to
    /// its TOML files, and an edit to what the open repository says to its
    /// record files. Git is the history of both.
    ///
    /// Everything is worked out and checked first, so an edit that is refused
    /// writes nothing. When a file cannot be written, the error says which
    /// were.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// use alloy_graph::{Draft, domain::commands::{Command, stage}, env::RandomIds};
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let mut store = example()?;
    /// let command = Command::DescribeCodebase {
    ///     title: "Rate card".into(),
    ///     description: "Works out what a shipment costs.".into(),
    /// };
    /// let mut draft = Draft::default();
    /// stage(&command, &store.domain()?, &RandomIds, &mut draft)?;
    ///
    /// let written = store.commit(&draft)?;
    /// assert_eq!(written.codebase, [".intent/codebase.ttl"]);
    /// // A model from before the save does not have the change, so take a new one.
    /// let model = store.domain()?;
    /// assert_eq!(model.codebase().map(|codebase| codebase.title.as_str()), Some("Rate card"));
    /// # Ok(())
    /// # }
    /// ```
    pub fn commit(&mut self, draft: &Draft) -> Result<Written, Error> {
        if draft.is_empty() {
            return Err(Error::NothingToSave);
        }
        let plan = self.plan(draft)?;
        let written = plan.files();
        self.write(&plan)?;
        if plan.catalogue.is_empty() {
            if let Some(records) = plan.codebase {
                self.take_in(records)?;
            }
            self.settle()?;
        } else {
            *self = Self::read(&self.inputs, self.env.clone())?;
        }
        Ok(written)
    }

    /// The files that committing a draft would change. Nothing is written. It
    /// fails where the commit would, such as on a file that could not be read.
    ///
    /// A draft with no edits, which a commit refuses, gives no files here.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// # use alloy_graph::{Draft, domain::commands::{Command, stage}, env::RandomIds};
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// # let store = example()?;
    /// # let command = Command::DescribeCodebase {
    /// #     title: "Rate card".into(),
    /// #     description: "Works out what a shipment costs.".into(),
    /// # };
    /// # let mut draft = Draft::default();
    /// # stage(&command, &store.domain()?, &RandomIds, &mut draft)?;
    /// let plan = store.would_write(&draft)?;
    /// assert_eq!(plan.codebase, [".intent/codebase.ttl"]);
    /// assert!(plan.catalogue.is_empty());
    /// // Nothing was written, so it would write the same again.
    /// assert_eq!(store.would_write(&draft)?, plan);
    /// # Ok(())
    /// # }
    /// ```
    pub fn would_write(&self, draft: &Draft) -> Result<Written, Error> {
        Ok(self.plan(draft)?.files())
    }

    /// Write the files of a plan, the catalogue first: a decision about a new
    /// intent is not worth much without the intent.
    fn write(&self, plan: &SavePlan) -> Result<(), Error> {
        let mut files: Vec<(String, &FileToWrite)> = plan
            .catalogue
            .iter()
            .map(|file| (format!("{} in the catalogue", file.shown), file))
            .collect();
        for file in plan.codebase.iter().flat_map(|records| &records.files) {
            if file.changes {
                files.push((format!("{} in the codebase", file.file.shown), &file.file));
            }
        }
        let names = |files: &[(String, &FileToWrite)]| {
            files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")
        };
        for (index, (name, file)) in files.iter().enumerate() {
            let done = match &file.text {
                Some(text) => self.env.files.replace(&file.path, text),
                None => self.env.files.remove(&file.path),
            };
            if let Err(why) = done {
                return Err(Error::Command(if index == 0 {
                    format!("{name} could not be written, so nothing was saved: {why}.")
                } else {
                    format!(
                        "{name} could not be written: {why}. Written: {}. Not written: {}. Read both again before you change anything else.",
                        names(&files[..index]),
                        names(&files[index..])
                    )
                }));
            }
        }
        Ok(())
    }

    /// The file that each graph of the catalogue comes from.
    fn files_by_graph(&self) -> HashMap<NamedNode, CatalogueFile> {
        self.texts.keys().map(|file| (file.graph(), file.clone())).collect()
    }

    /// Sort the edits of a draft by what holds the thing each is about.
    fn homes(&self, draft: &Draft) -> Result<Homes, Error> {
        catalogue_files::refuse_packs(draft)?;
        let files = self.files_by_graph();
        let ours: HashSet<NamedNode> = self.repository_graphs().into_iter().cloned().collect();
        let mut homes = Homes::default();
        // A statement is taken out of every place that makes it.
        for statement in draft.removes() {
            let held = self.store.quads_for_pattern(
                Some((&statement.subject).into()),
                Some((&statement.predicate).into()),
                Some((&statement.object).into()),
                None,
            );
            let mut in_codebase = false;
            for quad in held {
                let GraphName::NamedNode(graph) = quad.map_err(Error::store)?.graph_name else {
                    continue;
                };
                if let Some(file) = files.get(&graph) {
                    let change = homes.catalogue.files.entry(file.clone()).or_default();
                    change.removes.push(statement.clone());
                } else if ours.contains(&graph) {
                    in_codebase = true;
                } else {
                    return Err(catalogue_files::homeless(statement));
                }
            }
            if in_codebase {
                homes.codebase_removes.push(statement.clone());
            }
        }

        let of_codebase = self.of_codebase(draft);
        let new_keys = catalogue_files::new_keys(draft);
        let parts = catalogue_files::new_parts(draft);
        let replacements = catalogue_files::replacements(draft);
        let in_record = |subject: &NamedNode| -> Option<CatalogueFile> {
            self.store
                .quads_for_pattern(Some(subject.into()), None, None, None)
                .filter_map(Result::ok)
                .find_map(|quad| match &quad.graph_name {
                    // A claim file keeps the old words of the claim of an
                    // intent, and is not the home of that claim.
                    GraphName::NamedNode(graph) => files
                        .get(graph)
                        .filter(|file| matches!(file, CatalogueFile::Intent { .. }))
                        .cloned(),
                    _ => None,
                })
                .or_else(|| new_keys.get(subject).map(|key| self.record_homes.file(key)))
        };
        // The claim file that a statement belongs in: that of the claim it is
        // about, or the one that keeps the words it is about.
        let in_claim_file = |statement: &Statement| -> Option<CatalogueFile> {
            let kept = [&T.wording_at_merge, &T.reworded_as].contains(&&statement.predicate);
            let claim = if kept {
                replacements.get(&statement.subject)?
            } else {
                &statement.subject
            };
            vocab::shared_claim_key(claim).map(CatalogueFile::Claim)
        };
        let mut add = |file: CatalogueFile, statement: &Statement| {
            let change: &mut Change = homes.catalogue.files.entry(file).or_default();
            change.adds.push(statement.clone());
        };
        for statement in draft.adds() {
            let subject = &statement.subject;
            if of_codebase.contains(subject) {
                homes.codebase_adds.push(statement.clone());
            } else if let Some(file) = in_claim_file(statement).or_else(|| in_record(subject)) {
                add(file, statement);
            } else if let Some(file) = parts.get(subject).into_iter().flatten().find_map(&in_record)
            {
                add(file, statement);
            } else if self.record_graph_of(subject).is_some() {
                homes.codebase_adds.push(statement.clone());
            } else if matches!(vocab::split(subject), Some((Kind::Concept, _))) {
                homes.catalogue.concepts.push(statement.clone());
            } else {
                return Err(catalogue_files::homeless(statement));
            }
        }
        // An intent that goes from one claim file to another takes its old
        // words along. Where they are the same in both, the draft does not
        // say so.
        let left = draft.removes().iter().filter(|s| s.predicate == T.replaces);
        for statement in left {
            let Term::NamedNode(own) = &statement.object else {
                continue;
            };
            let [Some(old), Some(new)] = [Some(&statement.subject), replacements.get(own)]
                .map(|claim| vocab::shared_claim_key(claim?).map(CatalogueFile::Claim))
            else {
                continue;
            };
            for property in [&T.wording_at_merge, &T.reworded_as] {
                for quad in self.store.quads_for_pattern(
                    Some(own.into()),
                    Some(property.into()),
                    None,
                    Some(old.graph().as_ref().into()),
                ) {
                    let object = quad.map_err(Error::store)?.object;
                    let kept = Statement::new(own.clone(), property.clone(), object)?;
                    if !draft.removes().contains(&kept) {
                        let files = &mut homes.catalogue.files;
                        files.entry(old.clone()).or_default().removes.push(kept.clone());
                        files.entry(new.clone()).or_default().adds.push(kept);
                    }
                }
            }
        }
        Ok(homes)
    }

    /// The subjects in a draft that can only be the open codebase's: every
    /// codebase, observation, measure and finding, everything minted as local
    /// to a codebase, and an agent that one of those names.
    fn of_codebase(&self, draft: &Draft) -> HashSet<NamedNode> {
        let mut ours: HashSet<NamedNode> = draft
            .adds()
            .iter()
            .map(|statement| &statement.subject)
            .filter(|subject| {
                vocab::is_local(subject)
                    || vocab::split(subject).is_some_and(|(kind, _)| {
                        matches!(
                            kind,
                            Kind::Codebase | Kind::Observation | Kind::Measure | Kind::Finding
                        )
                    })
            })
            .cloned()
            .collect();
        let agents: Vec<NamedNode> = draft
            .adds()
            .iter()
            .filter(|statement| ours.contains(&statement.subject))
            .filter_map(|statement| match &statement.object {
                Term::NamedNode(node) => Some(node.clone()),
                _ => None,
            })
            .filter(|node| matches!(vocab::split(node), Some((Kind::Agent, _))))
            .collect();
        ours.extend(agents);
        ours
    }

    /// Work out everything that a save does. Nothing is written.
    fn plan(&self, draft: &Draft) -> Result<SavePlan, Error> {
        let homes = self.homes(draft)?;
        let Changes { files, concepts } = &homes.catalogue;
        let mut catalogue = vec![];
        let mut renamed = HashMap::new();
        if !(files.is_empty() && concepts.is_empty()) {
            let Some(atlas) = &self.inputs.atlas else {
                return Err(Error::Command(
                    "No catalogue is open, so there is nowhere to write this.".into(),
                ));
            };
            if !self.inputs.editable {
                return Err(Error::Command(
                    "The catalogue was read from a commit, which cannot be changed. Open its working files to edit it.".into(),
                ));
            }
            let plan =
                catalogue_files::plan(&*self.env.files, atlas, &self.texts, &homes.catalogue)?;
            catalogue = self.catalogue_files_to_write(atlas, plan.files)?;
            renamed = plan.renamed;
        }

        let (mut adds, removes) = (homes.codebase_adds, homes.codebase_removes);
        if !renamed.is_empty() {
            adds = self.with_final_names(draft, adds, &renamed)?;
        }
        let codebase = if adds.is_empty() && removes.is_empty() {
            None
        } else {
            Some(self.plan_records(adds, &removes)?)
        };
        Ok(SavePlan {
            catalogue,
            codebase,
        })
    }

    /// Where each planned file of the catalogue goes. A file that holds something
    /// else than what was read is refused.
    fn catalogue_files_to_write(
        &self,
        atlas: &Path,
        planned: Vec<catalogue_files::Planned>,
    ) -> Result<Vec<FileToWrite>, Error> {
        let mut files = vec![];
        for planned in planned {
            let shown = planned.file.path();
            let path = catalogue_files::path_of(&*self.env.files, atlas, &planned.file)?;
            let on_disk = files::text_if_there(&*self.env.files, &path)
                .map_err(|error| Error::io(&path, error))?;
            let read = self.texts.get(&planned.file).and_then(|text| text.as_ref().ok());
            if on_disk.as_ref() != read {
                return Err(Error::Command(if read.is_none() {
                    format!(
                        "{shown} is there already, so nothing was written. Read the catalogue again, or choose another name for the file."
                    )
                } else {
                    changed_on_disk(&shown)
                }));
            }
            files.push(FileToWrite {
                shown,
                path,
                text: planned.text,
            });
        }
        Ok(files)
    }

    /// Edits to the codebase's records with the names that evidence has once
    /// the catalogue's files are written. What an observation keeps about what
    /// its intent asks covers those names too.
    fn with_final_names(
        &self,
        draft: &Draft,
        adds: Vec<Statement>,
        names: &HashMap<NamedNode, NamedNode>,
    ) -> Result<Vec<Statement>, Error> {
        let shown = self.domain()?.with_draft(draft);
        let after = shown.renamed(names);
        let asked = |statement: &Statement| {
            if statement.predicate != T.intent_fingerprint {
                return None;
            }
            let intent = adds.iter().find_map(|s| match &s.object {
                Term::NamedNode(of) if s.subject == statement.subject && s.predicate == T.of => {
                    Some(of)
                }
                _ => None,
            })?;
            let now = shown.intent_fingerprint(intent)?;
            if statement.object != Term::from(text(&now)) {
                return None;
            }
            after.intent_fingerprint(intent)
        };
        Ok(adds
            .iter()
            .map(|statement| {
                let mut renamed = catalogue_files::renamed(statement.clone(), names);
                if let Some(asked) = asked(statement) {
                    renamed.object = text(&asked).into();
                }
                renamed
            })
            .collect())
    }

    /// The graphs of the open repository's record files that could be read.
    fn repository_graphs(&self) -> Vec<&NamedNode> {
        self.repository
            .iter()
            .flat_map(|open| open.files.iter().filter(|file| file.readable).map(|file| &file.graph))
            .collect()
    }

    /// The record file graph that already holds statements about a subject.
    fn record_graph_of(&self, subject: &NamedNode) -> Option<NamedNode> {
        self.repository_graphs()
            .into_iter()
            .find(|graph| {
                self.store
                    .quads_for_pattern(Some(subject.into()), None, None, Some((*graph).into()))
                    .next()
                    .is_some()
            })
            .cloned()
    }

    /// The codebase the open repository's records describe: the one they
    /// declare, or one named after the folder when they declare none.
    fn codebase(&self) -> Option<(NamedNode, bool)> {
        let open = self.repository.as_ref()?;
        let class = vocab::i("Codebase");
        let mut declared: Vec<NamedNode> = self
            .repository_graphs()
            .into_iter()
            .flat_map(|graph| {
                self.store.quads_for_pattern(
                    None,
                    Some(vocab::rdf("type").as_ref()),
                    Some(class.as_ref().into()),
                    Some(graph.into()),
                )
            })
            .filter_map(Result::ok)
            .filter_map(|quad| match quad.subject {
                NamedOrBlankNode::NamedNode(subject) => Some(subject),
                NamedOrBlankNode::BlankNode(_) => None,
            })
            .collect();
        declared.sort();
        Some(match declared.into_iter().next() {
            Some(codebase) => (codebase, true),
            None => (vocab::instance(Kind::Codebase, &[&open.name]), false),
        })
    }

    /// Work out what edits do to the repository's record files. A statement
    /// about a resource goes to the file that already describes the resource,
    /// or to the file for its kind. Every file is rendered and checked here,
    /// so nothing is replaced when one of them cannot be, or when one of them
    /// holds something else than what was read.
    fn plan_records(
        &self,
        mut adds: Vec<Statement>,
        removes: &[Statement],
    ) -> Result<RecordPlan, Error> {
        // The first write also records the codebase itself.
        if let Some((codebase, false)) = self.codebase()
            && let Some(open) = &self.repository
        {
            let title = vocab::dcterms("title");
            let named = adds.iter().any(|s| s.subject == codebase && s.predicate == title);
            let class = Statement::new(codebase.clone(), vocab::rdf("type"), vocab::i("Codebase"))?;
            if !adds.contains(&class) {
                adds.push(class);
            }
            if !named {
                adds.push(Statement::new(codebase, title, text(&open.name))?);
            }
        }
        let graphs: Vec<NamedNode> = self.repository_graphs().into_iter().cloned().collect();
        let Some(open) = &self.repository else {
            return Err(Error::Command(
                "No repository is open, so there is nowhere to write this.".into(),
            ));
        };

        // What each touched graph loses and gains.
        let mut lost: Vec<Quad> = vec![];
        let mut gained: Vec<Quad> = vec![];
        let mut touched: BTreeSet<NamedNode> = BTreeSet::new();
        for statement in removes {
            for graph in &graphs {
                let quad = Quad::new(
                    statement.subject.clone(),
                    statement.predicate.clone(),
                    statement.object.clone(),
                    graph.clone(),
                );
                if self.store.contains(&quad).map_err(Error::store)? {
                    touched.insert(graph.clone());
                    lost.push(quad);
                }
            }
        }
        let mut new_files: Vec<RecordFile> = vec![];
        let mut homes: HashMap<NamedNode, NamedNode> = HashMap::new();
        for statement in adds {
            let graph = match homes.get(&statement.subject) {
                Some(graph) => graph.clone(),
                None => {
                    let held = graphs.iter().find(|graph| {
                        self.store
                            .quads_for_pattern(
                                Some((&statement.subject).into()),
                                None,
                                None,
                                Some((*graph).into()),
                            )
                            .next()
                            .is_some()
                    });
                    let graph = match held {
                        Some(graph) => graph.clone(),
                        None => {
                            let stem = repository::home_file(&statement.subject);
                            let known =
                                open.files.iter().chain(&new_files).find(|f| f.stem == stem);
                            match known {
                                Some(file) => file.graph.clone(),
                                None => {
                                    let file = RecordFile::new(stem);
                                    let graph = file.graph.clone();
                                    new_files.push(file);
                                    graph
                                }
                            }
                        }
                    };
                    homes.insert(statement.subject.clone(), graph.clone());
                    graph
                }
            };
            touched.insert(graph.clone());
            gained.push(Quad::new(statement.subject, statement.predicate, statement.object, graph));
        }

        let mut files: Vec<PlannedFile> = vec![];
        for graph in &touched {
            let Some(file) = open.files.iter().chain(&new_files).find(|file| file.graph == *graph)
            else {
                continue;
            };
            if !file.readable {
                return Err(Error::Command(format!(
                    "{} could not be read, so it will not be overwritten. Restore it from git first.",
                    file.relative_path()
                )));
            }
            let mut quads: Vec<Quad> = self
                .store
                .quads_for_pattern(None, None, None, Some(graph.into()))
                .collect::<Result<_, _>>()
                .map_err(Error::store)?;
            quads.retain(|quad| !lost.contains(quad));
            for quad in gained.iter().filter(|quad| repository::in_graph(quad, graph)) {
                if !quads.contains(quad) {
                    quads.push(quad.clone());
                }
            }
            let text = repository::render_checked(file, &quads)?;
            // A file that would come out the same is left alone.
            let path = repository::path_of(&*self.env.files, &open.root, &file.stem)?;
            let on_disk = files::text_if_there(&*self.env.files, &path)
                .map_err(|error| Error::io(&path, error))?;
            let changes = on_disk.as_deref() != Some(text.as_str());
            if changes && on_disk != file.text {
                return Err(Error::Command(changed_on_disk(&file.relative_path())));
            }
            files.push(PlannedFile {
                stem: file.stem.clone(),
                file: FileToWrite {
                    shown: file.relative_path(),
                    path,
                    text: Some(text),
                },
                changes,
            });
        }
        Ok(RecordPlan {
            lost,
            gained,
            new_files,
            files,
        })
    }

    /// Bring the store in line with record files that were written.
    fn take_in(&mut self, plan: RecordPlan) -> Result<(), Error> {
        let RecordPlan {
            lost,
            gained,
            new_files,
            files,
        } = plan;
        let Some(open) = &mut self.repository else {
            return Ok(());
        };
        open.files.extend(new_files.iter().cloned());
        open.files.sort_by(|a, b| a.stem.cmp(&b.stem));
        for planned in files {
            if let Some(file) = open.files.iter_mut().find(|file| file.stem == planned.stem) {
                file.text = planned.file.text;
            }
        }

        let mut transaction = self.store.start_transaction().map_err(Error::store)?;
        for quad in &lost {
            transaction.remove(quad);
        }
        for quad in &gained {
            transaction.insert(quad);
        }
        for file in &new_files {
            let stands =
                self.env.revisions.revision(&open.root, Scope::Only(&[&file.relative_path()]));
            transaction.extend(&file_provenance(file, stands.as_ref()));
        }
        transaction.commit().map_err(Error::store)
    }

    /// Read from the histories what the read model cannot work out from the
    /// records alone: the check code of each atlas commit an observation
    /// names, and what became of each "next after" pointer. Done when the
    /// store is built and after each save.
    fn settle(&mut self) -> Result<(), Error> {
        let model = self.domain()?;
        self.checks_at = model
            .atlas_commits_checked()
            .into_iter()
            .filter_map(|commit| {
                let known = self.checks_at.remove(&commit);
                let checks = known.or_else(|| {
                    let atlas = self.inputs.atlas.as_deref()?;
                    let entries = self.env.revisions.committed_tree(atlas, &commit)?;
                    Some(revision::fingerprint(&entries, CHECKED))
                })?;
                Some((commit, checks))
            })
            .collect();
        self.resolutions = self.resolve(&model);
        Ok(())
    }

    /// What became of each "next after" pointer an observation carries. For
    /// each pointer with a fingerprint this reads the commits that follow
    /// the named one and compares the fingerprint of each with the one kept.
    fn resolve(&self, model: &DomainModel) -> Vec<Resolution> {
        let mut followers: HashMap<(Tree, String), Option<Vec<Candidate>>> = HashMap::new();
        let mut resolutions = vec![];
        for pointer in model.pending_pointers() {
            let candidates = match &pointer.fingerprint {
                // Without a fingerprint there is nothing to compare.
                None => None,
                Some(_) => followers
                    .entry((pointer.tree, pointer.next_after.clone()))
                    .or_insert_with(|| self.followers(pointer.tree, &pointer.next_after))
                    .clone(),
            };
            resolutions.push(Resolution {
                of: model.observed_title(&pointer.observation),
                verdict: resolve::verdict(pointer.fingerprint.as_deref(), candidates.as_deref()),
                observation: pointer.observation,
                tree: pointer.tree,
                next_after: pointer.next_after,
            });
        }
        resolutions
    }

    /// The commits that follow `commit` in a tree, each with the fingerprint
    /// of its files. `None` when the tree is not open.
    fn followers(&self, tree: Tree, commit: &str) -> Option<Vec<Candidate>> {
        let (root, scope) = match tree {
            Tree::Atlas => (self.inputs.atlas.as_ref()?, CHECKED),
            Tree::Codebase => (&self.repository.as_ref()?.root, CODE),
        };
        let gateway = &self.env.revisions;
        Some(
            gateway
                .children(root, commit)
                .into_iter()
                .filter_map(|child| {
                    let entries = gateway.committed_tree(root, &child)?;
                    Some(Candidate {
                        fingerprint: revision::fingerprint(&entries, scope),
                        commit: child,
                    })
                })
                .collect(),
        )
    }

    /// What became of each "next after" pointer, as of the last build or
    /// save.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let store = example()?;
    /// // No check was recorded on files that were not committed yet.
    /// assert!(store.resolutions().is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn resolutions(&self) -> &[Resolution] {
        &self.resolutions
    }

    /// The edits that turn every resolved pointer into an "at" pointer.
    /// Nothing is written until the draft is committed.
    ///
    /// The draft is empty when no pointer is resolved, and a commit refuses an empty
    /// draft.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let mut store = example()?;
    /// let draft = store.resolve_draft()?;
    /// if !draft.is_empty() {
    ///     store.commit(&draft)?;
    /// }
    /// assert!(store.resolve_draft()?.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn resolve_draft(&self) -> Result<Draft, Error> {
        Ok(resolve::draft(&self.domain()?, &self.resolutions))
    }

    /// What happened when the files were last read: in the build, or in the
    /// latest save that changed the catalogue.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let store = example()?;
    /// let report = store.report();
    /// assert_eq!((report.records, report.packs), (1, 0));
    /// // The records of the codebase are apart from the files of the catalogue.
    /// assert!(report.parse_failures.is_empty());
    /// assert!(report.repository_failures.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn report(&self) -> &BuildReport {
        &self.report
    }

    /// Run a SELECT, ASK, CONSTRUCT or DESCRIBE. Unless the query names its
    /// own dataset with FROM, its default graph is the union of all named
    /// graphs. The common prefixes are declared for the query.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// use alloy_graph::store::QueryOutcome;
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let store = example()?;
    /// let titles = "SELECT ?title WHERE { ?intent a i:Intent ; dcterms:title ?title }";
    /// let QueryOutcome::Solutions { variables, rows } = store.query(titles)? else {
    ///     unreachable!("a SELECT gives solutions");
    /// };
    /// assert_eq!(variables, ["title"]);
    /// assert_eq!(rows.len(), 1);
    /// // An ASK gives one answer, and no rows.
    /// let replaced = store.query("ASK { ?new i:supersedes ?old }")?;
    /// assert_eq!(replaced, QueryOutcome::Boolean(false));
    /// # Ok(())
    /// # }
    /// ```
    pub fn query(&self, sparql: &str) -> Result<QueryOutcome, Error> {
        let query_error = |e: &dyn std::fmt::Display| Error::Query(e.to_string());
        let mut evaluator = SparqlEvaluator::new();
        for (prefix, namespace) in vocab::PREFIXES {
            evaluator = evaluator.with_prefix(prefix, namespace).map_err(|e| query_error(&e))?;
        }
        let mut prepared = evaluator.parse_query(sparql).map_err(|e| query_error(&e))?;
        if prepared.dataset().is_default_dataset() {
            prepared.dataset_mut().set_default_graph_as_union();
        }
        match prepared.on_store(&self.store).execute().map_err(|e| query_error(&e))? {
            QueryResults::Boolean(answer) => Ok(QueryOutcome::Boolean(answer)),
            QueryResults::Graph(triples) => Ok(QueryOutcome::Graph(
                triples.collect::<Result<_, _>>().map_err(|e| query_error(&e))?,
            )),
            QueryResults::Solutions(solutions) => {
                let variables: Vec<String> = solutions
                    .variables()
                    .iter()
                    .map(|variable| variable.as_str().to_owned())
                    .collect();
                let mut rows = vec![];
                for solution in solutions {
                    rows.push(solution.map_err(|e| query_error(&e))?.values().to_vec());
                }
                Ok(QueryOutcome::Solutions { variables, rows })
            }
        }
    }

    /// Write every quad in the given format.
    ///
    /// That includes the ontology and the provenance records, which
    /// [`GraphStore::domain`] leaves out.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// use alloy_graph::store::ExportFormat;
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// // N-Quads has one statement to a line, in no fixed order. Sort the lines to
    /// // compare two stores.
    /// let lines = |store: &GraphStore| -> Result<Vec<String>, alloy_graph::Error> {
    ///     let mut out = vec![];
    ///     store.export(ExportFormat::NQuads, &mut out)?;
    ///     let mut lines: Vec<String> =
    ///         String::from_utf8_lossy(&out).lines().map(str::to_owned).collect();
    ///     lines.sort_unstable();
    ///     Ok(lines)
    /// };
    /// assert_eq!(lines(&example()?)?, lines(&example()?)?);
    /// # Ok(())
    /// # }
    /// ```
    pub fn export(&self, format: ExportFormat, writer: impl Write) -> Result<(), Error> {
        let serializer = match format {
            ExportFormat::NQuads => RdfSerializer::from_format(RdfFormat::NQuads),
            ExportFormat::TriG => {
                let mut serializer = RdfSerializer::from_format(RdfFormat::TriG);
                for (prefix, namespace) in vocab::PREFIXES {
                    serializer = serializer.with_prefix(prefix, namespace).map_err(Error::store)?;
                }
                serializer
            }
        };
        self.store.dump_to_writer(serializer, writer).map_err(Error::store)?;
        Ok(())
    }

    /// The domain read model: every statement outside the ontology and the
    /// provenance records, in one pass, with where each came from.
    ///
    /// Each call reads the whole store, so keep the model. It does not change when
    /// the store does.
    ///
    /// ```
    /// # include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/example.rs"));
    /// # fn main() -> Result<(), alloy_graph::Error> {
    /// let store = example()?;
    /// let model = store.domain()?;
    /// assert_eq!(model.intent_rows().len(), 1);
    /// // With no repository open, there is no codebase. One with no records has the name
    /// // of its folder.
    /// assert_eq!(model.codebase().map(|codebase| codebase.title.as_str()), Some("rates"));
    /// # Ok(())
    /// # }
    /// ```
    pub fn domain(&self) -> Result<DomainModel, Error> {
        let provenance = vocab::provenance_graph();
        let ontology = vocab::ontology_graph();
        let local: HashSet<NamedNode> = self.repository_graphs().into_iter().cloned().collect();
        let mut facts = domain::Facts::new();
        for quad in &self.store {
            let quad = quad.map_err(Error::store)?;
            let GraphName::NamedNode(graph) = quad.graph_name else {
                continue;
            };
            if graph == provenance || graph == ontology {
                continue;
            }
            let NamedOrBlankNode::NamedNode(subject) = quad.subject else {
                continue;
            };
            let origin = if local.contains(&graph) {
                domain::Origin::Local
            } else {
                domain::Origin::Imported
            };
            let list = facts.entry(subject).or_default();
            // A statement held by an import and by an edit counts as imported,
            // and one held by the repository and by an edit counts as local.
            match list
                .iter_mut()
                .find(|fact| fact.predicate == quad.predicate && fact.object == quad.object)
            {
                Some(fact) if origin == domain::Origin::Imported => fact.origin = origin,
                Some(fact)
                    if origin == domain::Origin::Local
                        && fact.origin != domain::Origin::Imported =>
                {
                    fact.origin = origin;
                }
                Some(_) => {}
                None => list.push(domain::Fact {
                    predicate: quad.predicate,
                    object: quad.object,
                    origin,
                }),
            }
        }
        let context = domain::Context {
            record_homes: self.record_homes.clone(),
            atlas_revision: self.atlas_revision.clone(),
            atlas_fingerprint: self.atlas_fingerprint.clone(),
            atlas_checks: self.atlas_checks.clone(),
            checks_at: self.checks_at.clone(),
            resolutions: self.resolutions.clone(),
            codebase: self.codebase().zip(self.repository.as_ref()).map(
                |((iri, declared), open)| domain::CodebaseContext {
                    iri,
                    declared,
                    name: open.name.clone(),
                    revision: open.revision.clone(),
                    fingerprint: open.fingerprint.clone(),
                    unreadable: open
                        .files
                        .iter()
                        .filter(|file| !file.readable)
                        .map(RecordFile::relative_path)
                        .collect(),
                },
            ),
        };
        Ok(DomainModel::from_facts(facts, domain::Facts::new(), Arc::new(context)))
    }
}

/// The provenance record of one repository record file.
fn file_provenance(file: &RecordFile, stands: Option<&Revision>) -> Vec<Quad> {
    let provenance = vocab::provenance_graph();
    let quad = |predicate: NamedNode, object: Term| {
        Quad::new(file.graph.clone(), predicate, object, provenance.clone())
    };
    let mut quads = vec![
        quad(vocab::rdf("type"), vocab::prov("Entity").into()),
        quad(vocab::i("sourcePath"), text(&file.relative_path()).into()),
        quad(vocab::prov("wasGeneratedBy"), vocab::repository_activity().into()),
    ];
    if let Some(revision) = stands {
        quads.push(quad(vocab::revision_property(revision, false), text(revision.commit()).into()));
    }
    quads
}
