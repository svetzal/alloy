//! Namespaces, term constructors, identifier minting and prefixed-name
//! handling.
//!
//! The base IRIs below are provisional. Each is spelled once, here, and nothing
//! else in the repository spells them out: the ontology files receive their
//! `k:`, `i:` and `o:` prefixes from here when they are loaded.
//!
//! Instance identifiers have one namespace per kind of thing, and a local name
//! that joins its parts with a dot, such as
//! `intent:craftsperson.rust.preserve-msrv`. Every minted local name is a
//! Turtle `PN_LOCAL` that needs no escape, so every identifier can be written
//! as a prefixed name.
use crate::error::Error;
use oxigraph::model::NamedNode;

/// Provisional namespace of the knowledge ontology (prefix `k`).
pub const KNOWLEDGE_NS: &str = "https://vetzal.com/ns/knowledge#";
/// Provisional namespace of the intent ontology (prefix `i`).
pub const INTENT_NS: &str = "https://vetzal.com/ns/intent#";
/// Provisional namespace of the observation ontology (prefix `o`).
pub const OBSERVATION_NS: &str = "https://vetzal.com/ns/observation#";

/// The namespace of one kind of instance, under the provisional instance base.
macro_rules! instance_namespace {
    ($kind:literal) => {
        concat!("https://vetzal.com/id/", $kind, "/")
    };
}

/// The kinds of thing an instance identifier can name. Each has its own
/// namespace and its own prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// An intent, shared or local to a codebase.
    Intent,
    /// A claim.
    Claim,
    /// A capability an intent pursues.
    Capability,
    /// A category or tag.
    Concept,
    /// An evidence requirement.
    Evidence,
    /// An example.
    Example,
    /// A source an intent was derived from.
    Source,
    /// A codebase.
    Codebase,
    /// An observation.
    Observation,
    /// A measure of an observation.
    Measure,
    /// A finding of an observation.
    Finding,
    /// A person or a tool.
    Agent,
    /// A named graph.
    Graph,
    /// An activity, such as an import.
    Activity,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 14] = [
        Self::Intent,
        Self::Claim,
        Self::Capability,
        Self::Concept,
        Self::Evidence,
        Self::Example,
        Self::Source,
        Self::Codebase,
        Self::Observation,
        Self::Measure,
        Self::Finding,
        Self::Agent,
        Self::Graph,
        Self::Activity,
    ];

    /// The prefix of the kind's namespace.
    pub(crate) const fn prefix(self) -> &'static str {
        match self {
            Self::Intent => "intent",
            Self::Claim => "claim",
            Self::Capability => "capability",
            Self::Concept => "concept",
            Self::Evidence => "evidence",
            Self::Example => "example",
            Self::Source => "source",
            Self::Codebase => "codebase",
            Self::Observation => "observation",
            Self::Measure => "measure",
            Self::Finding => "finding",
            Self::Agent => "agent",
            Self::Graph => "graph",
            Self::Activity => "activity",
        }
    }

    /// The namespace every identifier of the kind starts with.
    pub(crate) const fn namespace(self) -> &'static str {
        match self {
            Self::Intent => instance_namespace!("intent"),
            Self::Claim => instance_namespace!("claim"),
            Self::Capability => instance_namespace!("capability"),
            Self::Concept => instance_namespace!("concept"),
            Self::Evidence => instance_namespace!("evidence"),
            Self::Example => instance_namespace!("example"),
            Self::Source => instance_namespace!("source"),
            Self::Codebase => instance_namespace!("codebase"),
            Self::Observation => instance_namespace!("observation"),
            Self::Measure => instance_namespace!("measure"),
            Self::Finding => instance_namespace!("finding"),
            Self::Agent => instance_namespace!("agent"),
            Self::Graph => instance_namespace!("graph"),
            Self::Activity => instance_namespace!("activity"),
        }
    }
}

/// RDF namespace.
pub const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// RDF Schema namespace.
pub const RDFS_NS: &str = "http://www.w3.org/2000/01/rdf-schema#";
/// XML Schema datatypes namespace.
pub const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema#";
/// Dublin Core terms namespace.
pub const DCTERMS_NS: &str = "http://purl.org/dc/terms/";
/// SKOS namespace.
pub const SKOS_NS: &str = "http://www.w3.org/2004/02/skos/core#";
/// PROV-O namespace.
pub const PROV_NS: &str = "http://www.w3.org/ns/prov#";

/// Prefixes used to shorten IRIs for display, to expand typed names, and
/// declared in every query and every export.
pub const PREFIXES: [(&str, &str); 23] = [
    ("k", KNOWLEDGE_NS),
    ("i", INTENT_NS),
    ("o", OBSERVATION_NS),
    (Kind::Intent.prefix(), Kind::Intent.namespace()),
    (Kind::Claim.prefix(), Kind::Claim.namespace()),
    (Kind::Capability.prefix(), Kind::Capability.namespace()),
    (Kind::Concept.prefix(), Kind::Concept.namespace()),
    (Kind::Evidence.prefix(), Kind::Evidence.namespace()),
    (Kind::Example.prefix(), Kind::Example.namespace()),
    (Kind::Source.prefix(), Kind::Source.namespace()),
    (Kind::Codebase.prefix(), Kind::Codebase.namespace()),
    (Kind::Observation.prefix(), Kind::Observation.namespace()),
    (Kind::Measure.prefix(), Kind::Measure.namespace()),
    (Kind::Finding.prefix(), Kind::Finding.namespace()),
    (Kind::Agent.prefix(), Kind::Agent.namespace()),
    (Kind::Graph.prefix(), Kind::Graph.namespace()),
    (Kind::Activity.prefix(), Kind::Activity.namespace()),
    ("rdf", RDF_NS),
    ("rdfs", RDFS_NS),
    ("xsd", XSD_NS),
    ("dcterms", DCTERMS_NS),
    ("skos", SKOS_NS),
    ("prov", PROV_NS),
];

fn term(namespace: &str, local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{namespace}{local}"))
}

/// A term in the knowledge ontology.
///
/// ```
/// use alloy_graph::vocab;
///
/// assert_eq!(vocab::k("Threat").as_str(), "https://vetzal.com/ns/knowledge#Threat");
/// ```
pub fn k(local: &str) -> NamedNode {
    term(KNOWLEDGE_NS, local)
}

/// A term in the intent ontology.
///
/// ```
/// use alloy_graph::vocab;
///
/// assert_eq!(vocab::i("restsOn").as_str(), "https://vetzal.com/ns/intent#restsOn");
/// ```
pub fn i(local: &str) -> NamedNode {
    term(INTENT_NS, local)
}

/// A term in the observation ontology.
///
/// ```
/// use alloy_graph::vocab;
///
/// assert_eq!(vocab::o("observedAt").as_str(), "https://vetzal.com/ns/observation#observedAt");
/// ```
pub fn o(local: &str) -> NamedNode {
    term(OBSERVATION_NS, local)
}

/// A term in RDF.
///
/// ```
/// use alloy_graph::vocab;
///
/// assert_eq!(vocab::rdf("type").as_str(), "http://www.w3.org/1999/02/22-rdf-syntax-ns#type");
/// ```
pub fn rdf(local: &str) -> NamedNode {
    term(RDF_NS, local)
}

/// A term in RDF Schema.
///
/// ```
/// use alloy_graph::vocab;
///
/// assert_eq!(vocab::rdfs("label").as_str(), "http://www.w3.org/2000/01/rdf-schema#label");
/// ```
pub fn rdfs(local: &str) -> NamedNode {
    term(RDFS_NS, local)
}

/// A term in XML Schema datatypes.
pub(crate) fn xsd(local: &str) -> NamedNode {
    term(XSD_NS, local)
}

/// A term in Dublin Core terms.
///
/// ```
/// use alloy_graph::vocab;
///
/// assert_eq!(vocab::dcterms("title").as_str(), "http://purl.org/dc/terms/title");
/// ```
pub fn dcterms(local: &str) -> NamedNode {
    term(DCTERMS_NS, local)
}

/// A term in SKOS.
pub(crate) fn skos(local: &str) -> NamedNode {
    term(SKOS_NS, local)
}

/// A term in PROV-O.
pub(crate) fn prov(local: &str) -> NamedNode {
    term(PROV_NS, local)
}

/// The first part of the name of anything minted as local to a codebase. The
/// store uses it to send an edit to the repository's records, so no shared
/// intent has a name that starts with it.
pub const LOCAL_PART: &str = "local.";

/// [`LOCAL_PART`] as the first folder of a key.
const LOCAL_FOLDER: &str = "local";

/// The identifier of something that belongs to one codebase, such as its own
/// intent or the reason it gave for a decision.
pub(crate) fn local(kind: Kind, codebase: &NamedNode, parts: &[&str]) -> NamedNode {
    let owner = split(codebase).map_or("codebase", |(_, name)| name);
    let mut all = vec![LOCAL_FOLDER, owner];
    all.extend(parts);
    instance(kind, &all)
}

/// True for the identifier of something that belongs to one codebase.
pub(crate) fn is_local(iri: &NamedNode) -> bool {
    split(iri).is_some_and(|(_, name)| name.starts_with(LOCAL_PART))
}

/// The first part of the name of a claim that has its own file in the
/// catalogue. The claims of an intent are named after the intent, so no intent
/// has a name that starts with it.
const SHARED_PART: &str = "claims";

/// The identifier of the claim in a file of its own. `key` is the path of the
/// file under `claims/` without `.toml`, which is in a folder there.
///
/// ```
/// use alloy_graph::vocab;
///
/// // The claim in claims/comprehension/purpose.toml.
/// let claim = vocab::shared_claim("comprehension/purpose")?;
/// assert_eq!(claim.as_str(), "https://vetzal.com/id/claim/claims.comprehension.purpose");
///
/// // It has to be in a folder, and nothing is renamed to make a key fit.
/// assert!(vocab::shared_claim("purpose").is_err());
/// assert!(vocab::shared_claim("comprehension/the purpose").is_err());
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn shared_claim(key: &str) -> Result<NamedNode, Error> {
    if !key.contains('/') {
        return Err(Error::InvalidTerm(format!(
            "'{key}' cannot name a claim: say which folder it is in, as in folder/name"
        )));
    }
    mint(Kind::Claim, &[key])?;
    mint(Kind::Claim, &[SHARED_PART, key])
}

/// The key of a claim that has a file of its own.
///
/// ```
/// use alloy_graph::vocab::{self, Kind};
///
/// let shared = vocab::shared_claim("comprehension/purpose")?;
/// assert_eq!(vocab::shared_claim_key(&shared).as_deref(), Some("comprehension/purpose"));
///
/// // A claim in the words of one intent has no file of its own.
/// let own = vocab::instance(Kind::Claim, &["team/say-why", "threat"]);
/// assert_eq!(vocab::shared_claim_key(&own), None);
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn shared_claim_key(claim: &NamedNode) -> Option<String> {
    let name = key(claim, Kind::Claim)?;
    Some(name.strip_prefix(SHARED_PART)?.strip_prefix('/')?.to_owned())
}

/// The first part of the name of a check that a language pack has of an intent.
/// The evidence of an intent's own record is named after the intent, so no
/// intent has a name that starts with it.
const PACK_PART: &str = "packs";

/// The identifier of a check of a language pack: the place it has among the
/// checks that the pack has of the intent.
pub(crate) fn pack_evidence(pack: &str, intent_key: &str, place: usize) -> NamedNode {
    instance(Kind::Evidence, &[PACK_PART, pack, intent_key, &place.to_string()])
}

/// The language pack that a piece of evidence is from. `None` when it is from
/// the record of the intent.
pub(crate) fn pack_of(evidence: &NamedNode) -> Option<String> {
    let name = key(evidence, Kind::Evidence)?;
    let (pack, _) = name.strip_prefix(PACK_PART)?.strip_prefix('/')?.split_once('/')?;
    Some(pack.to_owned())
}

/// What the parts of an intent of this key would have names that are kept for,
/// when they would.
pub(crate) fn kept_for(key: &str) -> Option<&'static str> {
    match key.split('/').next() {
        Some(SHARED_PART) => Some("the claims with a file of their own"),
        Some(PACK_PART) => Some("the checks of language packs"),
        Some(LOCAL_FOLDER) => Some("a codebase's own intents"),
        _ => None,
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// True when `local` can follow a prefix in Turtle with no escape: letters,
/// digits, `_`, `-` and `.`, not starting with `-` or `.`, not ending with
/// `.`, and with no empty part between dots. This is narrower than Turtle's
/// `PN_LOCAL`, which also takes other letters.
pub(crate) fn is_valid_local(local: &str) -> bool {
    !local.starts_with('-')
        && !local.is_empty()
        && local.split('.').all(|part| !part.is_empty() && part.chars().all(is_name_char))
}

fn parts_of<'a>(parts: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    parts.iter().flat_map(|part| part.split('/'))
}

/// Mint the identifier of a thing from the parts of its name. A part may hold
/// several path segments separated by `/`, as a record key does. The segments
/// are joined with a dot. Fails when a segment is empty or has a character
/// other than a letter, a digit, `_` or `-`, so nothing is silently renamed.
pub(crate) fn mint(kind: Kind, parts: &[&str]) -> Result<NamedNode, Error> {
    let local = parts_of(parts).collect::<Vec<_>>().join(".");
    let whole_segments = parts_of(parts).all(|segment| !segment.contains('.'));
    if whole_segments && is_valid_local(&local) {
        Ok(NamedNode::new_unchecked(format!("{}{local}", kind.namespace())))
    } else {
        Err(Error::InvalidTerm(format!(
            "'{}' cannot be an identifier: use letters, digits, '_' and '-' only",
            parts.join("/")
        )))
    }
}

/// Text as one part of an identifier: every other character becomes `-`.
/// Different text can give the same part, so use this for names, not for keys.
pub(crate) fn slug(text: &str) -> String {
    let slug: String = text.trim().chars().map(|c| if is_name_char(c) { c } else { '-' }).collect();
    if slug.is_empty() { "x".into() } else { slug }
}

/// The identifier of a thing whose name is free text or is known to be safe.
/// This never fails: a character that an identifier cannot have becomes `-`.
///
/// ```
/// use alloy_graph::vocab::{self, Kind};
///
/// // A part can be a whole key: its folders are joined with dots.
/// let threat = vocab::instance(Kind::Claim, &["team/rust/say-why", "threat"]);
/// assert_eq!(threat.as_str(), "https://vetzal.com/id/claim/team.rust.say-why.threat");
///
/// // Different text can give the same identifier.
/// let agent = vocab::instance(Kind::Agent, &["Build robot"]);
/// assert_eq!(agent.as_str(), "https://vetzal.com/id/agent/Build-robot");
/// assert_eq!(agent, vocab::instance(Kind::Agent, &["Build-robot"]));
/// ```
pub fn instance(kind: Kind, parts: &[&str]) -> NamedNode {
    let mut local = parts_of(parts).map(slug).collect::<Vec<_>>().join(".");
    if local.starts_with('-') || local.is_empty() {
        local.insert(0, 'x');
    }
    NamedNode::new_unchecked(format!("{}{local}", kind.namespace()))
}

/// The kind and local name of an instance identifier.
pub(crate) fn split(iri: &NamedNode) -> Option<(Kind, &str)> {
    Kind::ALL
        .into_iter()
        .find_map(|kind| iri.as_str().strip_prefix(kind.namespace()).map(|local| (kind, local)))
}

/// The local name of an identifier of the given kind, with its parts joined
/// by `/` again. For an imported intent this is its record key.
///
/// ```
/// use alloy_graph::vocab::{self, Kind};
///
/// let intent = vocab::instance(Kind::Intent, &["team/rust/say-why"]);
/// assert_eq!(vocab::key(&intent, Kind::Intent).as_deref(), Some("team/rust/say-why"));
///
/// // There is no key when the identifier is of another kind.
/// assert_eq!(vocab::key(&intent, Kind::Claim), None);
/// ```
pub fn key(iri: &NamedNode, kind: Kind) -> Option<String> {
    iri.as_str().strip_prefix(kind.namespace()).map(|local| local.replace('.', "/"))
}

/// The named graph that holds the ontologies.
pub(crate) fn ontology_graph() -> NamedNode {
    instance(Kind::Graph, &["ontology"])
}

/// The named graph that holds PROV-O statements about every other graph.
pub(crate) fn provenance_graph() -> NamedNode {
    instance(Kind::Graph, &["provenance"])
}

/// The named graph that holds category and tag concepts shared by records.
pub(crate) fn concepts_graph() -> NamedNode {
    instance(Kind::Graph, &["concepts"])
}

/// The named graph of one imported atlas record.
pub(crate) fn import_graph(key: &str) -> NamedNode {
    instance(Kind::Graph, &["import", key])
}

/// The named graph of one claim file of the catalogue.
pub(crate) fn claim_graph(key: &str) -> NamedNode {
    instance(Kind::Graph, &["claims", key])
}

/// The named graph of one language pack of the catalogue.
pub(crate) fn pack_graph(pack: &str) -> NamedNode {
    instance(Kind::Graph, &["packs", pack])
}

/// The named graph of one Turtle file of the open repository. `stem` is the
/// path under the repository's `.intent` folder without `.ttl`.
pub(crate) fn repository_graph(stem: &str) -> NamedNode {
    instance(Kind::Graph, &["repository", stem])
}

/// The activity that imported the atlas in this build.
pub(crate) fn import_activity() -> NamedNode {
    instance(Kind::Activity, &["import"])
}

/// The activity that read the open repository's records in this build.
pub(crate) fn repository_activity() -> NamedNode {
    instance(Kind::Activity, &["read-repository"])
}

/// The property that states a revision pointer: one for a clean commit and
/// one for the pending next commit after a commit. `atlas` picks the pair an
/// observation uses for the atlas it was checked against.
pub(crate) fn revision_property(revision: &crate::Revision, atlas: bool) -> NamedNode {
    o(match (revision.is_clean(), atlas) {
        (true, false) => "atRevision",
        (false, false) => "nextAfterRevision",
        (true, true) => "atAtlasRevision",
        (false, true) => "nextAfterAtlasRevision",
    })
}

/// The agent node for a person or tool name.
pub(crate) fn agent(name: &str) -> NamedNode {
    instance(Kind::Agent, &[&name.trim().to_lowercase()])
}

/// The `@prefix` lines the ontology files rely on the loader to supply.
pub(crate) fn ontology_prefix_header() -> String {
    format!(
        "@prefix k: <{KNOWLEDGE_NS}> .\n@prefix i: <{INTENT_NS}> .\n@prefix o: <{OBSERVATION_NS}> .\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minted_identifier_joins_its_parts_with_dots_under_the_namespace_of_its_kind() {
        let intent = mint(Kind::Intent, &["craftsperson/rust/preserve-msrv"]).unwrap();
        assert_eq!(intent.as_str(), "https://vetzal.com/id/intent/craftsperson.rust.preserve-msrv");
        let claim = mint(Kind::Claim, &["craftsperson/rust/preserve-msrv", "threat"]).unwrap();
        assert_eq!(key(&intent, Kind::Intent).unwrap(), "craftsperson/rust/preserve-msrv");
        assert_eq!(key(&intent, Kind::Claim), None);
        assert_eq!(split(&claim), Some((Kind::Claim, "craftsperson.rust.preserve-msrv.threat")));
    }

    #[test]
    fn minting_refuses_a_name_that_would_need_an_escape() {
        for bad in [
            "has space",
            "a.b",
            "",
            "a//b",
            "-leading",
            "caf\u{e9}",
            "a/b/",
            "x%20y",
            "c++",
        ] {
            assert_eq!(
                mint(Kind::Intent, &[bad]).unwrap_err().to_string(),
                format!("'{bad}' cannot be an identifier: use letters, digits, '_' and '-' only")
            );
        }
        for good in ["a", "9lives", "_x", "a-b_c", "a/b-c/d", "trailing-"] {
            assert!(mint(Kind::Intent, &[good]).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn a_claim_with_its_own_file_has_a_name_that_no_claim_of_an_intent_can_have() {
        let claim = shared_claim("comprehensibility/purpose").unwrap();
        assert_eq!(claim.as_str(), "https://vetzal.com/id/claim/claims.comprehensibility.purpose");
        assert_eq!(shared_claim_key(&claim).unwrap(), "comprehensibility/purpose");
        let of_an_intent = mint(Kind::Claim, &["comprehensibility/purpose", "threat"]).unwrap();
        assert_eq!(shared_claim_key(&of_an_intent), None);
        assert!(kept_for("claims/purpose").is_some() && kept_for("claimsmaking/a").is_none());
        let said = |bad: &str| shared_claim(bad).unwrap_err().to_string();
        for bad in ["purpose", ""] {
            assert_eq!(
                said(bad),
                format!(
                    "'{bad}' cannot name a claim: say which folder it is in, as in folder/name"
                )
            );
        }
        for bad in ["a/b c", "a/b.toml", "/b", "a/"] {
            assert_eq!(
                said(bad),
                format!("'{bad}' cannot be an identifier: use letters, digits, '_' and '-' only")
            );
        }
    }

    #[test]
    fn a_check_of_a_pack_has_a_name_that_no_evidence_of_an_intent_can_have() {
        let check = pack_evidence("rust", "team/say-why", 2);
        assert_eq!(check.as_str(), "https://vetzal.com/id/evidence/packs.rust.team.say-why.2");
        assert_eq!(pack_of(&check).unwrap(), "rust");
        for own in ["team/say-why/1", "packsaddle/rust/a/1", "packs"] {
            assert_eq!(pack_of(&mint(Kind::Evidence, &[own]).unwrap()), None, "{own}");
        }
        assert_eq!(pack_of(&mint(Kind::Intent, &["packs/rust/a"]).unwrap()), None);
        assert!(kept_for("packs/a").is_some() && kept_for("packsaddle/a").is_none());
    }

    #[test]
    fn what_is_local_to_a_codebase_has_a_name_that_no_shared_intent_can_have() {
        for key in ["local/a", "local/rust/a"] {
            assert!(is_local(&mint(Kind::Intent, &[key]).unwrap()), "{key}");
            assert!(kept_for(key).is_some(), "{key}");
        }
        for key in ["locale/a", "team/local/a"] {
            assert!(!is_local(&mint(Kind::Intent, &[key]).unwrap()), "{key}");
            assert_eq!(kept_for(key), None, "{key}");
        }
    }

    #[test]
    fn a_slugged_identifier_is_always_a_valid_local_name() {
        for text in [
            "",
            " ",
            "has space",
            "a.b",
            "-x",
            "c++",
            "Stacey Vetzal",
            "a//b",
            "\u{e9}t\u{e9}",
            ".",
        ] {
            let iri = instance(Kind::Agent, &[text]);
            let (kind, local) = split(&iri).unwrap();
            assert_eq!(kind, Kind::Agent);
            assert!(is_valid_local(local), "{text:?} gave {local:?}");
        }
    }

    #[test]
    fn every_kind_has_its_own_prefix_and_namespace() {
        for kind in Kind::ALL {
            assert!(PREFIXES.contains(&(kind.prefix(), kind.namespace())), "{kind:?}");
            assert!(kind.namespace().ends_with(&format!("/{}/", kind.prefix())));
        }
    }
}
