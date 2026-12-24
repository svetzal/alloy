//! The store: a derived, in-memory view built from the ontology, the atlas
//! projection and the open repository's own records.
//!
//! Nothing here is the source of truth. Dropping the store and building it
//! again from the same inputs gives the same quads.
mod homes;
mod saving;

use crate::{
    catalogue::Texts,
    domain::{
        self, DomainModel,
        resolve::{self, Candidate, Resolution, Tree},
    },
    edit::Draft,
    env::Environment,
    error::Error,
    projection::{self, AtlasProjection, ParseFailure},
    record_homes::RecordHomes,
    repository::{self, RecordFile},
    revision::{self, Revision, Scope},
    time,
    vocab::{self, Kind},
};
use jiff::Timestamp;
use oxigraph::{
    io::{RdfFormat, RdfParser, RdfSerializer},
    model::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term, Triple},
    sparql::{QueryResults, SparqlEvaluator},
    store::Store,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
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

fn timestamp_literal(at: Timestamp) -> Literal {
    Literal::new_typed_literal(time::in_full(at), vocab::xsd("dateTime"))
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
        load_ontology(&store)?;

        let atlas = inputs.atlas.as_deref();
        let projection = match atlas {
            Some(atlas) => projection::project_atlas(&*env.files, atlas)?,
            None => AtlasProjection::default(),
        };
        let mut quads = projection.quads;
        let started = env.clock.now();
        let atlas_revision = atlas.and_then(|atlas| env.revisions.revision(atlas, Scope::Whole));
        quads.extend(import_provenance(started, atlas_revision.as_ref()));
        let mut repository = None;
        let mut repository_failures = vec![];
        if let Some(root) = &inputs.repository {
            let read = read_repository(&env, root)?;
            quads.extend(read.quads);
            repository = Some(read.open);
            repository_failures = read.failures;
        }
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

    /// The graphs of the open repository's record files that could be read.
    fn repository_graphs(&self) -> Vec<&NamedNode> {
        self.repository
            .iter()
            .flat_map(|open| open.files.iter().filter(|file| file.readable).map(|file| &file.graph))
            .collect()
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

/// Put the vocabularies in the store, in the graph of the ontology.
fn load_ontology(store: &Store) -> Result<(), Error> {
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
    Ok(())
}

/// The open repository as it was read.
struct ReadRepository {
    open: OpenRepository,
    /// What its records say, after where they come from.
    quads: Vec<Quad>,
    /// The record files that could not be read.
    failures: Vec<ParseFailure>,
}

/// Read the records of the open repository, and where its code stands.
fn read_repository(env: &Environment, root: &Path) -> Result<ReadRepository, Error> {
    let records = repository::read(&*env.files, root)?;
    // The records are about the code. Editing them is not a change to what
    // they describe.
    let revision = env.revisions.revision(root, CODE);
    let fingerprint = pending_fingerprint(env, root, revision.as_ref(), CODE);
    let mut quads =
        activity_provenance(&vocab::repository_activity(), env.clock.now(), revision.as_ref());
    for file in records.files.iter().filter(|file| file.readable) {
        let stands = env.revisions.revision(root, Scope::Only(&[&file.relative_path()]));
        quads.extend(file_provenance(file, stands.as_ref()));
    }
    quads.extend(records.quads);
    let name = env
        .files
        .resolve(root)
        .unwrap_or_else(|_| root.to_owned())
        .file_name()
        .map_or_else(|| "repository".into(), |name| name.to_string_lossy().into_owned());
    Ok(ReadRepository {
        open: OpenRepository {
            root: root.to_owned(),
            name,
            revision,
            fingerprint,
            files: records.files,
        },
        quads,
        failures: records.failures,
    })
}

/// The provenance record of the import of the atlas, and of the categories
/// that come from all of its records.
fn import_provenance(started: Timestamp, stands: Option<&Revision>) -> Vec<Quad> {
    let activity = vocab::import_activity();
    let provenance = vocab::provenance_graph();
    let concepts = vocab::concepts_graph();
    let mut quads = activity_provenance(&activity, started, stands);
    quads.push(Quad::new(
        concepts.clone(),
        vocab::rdf("type"),
        vocab::prov("Entity"),
        provenance.clone(),
    ));
    quads.push(Quad::new(concepts, vocab::prov("wasGeneratedBy"), activity, provenance));
    quads
}

/// The provenance record of one reading of files: when it was, and the
/// revision that they stood at.
fn activity_provenance(
    activity: &NamedNode,
    started: Timestamp,
    stands: Option<&Revision>,
) -> Vec<Quad> {
    let provenance = vocab::provenance_graph();
    let quad = |predicate: NamedNode, object: Term| {
        Quad::new(activity.clone(), predicate, object, provenance.clone())
    };
    let mut quads = vec![
        quad(vocab::rdf("type"), vocab::prov("Activity").into()),
        quad(vocab::prov("startedAtTime"), timestamp_literal(started).into()),
    ];
    if let Some(revision) = stands {
        quads.push(quad(vocab::revision_property(revision, false), text(revision.commit()).into()));
    }
    quads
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
