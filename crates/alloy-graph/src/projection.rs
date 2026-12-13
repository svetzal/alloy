//! The deterministic projection of atlas TOML records into RDF quads.
//!
//! The projection uses no clock and no blank nodes. Every IRI is minted from
//! the record key, so the same input always gives the same quads. A record may
//! leave any field out. A record whose key, tag, category or example language
//! cannot be part of an identifier is refused, never renamed.
use crate::{
    catalogue::Fault,
    domain::ClaimKind,
    error::Error,
    vocab::{self, Kind},
};
use oxigraph::model::{GraphName, Literal, NamedNode, Quad, Term};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// A record as its file holds it. Any field may be left out here.
/// [`crate::catalogue`] says what a sound record needs.
#[derive(Deserialize)]
pub(crate) struct Record {
    pub(crate) id: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) category: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    pub(crate) status: Option<String>,
    confidence: Option<Number>,
    pub(crate) capability: Option<String>,
    pub(crate) threat: Option<String>,
    pub(crate) expectation: Option<String>,
    pub(crate) strategy: Option<String>,
    pub(crate) tradeoff: Option<String>,
    scope: Option<Scope>,
    #[serde(default)]
    pub(crate) relations: Vec<Relation>,
    #[serde(default)]
    pub(crate) evidence: Vec<Evidence>,
    #[serde(default)]
    sources: Vec<Source>,
    #[serde(default)]
    pub(crate) examples: BTreeMap<String, Example>,
}

/// A TOML number written as a float or as an integer.
#[derive(Deserialize)]
#[serde(untagged)]
enum Number {
    Integer(i64),
    Float(f64),
}

impl Number {
    fn literal(&self) -> Literal {
        #[expect(clippy::cast_precision_loss, reason = "confidence values are small")]
        Literal::from(match self {
            Self::Integer(value) => *value as f64,
            Self::Float(value) => *value,
        })
    }
}

#[derive(Deserialize)]
struct Scope {
    project: Option<String>,
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Relation {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) target: String,
}

#[derive(Deserialize)]
pub(crate) struct Evidence {
    #[serde(rename = "type")]
    pub(crate) kind: Option<String>,
    pub(crate) description: Option<String>,
    required: Option<bool>,
    pub(crate) language: Option<String>,
    pub(crate) run: Option<String>,
}

#[derive(Deserialize)]
struct Source {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "ref")]
    reference: Option<String>,
    summary: Option<String>,
    confidence: Option<Number>,
}

#[derive(Deserialize)]
pub(crate) struct Example {
    good: Option<String>,
    bad: Option<String>,
}

/// The quads of one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedRecord {
    /// Quads in the record graph, the concepts graph and the provenance graph.
    pub quads: Vec<Quad>,
    /// Things in the record that were skipped, such as an unknown relation type.
    pub warnings: Vec<String>,
}

/// A record that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ParseFailure {
    /// Path of the file, relative to the atlas root.
    pub path: String,
    /// The parser message.
    pub message: String,
}

/// The projection of a whole atlas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtlasProjection {
    /// All quads of all records that parsed.
    pub quads: Vec<Quad>,
    /// Number of records that parsed.
    pub records: usize,
    /// Records that did not parse.
    pub failures: Vec<ParseFailure>,
    /// Skipped parts of records that did parse.
    pub warnings: Vec<String>,
    /// The text of each record as it was read, by key, or why it was not.
    pub texts: BTreeMap<String, Result<String, String>>,
}

/// The relation types that are read, as records write them.
pub(crate) const RELATIONS: [&str; 4] = [SPECIALIZES, "supersedes", "serves", "related-to"];

/// The relation to a more general intent.
pub(crate) const SPECIALIZES: &str = "specializes";

/// How to name the target of a relation.
pub(crate) const TARGET: &str =
    "Name an intent by the path of its file under intents, without .toml.";

/// The IRI of the intent with the given record key. Fails when the key
/// cannot be an identifier.
pub fn intent_iri(key: &str) -> Result<NamedNode, Error> {
    vocab::mint(Kind::Intent, &[key])
}

/// The field of a record that states a claim of each kind. A record states one
/// of each, and the claim is named after the field.
pub(crate) fn slot(kind: ClaimKind) -> &'static str {
    match kind {
        ClaimKind::Threat => "threat",
        ClaimKind::Expectation => "expectation",
        ClaimKind::Cost => "tradeoff",
    }
}

/// The number of a piece of evidence of a record, from its name.
pub(crate) fn evidence_number(key: &str, evidence: &NamedNode) -> Option<usize> {
    let number = vocab::key(evidence, Kind::Evidence)?;
    number.strip_prefix(key)?.strip_prefix('/')?.parse().ok()
}

struct Emitter {
    graph: GraphName,
    quads: Vec<Quad>,
}

impl Emitter {
    fn add(&mut self, subject: &NamedNode, predicate: NamedNode, object: impl Into<Term>) {
        self.quads
            .push(Quad::new(subject.clone(), predicate, object, self.graph.clone()));
    }

    fn text(&mut self, subject: &NamedNode, predicate: NamedNode, value: Option<&String>) {
        if let Some(value) = value {
            self.add(subject, predicate, Literal::new_simple_literal(value));
        }
    }

    fn in_graph(
        &mut self,
        graph: NamedNode,
        subject: &NamedNode,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) {
        self.quads.push(Quad::new(subject.clone(), predicate, object, graph));
    }

    fn concept(&mut self, kind: &str, name: &str) -> Result<NamedNode, Error> {
        let concept = vocab::mint(Kind::Concept, &[kind, name])?;
        let graph = vocab::concepts_graph();
        self.in_graph(graph.clone(), &concept, vocab::rdf("type"), vocab::skos("Concept"));
        self.in_graph(graph, &concept, vocab::skos("prefLabel"), Literal::new_simple_literal(name));
        Ok(concept)
    }
}

/// Project one record. `key` is the path under `intents/` without `.toml`.
/// Fails with the parser message when the text is not a readable record.
pub fn project_record(key: &str, text: &str) -> Result<ProjectedRecord, String> {
    let record: Record = toml::from_str(text).map_err(|e| e.to_string())?;
    let projected = project(key, &record);
    if let Some(fault) = projected.refused.into_iter().next() {
        return Err(fault.what);
    }
    Ok(ProjectedRecord {
        quads: projected.quads,
        warnings: projected
            .skipped
            .into_iter()
            .map(|fault| format!("{key}: {}", fault.what))
            .collect(),
    })
}

/// A record as quads, with everything that is wrong with the names in it.
pub(crate) struct Projected {
    quads: Vec<Quad>,
    /// Why the record cannot be used at all. The quads then mean nothing.
    pub(crate) refused: Vec<Fault>,
    /// The parts that are left out.
    pub(crate) skipped: Vec<Fault>,
}

/// Project a record that was read. It goes on after a fault, to find them all.
pub(crate) fn project(key: &str, record: &Record) -> Projected {
    let (mut refused, mut skipped) = (vec![], vec![]);
    let refuse = |field: Option<String>, error: &Error, fix: &str| Fault {
        field,
        what: format!("{error}."),
        fix: fix.into(),
    };
    // A record whose key is refused is read on under a name that is safe, to
    // find what else is wrong with it.
    let key = match intent_iri(key) {
        Ok(_) => key,
        Err(error) => {
            refused.push(refuse(None, &error, "Rename the file or its folder."));
            "refused"
        }
    };
    // The key is safe here, so these names are the ones `vocab::mint` gives.
    let mint = vocab::instance;
    let intent = mint(Kind::Intent, &[key]);
    let graph = vocab::import_graph(key);
    let mut out = Emitter {
        graph: graph.clone().into(),
        quads: vec![],
    };
    let rdf_type = || vocab::rdf("type");

    out.add(&intent, rdf_type(), vocab::i("Intent"));
    out.text(&intent, vocab::dcterms("title"), record.title.as_ref());
    out.text(&intent, vocab::dcterms("identifier"), record.id.as_ref());
    out.text(&intent, vocab::i("strategy"), record.strategy.as_ref());
    out.text(&intent, vocab::i("status"), record.status.as_ref());
    if let Some(confidence) = &record.confidence {
        out.add(&intent, vocab::i("confidence"), confidence.literal());
    }
    if let Some(category) = &record.category {
        match out.concept("category", category) {
            Ok(concept) => out.add(&intent, vocab::i("category"), concept),
            Err(error) => {
                refused.push(refuse(Some("category".into()), &error, "Rename the category."));
            }
        }
    }
    for (index, tag) in record.tags.iter().enumerate() {
        match out.concept("tag", tag) {
            Ok(concept) => out.add(&intent, vocab::i("tag"), concept),
            Err(error) => {
                let field = format!("tags[{}]", index + 1);
                refused.push(refuse(Some(field), &error, "Rename the tag."));
            }
        }
    }
    if let Some(scope) = &record.scope {
        out.text(&intent, vocab::i("scopeProject"), scope.project.as_ref());
        for path in &scope.paths {
            out.text(&intent, vocab::i("scopePath"), Some(path));
        }
    }

    if let Some(capability) = &record.capability {
        let node = mint(Kind::Capability, &[key]);
        out.add(&node, rdf_type(), vocab::i("Capability"));
        out.text(&node, vocab::dcterms("description"), Some(capability));
        out.add(&intent, vocab::i("pursues"), node);
    }
    for (kind, link, text) in [
        (ClaimKind::Threat, "restsOn", &record.threat),
        (ClaimKind::Expectation, "restsOn", &record.expectation),
        (ClaimKind::Cost, "accepts", &record.tradeoff),
    ] {
        if let Some(text) = text {
            let claim = mint(Kind::Claim, &[key, slot(kind)]);
            out.add(&claim, rdf_type(), kind.class());
            out.text(&claim, vocab::k("statement"), Some(text));
            out.add(&intent, vocab::i(link), claim);
        }
    }

    for (index, relation) in record.relations.iter().enumerate() {
        let field = |name: &str| Some(format!("relations[{}].{name}", index + 1));
        let predicate = match relation.kind.as_str() {
            SPECIALIZES => vocab::i("specializes"),
            "supersedes" => vocab::i("supersedes"),
            "serves" => vocab::i("serves"),
            "related-to" => vocab::skos("related"),
            other => {
                skipped.push(Fault {
                    field: field("type"),
                    what: format!("'{other}' is not a type of relation."),
                    fix: format!("Use one of these: {}.", RELATIONS.join(", ")),
                });
                continue;
            }
        };
        match intent_iri(&relation.target) {
            Ok(target) => out.add(&intent, predicate, target),
            Err(_) => skipped.push(Fault {
                field: field("target"),
                what: format!("'{}' is not the key of a record.", relation.target),
                fix: TARGET.into(),
            }),
        }
    }

    for (index, evidence) in record.evidence.iter().enumerate() {
        let node = mint(Kind::Evidence, &[key, &(index + 1).to_string()]);
        out.add(&node, rdf_type(), vocab::i("EvidenceRequirement"));
        out.text(&node, vocab::i("evidenceType"), evidence.kind.as_ref());
        out.text(&node, vocab::i("evidenceDescription"), evidence.description.as_ref());
        if let Some(required) = evidence.required {
            out.add(&node, vocab::i("evidenceRequired"), Literal::from(required));
        }
        out.text(&node, vocab::i("evidenceLanguage"), evidence.language.as_ref());
        out.text(&node, vocab::i("evidenceRun"), evidence.run.as_ref());
        out.add(&intent, vocab::i("requiresEvidence"), node);
    }

    for (index, source) in record.sources.iter().enumerate() {
        let node = mint(Kind::Source, &[key, &(index + 1).to_string()]);
        out.add(&node, rdf_type(), vocab::i("Source"));
        out.text(&node, vocab::i("sourceType"), source.kind.as_ref());
        out.text(&node, vocab::i("sourceRef"), source.reference.as_ref());
        out.text(&node, vocab::i("sourceSummary"), source.summary.as_ref());
        if let Some(confidence) = &source.confidence {
            out.add(&node, vocab::i("sourceConfidence"), confidence.literal());
        }
        out.add(&intent, vocab::prov("wasDerivedFrom"), node);
    }

    for (language, example) in &record.examples {
        let node = match vocab::mint(Kind::Example, &[key, language]) {
            Ok(node) => node,
            Err(error) => {
                let field = format!("examples.{language}");
                refused.push(refuse(Some(field), &error, "Rename the table."));
                continue;
            }
        };
        out.add(&node, rdf_type(), vocab::i("Example"));
        out.text(&node, vocab::i("exampleLanguage"), Some(language));
        out.text(&node, vocab::i("exampleGood"), example.good.as_ref());
        out.text(&node, vocab::i("exampleBad"), example.bad.as_ref());
        out.add(&intent, vocab::i("hasExample"), node);
    }

    // Provenance of the record graph. The import activity itself, with its
    // time and atlas revision, is described by the store when it builds.
    let provenance = vocab::provenance_graph();
    // The source file is a path, not a resource: nothing else is said about it.
    let path = record_path(key);
    out.in_graph(provenance.clone(), &graph, rdf_type(), vocab::prov("Entity"));
    out.in_graph(
        provenance.clone(),
        &graph,
        vocab::i("sourcePath"),
        Literal::new_simple_literal(path),
    );
    out.in_graph(provenance, &graph, vocab::prov("wasGeneratedBy"), vocab::import_activity());

    Projected {
        quads: out.quads,
        refused,
        skipped,
    }
}

/// Path of a record's file relative to the atlas root.
pub(crate) fn record_path(key: &str) -> String {
    format!("intents/{key}.toml")
}

fn collect_records(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), Error> {
    for entry in fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let path = entry.map_err(|e| Error::io(dir, e))?.path();
        if path.is_dir() {
            collect_records(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "toml") {
            found.push(path);
        }
    }
    Ok(())
}

/// The key and the file of every record under the atlas root, in order of key.
pub(crate) fn record_files(atlas_root: &Path) -> Result<Vec<(String, PathBuf)>, Error> {
    let intents = atlas_root.join("intents");
    let mut files = vec![];
    collect_records(&intents, &mut files)?;
    let mut keyed: Vec<(String, PathBuf)> = files
        .into_iter()
        .filter_map(|path| {
            let relative = path.strip_prefix(&intents).ok()?.with_extension("");
            let key = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            Some((key, path))
        })
        .collect();
    keyed.sort();
    Ok(keyed)
}

/// Project every `intents/**/*.toml` record under the atlas root, in sorted
/// key order. A record that fails to parse is reported and skipped. A missing
/// `intents` directory is an error.
pub fn project_atlas(atlas_root: &Path) -> Result<AtlasProjection, Error> {
    let mut projection = AtlasProjection::default();
    for (key, path) in record_files(atlas_root)? {
        let text = fs::read_to_string(&path).map_err(|e| e.to_string());
        let outcome =
            text.as_ref().map_err(Clone::clone).and_then(|text| project_record(&key, text));
        projection.texts.insert(key.clone(), text);
        match outcome {
            Ok(record) => {
                projection.records += 1;
                projection.quads.extend(record.quads);
                projection.warnings.extend(record.warnings);
            }
            Err(message) => projection.failures.push(ParseFailure {
                path: record_path(&key),
                message,
            }),
        }
    }
    Ok(projection)
}
