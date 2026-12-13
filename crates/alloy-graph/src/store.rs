//! The store: a derived, in-memory view built from the ontology, the atlas
//! projection, the open repository's own records and the journal.
//!
//! Nothing here is the source of truth. Dropping the store and building it
//! again from the same inputs gives the same quads.
use crate::{
    catalogue_files::{self, Change, Changes, Texts},
    disk,
    domain::{
        self, DomainModel, T,
        resolve::{self, Candidate, Resolution, Tree},
    },
    edit::Draft,
    env::Environment,
    error::Error,
    journal::{self, ChangeSet},
    projection::{self, ParseFailure},
    repository::{self, RecordFile},
    revision::{self, Revision, Scope},
    statement::Statement,
    vocab::{self, Kind},
};
use chrono::SecondsFormat;
use oxigraph::{
    io::{RdfFormat, RdfParser, RdfSerializer},
    model::{GraphName, GraphNameRef, Literal, NamedNode, NamedOrBlankNode, Quad, Term, Triple},
    sparql::{QueryResults, SparqlEvaluator},
    store::Store,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::Write,
    path::PathBuf,
    sync::Arc,
};
use uuid::Uuid;

const KNOWLEDGE_TTL: &str = include_str!("../ontology/knowledge.ttl");
const INTENT_TTL: &str = include_str!("../ontology/intent.ttl");
const OBSERVATION_TTL: &str = include_str!("../ontology/observation.ttl");

/// Where the store reads its inputs.
#[derive(Debug, Clone)]
pub struct Inputs {
    /// Root of the atlas checkout. Records are under `intents/`.
    pub atlas: PathBuf,
    /// True when `atlas` holds the files that people edit, so that an edit to
    /// the catalogue is written to them. A copy of what a commit holds is only
    /// read.
    pub editable: bool,
    /// The journal file. It need not exist yet. `None` when there is none to
    /// replay and edits that need one are refused.
    pub journal: Option<PathBuf>,
    /// Root of the repository whose own records are open, when one is. Its
    /// records are the Turtle files under `.intent/`.
    pub repository: Option<PathBuf>,
}

/// A remove that found nothing to delete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleRemove {
    /// The change set that asked for the remove.
    pub change_set: Uuid,
    /// The statement that was not present.
    pub statement: Statement,
}

/// What happened while the store was built.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildReport {
    /// Atlas records projected.
    pub records: usize,
    /// Atlas records that could not be read.
    pub parse_failures: Vec<ParseFailure>,
    /// Parts of records that were skipped.
    pub warnings: Vec<String>,
    /// Removes that found nothing to delete, at replay or at commit.
    pub stale_removes: Vec<StaleRemove>,
    /// The folder name of the open repository, when one is open.
    pub repository: Option<String>,
    /// Record files of the open repository that could not be read.
    pub repository_failures: Vec<ParseFailure>,
}

/// Counts for the `stats` command and the status bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stats {
    /// Number of resources of each class, keyed by compact class name.
    pub resources_by_class: BTreeMap<String, usize>,
    /// Number of statements, counted once per named graph that holds them.
    pub statements: usize,
    /// Number of named graphs.
    pub named_graphs: usize,
    /// Number of change sets in the journal.
    pub change_sets: usize,
    /// Number of removes that found nothing to delete.
    pub stale_removes: usize,
    /// Number of atlas records that could not be read.
    pub parse_failures: usize,
    /// Number of atlas records projected.
    pub records: usize,
    /// Number of record files read from the open repository.
    pub repository_files: usize,
    /// Number of record files of the open repository that could not be read.
    pub repository_failures: usize,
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

/// An IRI with the text to show for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labelled {
    /// The IRI.
    pub iri: NamedNode,
    /// A human label, or the compact IRI when there is none.
    pub label: String,
}

/// A row of the resource list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSummary {
    /// The resource.
    pub iri: NamedNode,
    /// A human label, or the compact IRI when there is none.
    pub label: String,
    /// The classes stated for the resource.
    pub types: Vec<NamedNode>,
}

/// A class with every class below it, for filtering without reasoning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassInfo {
    /// The class.
    pub class: Labelled,
    /// The class itself and all its direct and indirect subclasses.
    pub closure: Vec<NamedNode>,
}

/// Everything the browser lists: resources, classes and properties.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    /// Every resource that is the subject of a statement outside the
    /// provenance graph, sorted by label.
    pub resources: Vec<ResourceSummary>,
    /// Classes declared in the ontology graph.
    pub classes: Vec<ClassInfo>,
    /// Properties declared in the ontology graph, then the standard
    /// properties this graph uses.
    pub properties: Vec<Labelled>,
}

/// Why a statement is in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provenance {
    /// It comes from an ontology file.
    Ontology,
    /// It was projected from the atlas.
    Imported {
        /// The import graph.
        graph: NamedNode,
        /// The record file, relative to the atlas root. `None` for the shared
        /// concepts graph.
        source: Option<String>,
    },
    /// It is one of the open repository's own records.
    Repository {
        /// The graph of the record file.
        graph: NamedNode,
        /// The record file, relative to the repository root.
        source: String,
    },
    /// A change set added it.
    Authored {
        /// The change set, which is also the graph.
        change_set: NamedNode,
        /// Who committed it.
        agent: String,
        /// When, as an RFC 3339 time.
        time: String,
        /// The note, when one was given.
        note: Option<String>,
    },
    /// It is a provenance record written by Alloy.
    Record,
    /// The graph has no provenance record.
    Unknown(String),
}

/// One statement about the resource on show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementView {
    /// The statement.
    pub statement: Statement,
    /// Label of the object when it is a resource.
    pub object_label: Option<String>,
    /// One entry per named graph that holds the statement.
    pub provenance: Vec<Provenance>,
}

/// The statements of one predicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredicateGroup {
    /// The predicate.
    pub predicate: Labelled,
    /// Its statements, sorted by object.
    pub statements: Vec<StatementView>,
}

/// A statement that points at the resource on show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingStatement {
    /// The statement. Its object is the resource on show.
    pub statement: Statement,
    /// Label of the subject.
    pub subject_label: String,
    /// Label of the predicate.
    pub predicate_label: String,
    /// One entry per named graph that holds the statement.
    pub provenance: Vec<Provenance>,
}

/// One resource with every statement about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceView {
    /// The resource.
    pub resource: Labelled,
    /// Its classes.
    pub types: Vec<Labelled>,
    /// Statements with the resource as subject, grouped by predicate.
    pub outgoing: Vec<PredicateGroup>,
    /// Statements with the resource as object.
    pub incoming: Vec<IncomingStatement>,
}

/// What writing the store out and reading it back gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportCheck {
    /// Statements in the store.
    pub statements: usize,
    /// Statements read back from the text.
    pub read_back: usize,
    /// Size of the text.
    pub bytes: usize,
    /// Instance identifiers that had to be written in angle brackets because
    /// they have no valid prefixed form.
    pub in_angle_brackets: Vec<String>,
}

impl ExportCheck {
    /// True when the text holds every statement and no instance identifier
    /// needed angle brackets.
    pub fn is_clean(&self) -> bool {
        self.statements == self.read_back && self.in_angle_brackets.is_empty()
    }
}

/// The files of a save, by the repository they are in. Each is relative to the
/// root of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Written {
    /// The records of the catalogue.
    pub catalogue: Vec<String>,
    /// The records of the open codebase.
    pub codebase: Vec<String>,
}

/// The result of a commit to the journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitOutcome {
    /// The change set that was written to the journal. `None` when every
    /// edit belonged to the repository's own records.
    pub change_set: Option<ChangeSet>,
    /// Removes in it that found nothing to delete.
    pub stale: Vec<Statement>,
    /// The repository record files that were written, relative to its root.
    pub written: Vec<String>,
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
    text: String,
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

/// The derived store with the journal it replays.
pub struct GraphStore {
    store: Store,
    inputs: Inputs,
    env: Arc<Environment>,
    texts: Texts,
    journal_path: Option<PathBuf>,
    change_sets: Vec<ChangeSet>,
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

/// The files of the atlas that are its check code: the validators. A
/// fingerprint of the atlas covers these and nothing else, so a commit that
/// changes only other files still matches what was checked. What is written
/// about the checks and the samples they are tried on do not count. The intent
/// records are not here: what an intent asked when it was checked is kept on
/// the observation, one intent at a time, so that a change to one intent says
/// nothing about a check of another.
const CHECKED: Scope<'static> = Scope::OnlyCode(&["checks"]);

/// The fingerprint of a checkout as it is on disk, taken only when it is on
/// the next commit after the one it names.
fn pending_fingerprint(
    env: &Environment,
    tree: &std::path::Path,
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
    tree: &std::path::Path,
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
    /// repository's records, then the journal.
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

        let projection = projection::project_atlas(&inputs.atlas)?;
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
        let atlas_revision = env.revisions.revision(&inputs.atlas, Scope::Whole);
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
            let records = repository::read(root)?;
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
            let name = root
                .canonicalize()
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

        let atlas_checks = atlas_revision
            .as_ref()
            .and_then(|stands| standing_fingerprint(&env, &inputs.atlas, stands, CHECKED));
        let atlas_fingerprint = atlas_checks
            .clone()
            .filter(|_| atlas_revision.as_ref().is_some_and(|stands| !stands.is_clean()));
        let mut built = Self {
            store,
            inputs: inputs.clone(),
            env,
            texts: projection.texts,
            journal_path: inputs.journal.clone(),
            change_sets: vec![],
            report: BuildReport {
                records: projection.records,
                parse_failures: projection.failures,
                warnings: projection.warnings,
                stale_removes: vec![],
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
        let saved = inputs.journal.as_deref().map(journal::read).transpose()?;
        for change_set in saved.unwrap_or_default() {
            built.apply(&change_set)?;
            built.change_sets.push(change_set);
        }
        built.settle()?;
        Ok(built)
    }

    /// Apply one change set: removes first, then adds, then its provenance.
    /// Replay and live commits both come through here, which is what makes a
    /// rebuild reach the live state.
    fn apply(&mut self, change_set: &ChangeSet) -> Result<Vec<Statement>, Error> {
        let graph = vocab::change_set(&change_set.id);
        let provenance = GraphName::from(vocab::provenance_graph());
        let mut stale = vec![];
        let mut records: Vec<Quad> = vec![];
        let mut record = |subject: &NamedNode, predicate: NamedNode, object: Term| {
            records.push(Quad::new(subject.clone(), predicate, object, provenance.clone()));
        };
        let mut transaction = self.store.start_transaction().map_err(Error::store)?;

        for (index, statement) in change_set.removes.iter().enumerate() {
            let held: Vec<Quad> = transaction
                .quads_for_pattern(
                    Some((&statement.subject).into()),
                    Some((&statement.predicate).into()),
                    Some((&statement.object).into()),
                    None,
                )
                .collect::<Result<_, _>>()
                .map_err(Error::store)?;
            let removal = vocab::removal(&change_set.id, index + 1);
            record(&graph, vocab::i("removed"), removal.clone().into());
            record(&removal, vocab::rdf("type"), vocab::rdf("Statement").into());
            record(&removal, vocab::rdf("subject"), statement.subject.clone().into());
            record(&removal, vocab::rdf("predicate"), statement.predicate.clone().into());
            record(&removal, vocab::rdf("object"), statement.object.clone());
            if held.is_empty() {
                stale.push(statement.clone());
            }
            for quad in held {
                if let GraphName::NamedNode(from) = &quad.graph_name {
                    record(&removal, vocab::i("removedFrom"), from.clone().into());
                }
                transaction.remove(&quad);
            }
        }
        for statement in &change_set.adds {
            transaction.insert(&Quad::new(
                statement.subject.clone(),
                statement.predicate.clone(),
                statement.object.clone(),
                graph.clone(),
            ));
        }

        let agent = vocab::agent(&change_set.agent);
        record(&graph, vocab::rdf("type"), vocab::prov("Entity").into());
        record(&graph, vocab::rdf("type"), vocab::i("ChangeSet").into());
        record(&graph, vocab::prov("wasAttributedTo"), agent.clone().into());
        record(
            &graph,
            vocab::prov("generatedAtTime"),
            timestamp_literal(&change_set.timestamp).into(),
        );
        if let Some(note) = &change_set.note {
            record(&graph, vocab::rdfs("comment"), text(note).into());
        }
        record(&agent, vocab::rdf("type"), vocab::prov("Agent").into());
        record(&agent, vocab::rdfs("label"), text(&change_set.agent).into());
        transaction.extend(&records);
        transaction.commit().map_err(Error::store)?;

        self.report.stale_removes.extend(stale.iter().map(|statement| StaleRemove {
            change_set: change_set.id,
            statement: statement.clone(),
        }));
        Ok(stale)
    }

    /// Save a draft. An edit to what the shared catalogue says is written to
    /// its TOML files, and an edit to what the open repository says to its
    /// record files. Git is the history of both.
    ///
    /// Everything is worked out and checked first, so an edit that is refused
    /// writes nothing. When a file cannot be written, the error says which
    /// were.
    pub fn commit(&mut self, draft: &Draft) -> Result<Written, Error> {
        if draft.is_empty() {
            return Err(Error::EmptyChangeSet);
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
            if let Err(error) = disk::replace(&file.path, &file.text) {
                let why = match error {
                    Error::Io { source, .. } => source.to_string(),
                    other => other.to_string(),
                };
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

    /// The key of the record that each graph of the catalogue comes from.
    fn records_by_graph(&self) -> HashMap<NamedNode, String> {
        self.texts.keys().map(|key| (vocab::import_graph(key), key.clone())).collect()
    }

    /// Sort the edits of a draft by what holds the thing each is about.
    fn homes(&self, draft: &Draft) -> Result<Homes, Error> {
        let records = self.records_by_graph();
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
                if let Some(key) = records.get(&graph) {
                    let change = homes.catalogue.records.entry(key.clone()).or_default();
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
        let in_record = |subject: &NamedNode| -> Option<String> {
            self.store
                .quads_for_pattern(Some(subject.into()), None, None, None)
                .filter_map(Result::ok)
                .find_map(|quad| match &quad.graph_name {
                    GraphName::NamedNode(graph) => records.get(graph).cloned(),
                    _ => None,
                })
                .or_else(|| new_keys.get(subject).cloned())
        };
        let mut add = |key: String, statement: &Statement| {
            let change: &mut Change = homes.catalogue.records.entry(key).or_default();
            change.adds.push(statement.clone());
        };
        for statement in draft.adds() {
            let subject = &statement.subject;
            if of_codebase.contains(subject) {
                homes.codebase_adds.push(statement.clone());
            } else if let Some(key) = in_record(subject) {
                add(key, statement);
            } else if let Some(key) = parts.get(subject).into_iter().flatten().find_map(&in_record)
            {
                add(key, statement);
            } else if self.record_graph_of(subject).is_some() {
                homes.codebase_adds.push(statement.clone());
            } else if matches!(vocab::split(subject), Some((Kind::Concept, _))) {
                homes.catalogue.concepts.push(statement.clone());
            } else {
                return Err(catalogue_files::homeless(statement));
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
        let Changes { records, concepts } = &homes.catalogue;
        let (planned, renamed) = if records.is_empty() && concepts.is_empty() {
            (vec![], HashMap::new())
        } else {
            if !self.inputs.editable {
                return Err(Error::Command(
                    "The catalogue was read from a commit, which cannot be changed. Open its working files to edit it.".into(),
                ));
            }
            let plan = catalogue_files::plan(&self.inputs.atlas, &self.texts, &homes.catalogue)?;
            (plan.records, plan.renamed)
        };

        let mut catalogue = vec![];
        for record in planned {
            let shown = projection::record_path(&record.key);
            let path = catalogue_files::path_of(&self.inputs.atlas, &record.key)?;
            let on_disk = disk::text(&path)?;
            let read = self.texts.get(&record.key).and_then(|text| text.as_ref().ok());
            if on_disk.as_ref() != read {
                return Err(Error::Command(if read.is_none() {
                    format!(
                        "{shown} is there already, so nothing was written. Read the catalogue again, or choose another name for the file."
                    )
                } else {
                    changed_on_disk(&shown)
                }));
            }
            catalogue.push(FileToWrite {
                shown,
                path,
                text: record.text,
            });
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

    /// Commit a draft. Each edit goes to its home.
    ///
    /// An edit to the open repository's own data (the codebase, its local
    /// intents and their reasons, observations and findings) is written to
    /// the repository's record files, because the repository is the source of
    /// truth for them and git is their history. Every other edit is one line
    /// appended to the journal. The repository files are written first. Each
    /// write is checked before anything is replaced, so a refused edit
    /// changes nothing.
    pub fn commit_to_journal(&mut self, draft: &Draft) -> Result<CommitOutcome, Error> {
        let outcome = self.commit_edits(draft)?;
        self.settle()?;
        Ok(outcome)
    }

    fn commit_edits(&mut self, draft: &Draft) -> Result<CommitOutcome, Error> {
        if draft.is_empty() {
            return Err(Error::EmptyChangeSet);
        }
        let local = self.local_subjects(draft);
        let ours = |statement: &Statement| local.contains(&statement.subject);
        let (local_adds, adds): (Vec<_>, Vec<_>) = draft.adds().iter().cloned().partition(ours);
        let (local_removes, removes): (Vec<_>, Vec<_>) =
            draft.removes().iter().cloned().partition(ours);

        let for_journal = !(adds.is_empty() && removes.is_empty());
        if for_journal && self.journal_path.is_none() {
            return Err(Error::Command(
                "No journal is open, so there is nowhere to write this.".into(),
            ));
        }

        let written = if local_adds.is_empty() && local_removes.is_empty() {
            vec![]
        } else {
            self.write_records(local_adds, &local_removes)?
        };
        let Some(journal) = self.journal_path.clone().filter(|_| for_journal) else {
            return Ok(CommitOutcome {
                change_set: None,
                stale: vec![],
                written,
            });
        };
        let note = draft.note.trim();
        let change_set = ChangeSet {
            id: self.env.ids.next_id(),
            timestamp: self.env.clock.now(),
            agent: self.env.agent.clone(),
            note: (!note.is_empty()).then(|| note.to_owned()),
            adds,
            removes,
        };
        journal::append(&journal, &change_set)?;
        let stale = self.apply(&change_set)?;
        self.change_sets.push(change_set.clone());
        Ok(CommitOutcome {
            change_set: Some(change_set),
            stale,
            written,
        })
    }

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

    /// The subjects in a draft whose home is the open repository: those its
    /// record files already describe, every codebase, observation, measure
    /// and finding, everything minted as local to a codebase, and an agent that a
    /// local resource names in the same draft.
    fn local_subjects(&self, draft: &Draft) -> HashSet<NamedNode> {
        let mut local = HashSet::new();
        if self.repository.is_none() {
            return local;
        }
        let statements = || draft.adds().iter().chain(draft.removes());
        for statement in statements() {
            let subject = &statement.subject;
            if local.contains(subject) {
                continue;
            }
            let by_kind = vocab::split(subject).is_some_and(|(kind, name)| {
                matches!(kind, Kind::Codebase | Kind::Observation | Kind::Measure | Kind::Finding)
                    || name.starts_with(vocab::LOCAL_PART)
            });
            if by_kind || self.record_graph_of(subject).is_some() {
                local.insert(subject.clone());
            }
        }
        let named: HashSet<NamedNode> = draft
            .adds()
            .iter()
            .filter(|statement| local.contains(&statement.subject))
            .filter_map(|statement| match &statement.object {
                Term::NamedNode(node) => Some(node.clone()),
                _ => None,
            })
            .collect();
        for statement in statements() {
            let subject = &statement.subject;
            if named.contains(subject) && matches!(vocab::split(subject), Some((Kind::Agent, _))) {
                local.insert(subject.clone());
            }
        }
        local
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
            let on_disk = repository::text_on_disk(&open.root, &file.stem)?;
            let changes = on_disk.as_deref() != Some(text.as_str());
            if changes && on_disk != file.text {
                return Err(Error::Command(changed_on_disk(&file.relative_path())));
            }
            files.push(PlannedFile {
                stem: file.stem.clone(),
                file: FileToWrite {
                    shown: file.relative_path(),
                    path: repository::path_of(&open.root, &file.stem)?,
                    text,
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

    /// Write edits to the repository's record files and bring the store in
    /// line.
    fn write_records(
        &mut self,
        adds: Vec<Statement>,
        removes: &[Statement],
    ) -> Result<Vec<String>, Error> {
        let plan = SavePlan {
            catalogue: vec![],
            codebase: Some(self.plan_records(adds, removes)?),
        };
        self.write(&plan)?;
        let written = plan.files().codebase;
        self.take_in(plan.codebase.unwrap_or_default())?;
        Ok(written)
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
                file.text = Some(planned.file.text);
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
                    let entries = self.env.revisions.committed_tree(&self.inputs.atlas, &commit)?;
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
            Tree::Atlas => (&self.inputs.atlas, CHECKED),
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
    pub fn resolutions(&self) -> &[Resolution] {
        &self.resolutions
    }

    /// The edits that turn every resolved pointer into an "at" pointer.
    /// Nothing is written until the draft is committed.
    pub fn resolve_draft(&self) -> Result<Draft, Error> {
        Ok(resolve::draft(&self.domain()?, &self.resolutions))
    }

    /// The draft that undoes a committed change set. Nothing is written until
    /// the draft is committed, and the journal is never rewritten.
    pub fn revert_draft(&self, id: &Uuid) -> Result<Draft, Error> {
        self.change_sets
            .iter()
            .find(|change_set| change_set.id == *id)
            .map(Draft::inverse_of)
            .ok_or(Error::UnknownChangeSet(*id))
    }

    /// Statements that create a new resource of a class: its type and, when a
    /// label is given, the label property that suits the class.
    pub fn new_resource(&self, class: &NamedNode, label: &str) -> Result<Vec<Statement>, Error> {
        let claims = ["Claim", "Threat", "Expectation", "Tradeoff"].map(vocab::k);
        let (kind, label_property) = if claims.contains(class) {
            (Kind::Claim, vocab::k("statement"))
        } else if *class == vocab::i("Intent") {
            (Kind::Intent, vocab::dcterms("title"))
        } else if *class == vocab::i("Capability") {
            (Kind::Capability, vocab::dcterms("description"))
        } else if *class == vocab::skos("Concept") {
            (Kind::Concept, vocab::skos("prefLabel"))
        } else if *class == vocab::i("Codebase") {
            (Kind::Codebase, vocab::dcterms("title"))
        } else if *class == vocab::o("Observation") {
            (Kind::Observation, vocab::o("note"))
        } else if *class == vocab::o("Measure") {
            (Kind::Measure, vocab::o("name"))
        } else if *class == vocab::o("Finding") {
            (Kind::Finding, vocab::o("kind"))
        } else {
            (Kind::Resource, vocab::rdfs("label"))
        };
        let resource = vocab::instance(kind, &[&self.env.ids.next_id().to_string()]);
        let mut statements = vec![Statement::new(
            resource.clone(),
            vocab::rdf("type"),
            class.clone(),
        )?];
        let label = label.trim();
        if !label.is_empty() {
            statements.push(Statement::new(resource, label_property, text(label))?);
        }
        Ok(statements)
    }

    /// Change sets in journal order, oldest first.
    pub fn change_sets(&self) -> &[ChangeSet] {
        &self.change_sets
    }

    /// What happened during the build, plus stale removes seen since.
    pub fn report(&self) -> &BuildReport {
        &self.report
    }

    /// Run a SELECT, ASK, CONSTRUCT or DESCRIBE. Unless the query names its
    /// own dataset with FROM, its default graph is the union of all named
    /// graphs. The common prefixes are declared for the query.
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

    /// Write every statement as TriG, read the text back, and say whether it
    /// came back whole and whether every instance identifier was written as a
    /// prefixed name.
    pub fn check_export(&self) -> Result<ExportCheck, Error> {
        let mut text = vec![];
        self.export(ExportFormat::TriG, &mut text)?;
        let mut read_back = 0;
        for quad in RdfParser::from_format(RdfFormat::TriG).for_slice(&text) {
            quad.map_err(Error::store)?;
            read_back += 1;
        }
        let text = String::from_utf8_lossy(&text);
        let root = Kind::Intent.namespace().trim_end_matches("intent/");
        let marker = format!("<{root}");
        let mut in_angle_brackets = BTreeSet::new();
        for line in text.lines().filter(|line| !line.starts_with("@prefix")) {
            for (start, _) in line.match_indices(&marker) {
                let rest = &line[start..];
                // A literal can quote an address. Only a whole term counts.
                if let Some(end) = rest.find('>')
                    && NamedNode::new(&rest[1..end]).is_ok()
                    && self.names(&rest[1..end])?
                {
                    in_angle_brackets.insert(rest[..=end].to_owned());
                }
            }
        }
        Ok(ExportCheck {
            statements: self.stats()?.statements,
            read_back,
            bytes: text.len(),
            in_angle_brackets: in_angle_brackets.into_iter().collect(),
        })
    }

    /// True when the store holds a statement that uses the IRI as a term.
    fn names(&self, iri: &str) -> Result<bool, Error> {
        let node = NamedNode::new(iri).map_err(Error::store)?;
        let as_subject = self
            .store
            .quads_for_pattern(Some((&node).into()), None, None, None)
            .next()
            .is_some();
        let as_object = self
            .store
            .quads_for_pattern(None, None, Some((&node).into()), None)
            .next()
            .is_some();
        let as_graph = self
            .store
            .quads_for_pattern(None, None, None, Some((&node).into()))
            .next()
            .is_some();
        Ok(as_subject || as_object || as_graph)
    }

    /// Counts of what the store holds.
    pub fn stats(&self) -> Result<Stats, Error> {
        let mut resources_by_class = BTreeMap::new();
        let counted = self.query(
            "SELECT ?class (COUNT(DISTINCT ?resource) AS ?count) \
             WHERE { ?resource a ?class } GROUP BY ?class",
        )?;
        if let QueryOutcome::Solutions { rows, .. } = counted {
            for row in rows {
                if let [Some(Term::NamedNode(class)), Some(Term::Literal(count))] = &row[..] {
                    resources_by_class
                        .insert(vocab::compact(class.as_str()), count.value().parse().unwrap_or(0));
                }
            }
        }
        Ok(Stats {
            resources_by_class,
            statements: self.store.len().map_err(Error::store)?,
            named_graphs: self.store.named_graphs().count(),
            change_sets: self.change_sets.len(),
            stale_removes: self.report.stale_removes.len(),
            parse_failures: self.report.parse_failures.len(),
            records: self.report.records,
            repository_files: self
                .repository
                .as_ref()
                .map_or(0, |open| open.files.iter().filter(|file| file.readable).count()),
            repository_failures: self.report.repository_failures.len(),
        })
    }

    fn objects(&self, subject: &NamedNode, predicate: &NamedNode) -> Vec<Term> {
        let unique: BTreeSet<String> = BTreeSet::new();
        let mut seen = unique;
        self.store
            .quads_for_pattern(Some(subject.into()), Some(predicate.into()), None, None)
            .filter_map(Result::ok)
            .filter(|quad| seen.insert(quad.object.to_string()))
            .map(|quad| quad.object)
            .collect()
    }

    fn first_literal(&self, subject: &NamedNode, predicate: &NamedNode) -> Option<String> {
        let mut values: Vec<String> = self
            .objects(subject, predicate)
            .into_iter()
            .filter_map(|term| match term {
                Term::Literal(literal) => Some(literal.value().to_owned()),
                _ => None,
            })
            .collect();
        values.sort();
        values.into_iter().next()
    }

    /// The text to show for an IRI: the first label-like property that has a
    /// value, or the compact IRI.
    pub fn label(&self, iri: &NamedNode) -> String {
        label_properties()
            .iter()
            .find_map(|property| self.first_literal(iri, property))
            .unwrap_or_else(|| vocab::compact(iri.as_str()))
    }

    fn labelled(&self, iri: &NamedNode) -> Labelled {
        Labelled {
            iri: iri.clone(),
            label: self.label(iri),
        }
    }

    fn provenance_of(&self, graph: &GraphName) -> Provenance {
        let GraphName::NamedNode(graph) = graph else {
            return Provenance::Unknown(graph.to_string());
        };
        if *graph == vocab::ontology_graph() {
            return Provenance::Ontology;
        }
        if *graph == vocab::provenance_graph() {
            return Provenance::Record;
        }
        if let Some(Term::NamedNode(agent)) =
            self.objects(graph, &vocab::prov("wasAttributedTo")).first()
        {
            return Provenance::Authored {
                change_set: graph.clone(),
                agent: self.label(agent),
                time: self
                    .first_literal(graph, &vocab::prov("generatedAtTime"))
                    .unwrap_or_default(),
                note: self.first_literal(graph, &vocab::rdfs("comment")),
            };
        }
        if let Some(source) = self.first_literal(graph, &vocab::i("sourcePath")) {
            let from_repository = self
                .objects(graph, &vocab::prov("wasGeneratedBy"))
                .contains(&vocab::repository_activity().into());
            return if from_repository {
                Provenance::Repository {
                    graph: graph.clone(),
                    source,
                }
            } else {
                Provenance::Imported {
                    graph: graph.clone(),
                    source: Some(source),
                }
            };
        }
        if !self.objects(graph, &vocab::prov("wasGeneratedBy")).is_empty() {
            return Provenance::Imported {
                graph: graph.clone(),
                source: None,
            };
        }
        Provenance::Unknown(graph.to_string())
    }

    /// Every statement about a resource, outgoing and incoming, with labels
    /// and provenance. A resource nothing is said about gives an empty view.
    pub fn describe(&self, iri: &NamedNode) -> Result<ResourceView, Error> {
        let mut provenance_cache: HashMap<GraphName, Provenance> = HashMap::new();
        let mut provenance = |graph: &GraphName| {
            provenance_cache
                .entry(graph.clone())
                .or_insert_with(|| self.provenance_of(graph))
                .clone()
        };

        // Statements keyed by their N-Triples text, so a statement held by
        // several graphs appears once with several provenance entries.
        let mut outgoing: BTreeMap<String, (Statement, Vec<Provenance>)> = BTreeMap::new();
        for quad in self.store.quads_for_pattern(Some(iri.into()), None, None, None) {
            let quad = quad.map_err(Error::store)?;
            let Ok(statement) = Statement::new(iri.clone(), quad.predicate, quad.object) else {
                continue;
            };
            let key = format!("{} {}", statement.predicate, statement.object);
            outgoing
                .entry(key)
                .or_insert_with(|| (statement, vec![]))
                .1
                .push(provenance(&quad.graph_name));
        }
        let mut groups: Vec<PredicateGroup> = vec![];
        for (statement, provenance) in outgoing.into_values() {
            let object_label = match &statement.object {
                Term::NamedNode(node) => Some(self.label(node)),
                _ => None,
            };
            let view = StatementView {
                statement,
                object_label,
                provenance,
            };
            match groups.last_mut() {
                Some(group) if group.predicate.iri == view.statement.predicate => {
                    group.statements.push(view);
                }
                _ => groups.push(PredicateGroup {
                    predicate: self.labelled(&view.statement.predicate),
                    statements: vec![view],
                }),
            }
        }
        groups.sort_by_key(|group| display_rank(&group.predicate.iri));

        let mut incoming: BTreeMap<String, IncomingStatement> = BTreeMap::new();
        for quad in self.store.quads_for_pattern(None, None, Some(iri.into()), None) {
            let quad = quad.map_err(Error::store)?;
            let NamedOrBlankNode::NamedNode(subject) = quad.subject else {
                continue;
            };
            let key = format!("{} {subject}", quad.predicate);
            let entry = incoming.entry(key).or_insert_with(|| IncomingStatement {
                subject_label: self.label(&subject),
                predicate_label: self.label(&quad.predicate),
                statement: Statement {
                    subject,
                    predicate: quad.predicate,
                    object: iri.clone().into(),
                },
                provenance: vec![],
            });
            entry.provenance.push(provenance(&quad.graph_name));
        }

        let types = self
            .objects(iri, &vocab::rdf("type"))
            .iter()
            .filter_map(|term| match term {
                Term::NamedNode(class) => Some(self.labelled(class)),
                _ => None,
            })
            .collect();
        Ok(ResourceView {
            resource: self.labelled(iri),
            types,
            outgoing: groups,
            incoming: incoming.into_values().collect(),
        })
    }

    /// The domain read model: every statement outside the ontology and the
    /// provenance records, in one pass, with where each came from.
    pub fn domain(&self) -> Result<DomainModel, Error> {
        let provenance = vocab::provenance_graph();
        let ontology = vocab::ontology_graph();
        let authored: HashMap<NamedNode, domain::Origin> = self
            .change_sets
            .iter()
            .map(|change_set| {
                let origin = domain::Origin::Edited {
                    by: change_set.agent.clone(),
                    at: change_set.timestamp,
                };
                (vocab::change_set(&change_set.id), origin)
            })
            .collect();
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
                authored.get(&graph).cloned().unwrap_or(domain::Origin::Imported)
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
        Ok(DomainModel::from_facts(
            facts,
            Arc::new(self.change_sets.clone()),
            Arc::new(context),
        ))
    }

    /// The resources, classes and properties the browser lists.
    pub fn catalog(&self) -> Result<Catalog, Error> {
        struct Entry {
            types: Vec<NamedNode>,
            label: Option<(usize, String)>,
        }
        let label_properties = label_properties();
        let rdf_type = vocab::rdf("type");
        let provenance = vocab::provenance_graph();
        let ontology = vocab::ontology_graph();
        let sub_class_of = vocab::rdfs("subClassOf");
        let mut entries: BTreeMap<NamedNode, Entry> = BTreeMap::new();
        let mut declared_classes = BTreeSet::new();
        let mut declared_properties = BTreeSet::new();
        let mut parents: Vec<(NamedNode, NamedNode)> = vec![];

        for quad in &self.store {
            let quad = quad.map_err(Error::store)?;
            if quad.graph_name.as_ref() == GraphNameRef::NamedNode(provenance.as_ref()) {
                continue;
            }
            let NamedOrBlankNode::NamedNode(subject) = quad.subject else {
                continue;
            };
            if quad.graph_name.as_ref() == GraphNameRef::NamedNode(ontology.as_ref()) {
                if quad.predicate == rdf_type && quad.object == vocab::rdfs("Class").into() {
                    declared_classes.insert(subject.clone());
                }
                if quad.predicate == rdf_type && quad.object == vocab::rdf("Property").into() {
                    declared_properties.insert(subject.clone());
                }
            }
            if quad.predicate == sub_class_of
                && let Term::NamedNode(parent) = &quad.object
            {
                parents.push((subject.clone(), parent.clone()));
            }
            let entry = entries.entry(subject).or_insert_with(|| Entry {
                types: vec![],
                label: None,
            });
            if quad.predicate == rdf_type {
                if let Term::NamedNode(class) = quad.object
                    && !entry.types.contains(&class)
                {
                    entry.types.push(class);
                }
            } else if let Some(rank) =
                label_properties.iter().position(|property| *property == quad.predicate)
                && let Term::Literal(literal) = &quad.object
            {
                let candidate = (rank, literal.value().to_owned());
                if entry.label.as_ref().is_none_or(|current| candidate < *current) {
                    entry.label = Some(candidate);
                }
            }
        }

        let label_of = |entries: &BTreeMap<NamedNode, Entry>, iri: &NamedNode| Labelled {
            iri: iri.clone(),
            label: entries
                .get(iri)
                .and_then(|entry| entry.label.as_ref())
                .map_or_else(|| vocab::compact(iri.as_str()), |(_, label)| label.clone()),
        };
        // skos:Concept is used by the projection but declared by SKOS, not by
        // the two ontology files.
        declared_classes.insert(vocab::skos("Concept"));
        let classes = declared_classes
            .iter()
            .map(|class| {
                let mut closure = vec![class.clone()];
                let mut next = 0;
                while next < closure.len() {
                    for (child, parent) in &parents {
                        if *parent == closure[next] && !closure.contains(child) {
                            closure.push(child.clone());
                        }
                    }
                    next += 1;
                }
                ClassInfo {
                    class: label_of(&entries, class),
                    closure,
                }
            })
            .collect();
        let mut properties: Vec<Labelled> = declared_properties
            .iter()
            .map(|property| label_of(&entries, property))
            .collect();
        properties.sort_by_key(|property| property.label.to_lowercase());
        properties.extend(standard_properties().into_iter().map(|iri| Labelled {
            label: vocab::compact(iri.as_str()),
            iri,
        }));

        let mut resources: Vec<ResourceSummary> = entries
            .into_iter()
            .map(|(iri, entry)| ResourceSummary {
                label: entry.label.map_or_else(|| vocab::compact(iri.as_str()), |(_, label)| label),
                iri,
                types: entry.types,
            })
            .collect();
        resources.sort_by(|a, b| {
            (a.label.to_lowercase(), a.iri.as_str()).cmp(&(b.label.to_lowercase(), b.iri.as_str()))
        });
        Ok(Catalog {
            resources,
            classes,
            properties,
        })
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

/// Properties tried, in order, for the text that names a resource.
fn label_properties() -> [NamedNode; 8] {
    [
        vocab::skos("prefLabel"),
        vocab::rdfs("label"),
        vocab::dcterms("title"),
        vocab::k("statement"),
        vocab::dcterms("description"),
        vocab::i("evidenceDescription"),
        vocab::i("sourceSummary"),
        vocab::i("exampleLanguage"),
    ]
}

/// Standard properties offered when adding a statement.
fn standard_properties() -> Vec<NamedNode> {
    vec![
        vocab::rdf("type"),
        vocab::rdfs("label"),
        vocab::rdfs("comment"),
        vocab::dcterms("title"),
        vocab::dcterms("identifier"),
        vocab::dcterms("description"),
        vocab::dcterms("replaces"),
        vocab::skos("prefLabel"),
        vocab::skos("related"),
        vocab::skos("broader"),
        vocab::skos("closeMatch"),
        vocab::prov("wasDerivedFrom"),
    ]
}

/// Order of predicate groups on the resource page: naming first, then what an
/// intent commits to and why, then the rest by IRI.
fn display_rank(predicate: &NamedNode) -> (usize, String) {
    let leading = [
        vocab::rdf("type"),
        vocab::dcterms("title"),
        vocab::skos("prefLabel"),
        vocab::rdfs("label"),
        vocab::k("statement"),
        vocab::dcterms("description"),
        vocab::dcterms("identifier"),
        vocab::i("status"),
        vocab::i("confidence"),
        vocab::i("category"),
        vocab::i("tag"),
        vocab::i("pursues"),
        vocab::i("restsOn"),
        vocab::i("accepts"),
        vocab::i("strategy"),
        vocab::i("specializes"),
        vocab::skos("related"),
    ];
    let rank = leading.iter().position(|known| known == predicate).unwrap_or(leading.len());
    (rank, predicate.as_str().to_owned())
}
