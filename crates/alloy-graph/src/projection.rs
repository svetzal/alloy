//! The deterministic projection of atlas TOML records into RDF quads.
//!
//! The projection uses no clock and no blank nodes. Every IRI is minted from
//! the record key, so the same input always gives the same quads. A record may
//! leave any field out. A record whose key, tag, category or example language
//! cannot be part of an identifier is refused, never renamed.
//!
//! `claim_files` does the same for the claims that have a file of
//! their own, and `pack_files` for the checks of language packs.
use crate::{
    catalogue::{self, Fault},
    claim_files,
    domain::{ClaimKind, NamedCheck},
    ecosystems,
    error::Error,
    files::FileGateway,
    pack_files::{self, Known},
    record_homes::RecordHomes,
    vocab::{self, Kind},
};
use oxigraph::model::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term};
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, MapAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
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
    pub(crate) threat: Option<Reason>,
    /// The claim files that the intent's own threat is a case of.
    #[serde(default)]
    pub(crate) threat_case_of: Vec<String>,
    pub(crate) expectation: Option<Reason>,
    pub(crate) strategy: Option<String>,
    pub(crate) tradeoff: Option<Reason>,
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

impl Record {
    /// What the record gives as its claim of a kind.
    pub(crate) fn reason(&self, kind: ClaimKind) -> Option<&Reason> {
        match kind {
            ClaimKind::Threat => &self.threat,
            ClaimKind::Expectation => &self.expectation,
            ClaimKind::Cost => &self.tradeoff,
        }
        .as_ref()
    }
}

/// A threat, an expectation or a tradeoff as a record gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    /// In words of its own.
    Own(String),
    /// By the key of a claim that has a file of its own.
    Shared(String),
}

/// The only key of the table that names a claim file.
pub(crate) const CLAIM: &str = "claim";

impl<'de> Deserialize<'de> for Reason {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Written;

        impl<'de> Visitor<'de> for Written {
            type Value = Reason;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a string")
            }

            fn visit_str<E>(self, text: &str) -> Result<Reason, E> {
                Ok(Reason::Own(text.to_owned()))
            }

            fn visit_map<M: MapAccess<'de>>(self, mut table: M) -> Result<Reason, M::Error> {
                let only = || M::Error::custom(r#"a table here is { claim = "FOLDER/NAME" }"#);
                let mut claim = None;
                while let Some(name) = table.next_key::<String>()? {
                    if name != CLAIM {
                        return Err(only());
                    }
                    claim = Some(table.next_value::<String>()?);
                }
                claim.map(Reason::Shared).ok_or_else(only)
            }
        }

        deserializer.deserialize_any(Written)
    }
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
    pub(crate) required: Option<bool>,
    pub(crate) language: Option<String>,
    pub(crate) run: Option<String>,
    /// The linter whose rules look for what the entry says.
    pub(crate) tool: Option<String>,
    /// The names of those rules.
    pub(crate) rules: Option<Vec<String>>,
}

impl Evidence {
    /// The check that the entry names, when it names one.
    pub(crate) fn check(&self) -> Option<NamedCheck<'_>> {
        NamedCheck::of(
            self.run.as_deref(),
            self.tool.as_deref(),
            self.rules.as_deref().unwrap_or_default(),
        )
    }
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

/// A file of the catalogue that states something, by what it is and its key:
/// its path under its folder, without `.toml`. The key of a pack is its folder.
/// They are in the order in which they are read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CatalogueFile {
    /// A claim that has a file of its own, under `claims/`.
    Claim(String),
    /// The record of an intent.
    Intent {
        /// The language pack whose `intents/` it is under. `None` for the
        /// `intents/` at the root.
        pack: Option<String>,
        /// The key of the intent, which is the same in either place.
        key: String,
    },
    /// The checks that a language has of general intents, in a folder of
    /// `packs/`.
    Pack(String),
}

impl CatalogueFile {
    /// The record of an intent under the `intents/` at the root.
    fn at_root(key: &str) -> Self {
        Self::Intent {
            pack: None,
            key: key.to_owned(),
        }
    }

    /// The folder of the catalogue that the key is a path in.
    pub(crate) fn folder(&self) -> String {
        match self {
            Self::Claim(_) => CLAIMS.into(),
            Self::Intent { pack: None, .. } => INTENTS.into(),
            Self::Intent {
                pack: Some(pack), ..
            } => format!("{PACKS}/{pack}/{INTENTS}"),
            Self::Pack(_) => PACKS.into(),
        }
    }

    pub(crate) fn key(&self) -> &str {
        match self {
            Self::Claim(key) | Self::Intent { key, .. } | Self::Pack(key) => key,
        }
    }

    /// The path of the file from the root of the catalogue.
    pub(crate) fn path(&self) -> String {
        match self {
            Self::Pack(pack) => format!("{PACKS}/{pack}/{PACK_FILE}"),
            Self::Claim(key) | Self::Intent { key, .. } => format!("{}/{key}.toml", self.folder()),
        }
    }

    /// The identifier of what the file is about. Fails when the key cannot be
    /// one, and for a pack, which is about many intents.
    pub(crate) fn iri(&self) -> Result<NamedNode, Error> {
        match self {
            Self::Claim(key) => vocab::shared_claim(key),
            Self::Intent { key, .. } => intent_iri(key),
            Self::Pack(pack) => Err(pack_files::written_by_hand(pack)),
        }
    }

    /// The named graph of what the file says.
    pub(crate) fn graph(&self) -> NamedNode {
        match self {
            Self::Claim(key) => vocab::claim_graph(key),
            Self::Intent { key, .. } => vocab::import_graph(key),
            Self::Pack(pack) => vocab::pack_graph(pack),
        }
    }

    /// What the file says. Fails with the reason when it cannot be read. Only a
    /// pack depends on what else the catalogue has.
    pub(crate) fn project(&self, text: &str, known: &Known) -> Result<ProjectedRecord, String> {
        match self {
            Self::Claim(key) => claim_files::project_claim(key, text),
            Self::Intent { key, .. } => project_text(key, &self.path(), text),
            Self::Pack(pack) => pack_files::project_pack(pack, text, known),
        }
    }
}

/// The folder of the records of intents.
const INTENTS: &str = "intents";
/// The folder of the claims that have a file of their own.
const CLAIMS: &str = "claims";
/// The folder with a folder for each language pack.
const PACKS: &str = "packs";
/// The one file that is read in the folder of a pack.
const PACK_FILE: &str = "pack.toml";

/// The projection of a whole atlas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtlasProjection {
    /// All quads of all records that parsed.
    pub quads: Vec<Quad>,
    /// Number of records that parsed.
    pub records: usize,
    /// Number of claim files that parsed.
    pub claims: usize,
    /// Number of language packs that parsed.
    pub packs: usize,
    /// Files that did not parse.
    pub failures: Vec<ParseFailure>,
    /// Skipped parts of files that did parse.
    pub warnings: Vec<String>,
    /// Skipped parts of language packs that did parse. Each says why.
    pub pack_warnings: Vec<String>,
    /// Which file each record is in, and where a new one goes.
    pub(crate) homes: RecordHomes,
    /// The text of each file as it was read, or why it was not.
    pub texts: BTreeMap<CatalogueFile, Result<String, String>>,
}

/// The relation types that are read, as records write them.
pub(crate) const RELATIONS: [&str; 4] = [SPECIALIZES, "supersedes", "serves", "related-to"];

/// The relation to a more general intent.
pub(crate) const SPECIALIZES: &str = "specializes";

/// How to name the target of a relation.
pub(crate) const TARGET: &str =
    "Name an intent by the path of its file under the intents folder it is in, without .toml.";

/// How to name a claim that has a file of its own.
pub(crate) const CLAIM_TARGET: &str =
    "Name a claim by the path of its file under claims, without .toml.";

/// The field with the broader threats of an intent's own threat.
pub(crate) const THREAT_CASE_OF: &str = "threat_case_of";

/// The IRI of the intent with the given record key. Fails when the key
/// cannot be an identifier, and when its first folder is one whose names are
/// kept for the claims that have a file of their own, for language packs or for
/// what belongs to one codebase.
pub(crate) fn intent_iri(key: &str) -> Result<NamedNode, Error> {
    let intent = vocab::mint(Kind::Intent, &[key])?;
    if let Some(other) = vocab::kept_for(key) {
        return Err(Error::InvalidTerm(format!(
            "'{key}' cannot be the key of an intent: that first folder is kept for {other}"
        )));
    }
    Ok(intent)
}

/// The claim in an intent's own words of each kind.
pub(crate) fn own_claim(intent_key: &str, kind: ClaimKind) -> NamedNode {
    vocab::instance(Kind::Claim, &[intent_key, slot(kind)])
}

/// The intent whose own claim this is, by its key, and the kind that its name
/// says it has.
pub(crate) fn owner_of(claim: &NamedNode) -> Option<(String, ClaimKind)> {
    let name = vocab::key(claim, Kind::Claim)?;
    let (key, last) = name.rsplit_once('/')?;
    let kind = ClaimKind::ALL.into_iter().find(|kind| slot(*kind) == last)?;
    vocab::kept_for(key).is_none().then(|| (key.to_owned(), kind))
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

pub(crate) struct Emitter {
    graph: GraphName,
    pub(crate) quads: Vec<Quad>,
}

impl Emitter {
    pub(crate) fn new(graph: NamedNode) -> Self {
        Self {
            graph: graph.into(),
            quads: vec![],
        }
    }

    /// Say which file a graph comes from. The import activity itself, with its
    /// time and atlas revision, is described by the store when it builds.
    pub(crate) fn provenance(&mut self, graph: &NamedNode, path: String) {
        let provenance = vocab::provenance_graph();
        self.in_graph(provenance.clone(), graph, vocab::rdf("type"), vocab::prov("Entity"));
        // The source file is a path, not a resource: nothing else is said
        // about it.
        self.in_graph(
            provenance.clone(),
            graph,
            vocab::i("sourcePath"),
            Literal::new_simple_literal(path),
        );
        self.in_graph(provenance, graph, vocab::prov("wasGeneratedBy"), vocab::import_activity());
    }

    pub(crate) fn add(
        &mut self,
        subject: &NamedNode,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) {
        self.quads
            .push(Quad::new(subject.clone(), predicate, object, self.graph.clone()));
    }

    pub(crate) fn text(
        &mut self,
        subject: &NamedNode,
        predicate: NamedNode,
        value: Option<&String>,
    ) {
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

/// Project one record under the `intents/` at the root. `key` is its path there
/// without `.toml`. Fails with the reason when the text is not a readable record,
/// and when its key, category, a tag or an example language cannot be part of an
/// identifier.
///
/// ```
/// use alloy_graph::{projection::project_record, vocab::{self, Kind}};
///
/// let text = r#"
///     title = "Keep tests fast"
///     relations = [
///         { type = "specializes", target = "testing/test-behavior" },
///         { type = "contradicts", target = "testing/test-everything" },
///     ]
/// "#;
/// let record = project_record("testing/keep-tests-fast", text)?;
///
/// // A relation names another record by its key. That record need not be there.
/// let general = vocab::instance(Kind::Intent, &["testing/test-behavior"]);
/// let specializes = vocab::i("specializes");
/// assert!(
///     record.quads.iter().any(|quad| {
///         quad.predicate == specializes && quad.object == general.clone().into()
///     })
/// );
/// // A part that means nothing is left out with a warning, and the rest is used.
/// assert_eq!(
///     record.warnings,
///     ["testing/keep-tests-fast: 'contradicts' is not a type of relation."]
/// );
///
/// // A key that cannot be part of an identifier is refused, never changed.
/// assert!(project_record("testing/keep tests fast", text).is_err());
/// # Ok::<(), String>(())
/// ```
pub fn project_record(key: &str, text: &str) -> Result<ProjectedRecord, String> {
    project_text(key, &CatalogueFile::at_root(key).path(), text)
}

/// Project the text of the record in the file at this path. Only where the
/// record comes from depends on the path.
fn project_text(key: &str, path: &str, text: &str) -> Result<ProjectedRecord, String> {
    let record: Record = toml::from_str(text).map_err(|e| e.to_string())?;
    project(key, path, &record).or_refused(key)
}

/// A record as quads, with everything that is wrong with the names in it.
pub(crate) struct Projected {
    pub(crate) quads: Vec<Quad>,
    /// Why the record cannot be used at all. The quads then mean nothing.
    pub(crate) refused: Vec<Fault>,
    /// The parts that are left out.
    pub(crate) skipped: Vec<Fault>,
}

impl Projected {
    /// The quads and what is skipped, or why there are none. `name` is what
    /// the warnings call the file.
    pub(crate) fn or_refused(self, name: &str) -> Result<ProjectedRecord, String> {
        if let Some(fault) = self.refused.into_iter().next() {
            return Err(fault.what);
        }
        Ok(ProjectedRecord {
            quads: self.quads,
            warnings: self
                .skipped
                .into_iter()
                .map(|fault| format!("{name}: {}", fault.what))
                .collect(),
        })
    }
}

/// The claims with a file of their own that a list names, with a fault for
/// each name that cannot be one.
pub(crate) fn shared_claims(field: &str, keys: &[String]) -> (Vec<NamedNode>, Vec<Fault>) {
    let (mut claims, mut faults) = (vec![], vec![]);
    for (index, key) in keys.iter().enumerate() {
        match shared_claim(format!("{field}[{}]", index + 1), key) {
            Ok(claim) => claims.push(claim),
            Err(fault) => faults.push(fault),
        }
    }
    (claims, faults)
}

fn shared_claim(field: String, key: &str) -> Result<NamedNode, Fault> {
    vocab::shared_claim(key).map_err(|_| {
        Fault::in_field(field, format!("'{key}' is not the key of a claim."), CLAIM_TARGET)
    })
}

/// State what an entry of evidence says, wherever it is written.
pub(crate) fn evidence_requirement(out: &mut Emitter, node: &NamedNode, evidence: &Evidence) {
    out.add(node, vocab::rdf("type"), vocab::i("EvidenceRequirement"));
    out.text(node, vocab::i("evidenceType"), evidence.kind.as_ref());
    out.text(node, vocab::i("evidenceDescription"), evidence.description.as_ref());
    if let Some(required) = evidence.required {
        out.add(node, vocab::i("evidenceRequired"), Literal::from(required));
    }
    out.text(node, vocab::i("evidenceLanguage"), evidence.language.as_ref());
    out.text(node, vocab::i("evidenceRun"), evidence.run.as_ref());
    out.text(node, vocab::i("evidenceTool"), evidence.tool.as_ref());
    for rule in evidence.rules.iter().flatten() {
        out.text(node, vocab::i("evidenceRule"), Some(rule));
    }
}

/// Project a record that was read. It goes on after a fault, to find them all.
pub(crate) fn project(key: &str, path: &str, record: &Record) -> Projected {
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
    let mut out = Emitter::new(graph.clone());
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
    for kind in ClaimKind::ALL {
        let link = match kind {
            ClaimKind::Threat | ClaimKind::Expectation => vocab::i("restsOn"),
            ClaimKind::Cost => vocab::i("accepts"),
        };
        match record.reason(kind) {
            Some(Reason::Own(text)) => {
                let claim = own_claim(key, kind);
                out.add(&claim, rdf_type(), kind.class());
                out.text(&claim, vocab::k("statement"), Some(text));
                out.add(&intent, link, claim);
            }
            Some(Reason::Shared(claim)) => {
                match shared_claim(format!("{}.{CLAIM}", slot(kind)), claim) {
                    Ok(claim) => out.add(&intent, link, claim),
                    Err(fault) => skipped.push(fault),
                }
            }
            None => {}
        }
    }
    if !record.threat_case_of.is_empty() {
        if matches!(record.threat, Some(Reason::Own(_))) {
            let (broader, faults) = shared_claims(THREAT_CASE_OF, &record.threat_case_of);
            skipped.extend(faults);
            for threat in broader {
                out.add(&own_claim(key, ClaimKind::Threat), vocab::k("caseOf"), threat);
            }
        } else {
            let (what, fix) = match &record.threat {
                Some(Reason::Shared(claim)) => (
                    "It is for a threat in the record's own words, and this record uses a claim that has a file of its own.",
                    format!(
                        "Take it out, and say it with case_of in {}.",
                        CatalogueFile::Claim(claim.clone()).path()
                    ),
                ),
                _ => (
                    "There is no threat for it to be about.",
                    "Add threat = \"TEXT\", or take it out.".into(),
                ),
            };
            skipped.push(Fault::in_field(THREAT_CASE_OF, what, fix));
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
        evidence_requirement(&mut out, &node, evidence);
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

    out.provenance(&graph, path.to_owned());

    Projected {
        quads: out.quads,
        refused,
        skipped,
    }
}

fn collect_records(
    files: &dyn FileGateway,
    dir: &Path,
    found: &mut Vec<PathBuf>,
) -> Result<(), Error> {
    for path in files.list(dir).map_err(|e| Error::io(dir, e))? {
        if files.is_folder(&path) {
            collect_records(files, &path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "toml") {
            found.push(path);
        }
    }
    Ok(())
}

/// The files under one folder of the catalogue, in order of key.
fn files_in(
    files: &dyn FileGateway,
    folder: &Path,
    named: impl Fn(String) -> CatalogueFile,
) -> Result<Vec<(CatalogueFile, PathBuf)>, Error> {
    let mut found = vec![];
    collect_records(files, folder, &mut found)?;
    let mut keyed: Vec<_> = found
        .into_iter()
        .filter_map(|path| {
            let relative = path.strip_prefix(folder).ok()?.with_extension("");
            let key = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            Some((named(key), path))
        })
        .collect();
    keyed.sort();
    Ok(keyed)
}

/// The name of every folder for a language pack, in order. A catalogue need not
/// have any.
pub(crate) fn pack_folders(
    files: &dyn FileGateway,
    atlas_root: &Path,
) -> Result<Vec<String>, Error> {
    let packs = atlas_root.join(PACKS);
    if !files.is_folder(&packs) {
        return Ok(vec![]);
    }
    let mut names = vec![];
    for path in files.list(&packs).map_err(|e| Error::io(&packs, e))? {
        if files.is_folder(&path) {
            names.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The files of a catalogue.
pub(crate) struct Files {
    /// Every claim file, then the records under the `intents/` at the root,
    /// then those of each pack, and then every `pack.toml`, each in order of
    /// key. No two are records of one intent.
    pub(crate) used: Vec<(CatalogueFile, PathBuf)>,
    /// The records that are not used, because an earlier one is of the same
    /// intent.
    pub(crate) unused: Vec<(CatalogueFile, Fault)>,
    /// Which file each record is in, and where a new one goes.
    pub(crate) homes: RecordHomes,
    /// The name of every folder for a pack.
    pub(crate) packs: Vec<String>,
}

/// The files under the atlas root. A catalogue need not have claims or packs,
/// and a pack need not have records or a `pack.toml`.
pub(crate) fn catalogue_files(files: &dyn FileGateway, atlas_root: &Path) -> Result<Files, Error> {
    let claims = atlas_root.join(CLAIMS);
    let mut used = if files.is_folder(&claims) {
        files_in(files, &claims, CatalogueFile::Claim)?
    } else {
        vec![]
    };
    let mut records = files_in(files, &atlas_root.join(INTENTS), |key| CatalogueFile::Intent {
        pack: None,
        key,
    })?;
    let packs = pack_folders(files, atlas_root)?;
    let mut with_records = BTreeSet::new();
    for pack in &packs {
        let folder = atlas_root.join(PACKS).join(pack).join(INTENTS);
        if files.is_folder(&folder) {
            with_records.insert(pack.clone());
            records.extend(files_in(files, &folder, |key| CatalogueFile::Intent {
                pack: Some(pack.clone()),
                key,
            })?);
        }
    }
    let mut homes = RecordHomes::new(with_records);
    let mut unused = vec![];
    for (file, path) in records {
        match homes.take(&file) {
            Ok(()) => used.push((file, path)),
            Err(fault) => unused.push((file, fault)),
        }
    }
    for pack in &packs {
        let path = atlas_root.join(PACKS).join(pack).join(PACK_FILE);
        // A link that leads nowhere is there too, and cannot be read.
        if files.is_there(&path) {
            used.push((CatalogueFile::Pack(pack.clone()), path));
        }
    }
    Ok(Files {
        used,
        unused,
        homes,
        packs,
    })
}

/// True when a folder has a folder of records.
pub(crate) fn has_records(files: &dyn FileGateway, folder: &Path) -> bool {
    files.is_folder(&folder.join(INTENTS))
}

/// True when a folder is that of a language pack.
pub(crate) fn is_pack(files: &dyn FileGateway, folder: &Path) -> bool {
    folder
        .parent()
        .filter(|packs| packs.ends_with(PACKS))
        .and_then(Path::parent)
        .is_some_and(|catalogue| has_records(files, catalogue))
}

/// Project every record, every claim file and every `pack.toml` under the atlas
/// root. A file that fails to parse is reported and skipped, and so is a record
/// of an intent that has one already. A missing `intents` directory is an error.
///
/// ```
/// use alloy_graph::{files::MemoryFiles, projection::project_atlas};
/// use std::path::Path;
///
/// let files = MemoryFiles::new([
///     ("/catalogue/intents/team/small-modules.toml", "title = \"Keep modules small\""),
///     ("/catalogue/intents/team/broken.toml", "title = "),
/// ]);
/// let projection = project_atlas(&files, Path::new("/catalogue"))?;
/// // A file that cannot be used is left out, and is not in the counts.
/// assert_eq!((projection.records, projection.claims), (1, 0));
/// assert_eq!(projection.failures[0].path, "intents/team/broken.toml");
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn project_atlas(files: &dyn FileGateway, atlas_root: &Path) -> Result<AtlasProjection, Error> {
    let mut projection = AtlasProjection::default();
    let found = catalogue_files(files, atlas_root)?;
    projection
        .failures
        .extend(found.unused.into_iter().map(|(file, fault)| ParseFailure {
            path: file.path(),
            message: fault.what,
        }));
    let known = Known {
        homes: found.homes,
        ecosystems: catalogue::declaration(files, atlas_root)
            .and_then(Result::ok)
            .and_then(|text| ecosystems::examine(&text).ok())
            .map(|(declared, _)| declared.names),
    };
    for (file, path) in found.used {
        let text = files.read(&path).map_err(|e| e.to_string());
        let outcome =
            text.as_ref().map_err(Clone::clone).and_then(|text| file.project(text, &known));
        match outcome {
            Ok(projected) => {
                let (count, warnings) = match file {
                    CatalogueFile::Claim(_) => (&mut projection.claims, &mut projection.warnings),
                    CatalogueFile::Intent { .. } => {
                        (&mut projection.records, &mut projection.warnings)
                    }
                    CatalogueFile::Pack(_) => {
                        (&mut projection.packs, &mut projection.pack_warnings)
                    }
                };
                *count += 1;
                warnings.extend(projected.warnings);
                projection.quads.extend(projected.quads);
            }
            Err(message) => projection.failures.push(ParseFailure {
                path: file.path(),
                message,
            }),
        }
        projection.texts.insert(file, text);
    }
    projection.warnings.extend(reasons_not_there(&projection.quads));
    projection.homes = known.homes;
    Ok(projection)
}

/// A warning for each intent that uses a claim file that is not there or could
/// not be read: without it the intent has a reason less, and nothing shows it.
fn reasons_not_there(quads: &[Quad]) -> Vec<String> {
    let mut read: HashSet<&NamedNode> = HashSet::new();
    for quad in quads.iter().filter(|quad| quad.predicate == vocab::rdf("type")) {
        if let NamedOrBlankNode::NamedNode(subject) = &quad.subject {
            read.insert(subject);
        }
    }
    let links = [vocab::i("restsOn"), vocab::i("accepts")];
    quads
        .iter()
        .filter(|quad| links.contains(&quad.predicate))
        .filter_map(|quad| {
            let (NamedOrBlankNode::NamedNode(intent), Term::NamedNode(claim)) =
                (&quad.subject, &quad.object)
            else {
                return None;
            };
            let key = vocab::shared_claim_key(claim).filter(|_| !read.contains(claim))?;
            let intent = vocab::key(intent, Kind::Intent)?;
            Some(format!("{intent}: The claim '{key}' that it uses could not be read."))
        })
        .collect()
}
