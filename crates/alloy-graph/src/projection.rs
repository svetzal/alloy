//! The deterministic projection of atlas TOML records into RDF quads.
//!
//! The projection uses no clock and no blank nodes. Every IRI is minted from
//! the record key, so the same input always gives the same quads. A record may
//! leave any field out. A record whose key, tag, category or example language
//! cannot be part of an identifier is refused, never renamed.
use crate::{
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

#[derive(Deserialize)]
struct Record {
    id: Option<String>,
    title: Option<String>,
    category: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    status: Option<String>,
    confidence: Option<Number>,
    capability: Option<String>,
    threat: Option<String>,
    expectation: Option<String>,
    strategy: Option<String>,
    tradeoff: Option<String>,
    scope: Option<Scope>,
    #[serde(default)]
    relations: Vec<Relation>,
    #[serde(default)]
    evidence: Vec<Evidence>,
    #[serde(default)]
    sources: Vec<Source>,
    #[serde(default)]
    examples: BTreeMap<String, Example>,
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
struct Relation {
    #[serde(rename = "type")]
    kind: String,
    target: String,
}

#[derive(Deserialize)]
struct Evidence {
    #[serde(rename = "type")]
    kind: Option<String>,
    description: Option<String>,
    required: Option<bool>,
    language: Option<String>,
    run: Option<String>,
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
struct Example {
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
}

/// The IRI of the intent with the given record key. Fails when the key
/// cannot be an identifier.
pub fn intent_iri(key: &str) -> Result<NamedNode, Error> {
    vocab::mint(Kind::Intent, &[key])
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

    fn concept(&mut self, kind: &str, name: &str) -> Result<NamedNode, String> {
        let concept = vocab::mint(Kind::Concept, &[kind, name]).map_err(|e| e.to_string())?;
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
    let graph = vocab::import_graph(key);
    let mint = |kind: Kind, parts: &[&str]| vocab::mint(kind, parts).map_err(|e| e.to_string());
    let intent = mint(Kind::Intent, &[key])?;
    let mut warnings = vec![];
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
        let concept = out.concept("category", category)?;
        out.add(&intent, vocab::i("category"), concept);
    }
    for tag in &record.tags {
        let concept = out.concept("tag", tag)?;
        out.add(&intent, vocab::i("tag"), concept);
    }
    if let Some(scope) = &record.scope {
        out.text(&intent, vocab::i("scopeProject"), scope.project.as_ref());
        for path in &scope.paths {
            out.text(&intent, vocab::i("scopePath"), Some(path));
        }
    }

    if let Some(capability) = &record.capability {
        let node = mint(Kind::Capability, &[key])?;
        out.add(&node, rdf_type(), vocab::i("Capability"));
        out.text(&node, vocab::dcterms("description"), Some(capability));
        out.add(&intent, vocab::i("pursues"), node);
    }
    for (slot, class, link, text) in [
        ("threat", "Threat", "restsOn", &record.threat),
        ("expectation", "Expectation", "restsOn", &record.expectation),
        ("tradeoff", "Tradeoff", "accepts", &record.tradeoff),
    ] {
        if let Some(text) = text {
            let claim = mint(Kind::Claim, &[key, slot])?;
            out.add(&claim, rdf_type(), vocab::k(class));
            out.text(&claim, vocab::k("statement"), Some(text));
            out.add(&intent, vocab::i(link), claim);
        }
    }

    for relation in &record.relations {
        let predicate = match relation.kind.as_str() {
            "specializes" => vocab::i("specializes"),
            "supersedes" => vocab::i("supersedes"),
            "serves" => vocab::i("serves"),
            "related-to" => vocab::skos("related"),
            other => {
                warnings.push(format!("{key}: relation type '{other}' is not mapped"));
                continue;
            }
        };
        match intent_iri(&relation.target) {
            Ok(target) => out.add(&intent, predicate, target),
            Err(_) => warnings.push(format!(
                "{key}: the relation target '{}' is not a record key",
                relation.target
            )),
        }
    }

    for (index, evidence) in record.evidence.iter().enumerate() {
        let node = mint(Kind::Evidence, &[key, &(index + 1).to_string()])?;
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
        let node = mint(Kind::Source, &[key, &(index + 1).to_string()])?;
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
        let node = mint(Kind::Example, &[key, language])?;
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

    Ok(ProjectedRecord {
        quads: out.quads,
        warnings,
    })
}

/// Path of a record's file relative to the atlas root.
fn record_path(key: &str) -> String {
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

/// Project every `intents/**/*.toml` record under the atlas root, in sorted
/// key order. A record that fails to parse is reported and skipped. A missing
/// `intents` directory is an error.
pub fn project_atlas(atlas_root: &Path) -> Result<AtlasProjection, Error> {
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

    let mut projection = AtlasProjection::default();
    for (key, path) in keyed {
        let outcome = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| project_record(&key, &text));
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
