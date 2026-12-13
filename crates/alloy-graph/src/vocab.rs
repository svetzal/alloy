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
use oxigraph::model::{Literal, NamedNode, Term};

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
    /// A change set, and the removals it records.
    ChangeSet,
    /// A named graph.
    Graph,
    /// An activity, such as an import.
    Activity,
    /// Anything else created in the Graph view.
    Resource,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 16] = [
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
        Self::ChangeSet,
        Self::Graph,
        Self::Activity,
        Self::Resource,
    ];

    /// The prefix of the kind's namespace.
    pub const fn prefix(self) -> &'static str {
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
            Self::ChangeSet => "changeset",
            Self::Graph => "graph",
            Self::Activity => "activity",
            Self::Resource => "resource",
        }
    }

    /// The namespace every identifier of the kind starts with.
    pub const fn namespace(self) -> &'static str {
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
            Self::ChangeSet => instance_namespace!("changeset"),
            Self::Graph => instance_namespace!("graph"),
            Self::Activity => instance_namespace!("activity"),
            Self::Resource => instance_namespace!("resource"),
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
pub const PREFIXES: [(&str, &str); 25] = [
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
    (Kind::ChangeSet.prefix(), Kind::ChangeSet.namespace()),
    (Kind::Graph.prefix(), Kind::Graph.namespace()),
    (Kind::Activity.prefix(), Kind::Activity.namespace()),
    (Kind::Resource.prefix(), Kind::Resource.namespace()),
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
pub fn k(local: &str) -> NamedNode {
    term(KNOWLEDGE_NS, local)
}

/// A term in the intent ontology.
pub fn i(local: &str) -> NamedNode {
    term(INTENT_NS, local)
}

/// A term in the observation ontology.
pub fn o(local: &str) -> NamedNode {
    term(OBSERVATION_NS, local)
}

/// A term in RDF.
pub fn rdf(local: &str) -> NamedNode {
    term(RDF_NS, local)
}

/// A term in RDF Schema.
pub fn rdfs(local: &str) -> NamedNode {
    term(RDFS_NS, local)
}

/// A term in XML Schema datatypes.
pub fn xsd(local: &str) -> NamedNode {
    term(XSD_NS, local)
}

/// A term in Dublin Core terms.
pub fn dcterms(local: &str) -> NamedNode {
    term(DCTERMS_NS, local)
}

/// A term in SKOS.
pub fn skos(local: &str) -> NamedNode {
    term(SKOS_NS, local)
}

/// A term in PROV-O.
pub fn prov(local: &str) -> NamedNode {
    term(PROV_NS, local)
}

/// The first part of the name of anything minted as local to a codebase. The
/// store uses it to send an edit to the repository's records.
pub const LOCAL_PART: &str = "local.";

/// The identifier of something that belongs to one codebase, such as its own
/// intent or the reason it gave for a decision.
pub fn local(kind: Kind, codebase: &NamedNode, parts: &[&str]) -> NamedNode {
    let owner = split(codebase).map_or("codebase", |(_, name)| name);
    let mut all = vec!["local", owner];
    all.extend(parts);
    instance(kind, &all)
}

/// True for the identifier of something that belongs to one codebase.
pub fn is_local(iri: &NamedNode) -> bool {
    split(iri).is_some_and(|(_, name)| name.starts_with(LOCAL_PART))
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// True when `local` can follow a prefix in Turtle with no escape: letters,
/// digits, `_`, `-` and `.`, not starting with `-` or `.`, not ending with
/// `.`, and with no empty part between dots. This is narrower than Turtle's
/// `PN_LOCAL`, which also takes other letters.
pub fn is_valid_local(local: &str) -> bool {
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
pub fn mint(kind: Kind, parts: &[&str]) -> Result<NamedNode, Error> {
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
pub fn slug(text: &str) -> String {
    let slug: String = text.trim().chars().map(|c| if is_name_char(c) { c } else { '-' }).collect();
    if slug.is_empty() { "x".into() } else { slug }
}

/// The identifier of a thing whose name is free text or is known to be safe.
/// Unlike [`mint`] this never fails: each segment goes through [`slug`].
pub fn instance(kind: Kind, parts: &[&str]) -> NamedNode {
    let mut local = parts_of(parts).map(slug).collect::<Vec<_>>().join(".");
    if local.starts_with('-') || local.is_empty() {
        local.insert(0, 'x');
    }
    NamedNode::new_unchecked(format!("{}{local}", kind.namespace()))
}

/// The kind and local name of an instance identifier.
pub fn split(iri: &NamedNode) -> Option<(Kind, &str)> {
    Kind::ALL
        .into_iter()
        .find_map(|kind| iri.as_str().strip_prefix(kind.namespace()).map(|local| (kind, local)))
}

/// The local name of an identifier of the given kind, with its parts joined
/// by `/` again. For an imported intent this is its record key.
pub fn key(iri: &NamedNode, kind: Kind) -> Option<String> {
    iri.as_str().strip_prefix(kind.namespace()).map(|local| local.replace('.', "/"))
}

/// The named graph that holds the ontologies.
pub fn ontology_graph() -> NamedNode {
    instance(Kind::Graph, &["ontology"])
}

/// The named graph that holds PROV-O statements about every other graph.
pub fn provenance_graph() -> NamedNode {
    instance(Kind::Graph, &["provenance"])
}

/// The named graph that holds category and tag concepts shared by records.
pub fn concepts_graph() -> NamedNode {
    instance(Kind::Graph, &["concepts"])
}

/// The named graph of one imported atlas record.
pub fn import_graph(key: &str) -> NamedNode {
    instance(Kind::Graph, &["import", key])
}

/// The named graph of one Turtle file of the open repository. `stem` is the
/// path under the repository's `.intent` folder without `.ttl`.
pub fn repository_graph(stem: &str) -> NamedNode {
    instance(Kind::Graph, &["repository", stem])
}

/// The activity that imported the atlas in this build.
pub fn import_activity() -> NamedNode {
    instance(Kind::Activity, &["import"])
}

/// The activity that read the open repository's records in this build.
pub fn repository_activity() -> NamedNode {
    instance(Kind::Activity, &["read-repository"])
}

/// The IRI of a change set. It is also the named graph of what it added.
pub fn change_set(id: &uuid::Uuid) -> NamedNode {
    instance(Kind::ChangeSet, &[&id.to_string()])
}

/// The record of one statement a change set removed. `index` counts from one.
pub fn removal(id: &uuid::Uuid, index: usize) -> NamedNode {
    instance(Kind::ChangeSet, &[&id.to_string(), "removal", &index.to_string()])
}

/// The property that states a revision pointer: one for a clean commit and
/// one for the pending next commit after a commit. `atlas` picks the pair an
/// observation uses for the atlas it was checked against.
pub fn revision_property(revision: &crate::Revision, atlas: bool) -> NamedNode {
    o(match (revision.is_clean(), atlas) {
        (true, false) => "atRevision",
        (false, false) => "nextAfterRevision",
        (true, true) => "atAtlasRevision",
        (false, true) => "nextAfterAtlasRevision",
    })
}

/// The agent node for a person or tool name.
pub fn agent(name: &str) -> NamedNode {
    instance(Kind::Agent, &[&name.trim().to_lowercase()])
}

/// Shorten an IRI with a known prefix, or return it in angle brackets.
///
/// An identifier is shortened only when its local name needs no
/// escape, so the result can be pasted into Turtle or SPARQL as it is.
pub fn compact(iri: &str) -> String {
    for (prefix, namespace) in PREFIXES {
        if let Some(local) = iri.strip_prefix(namespace)
            && !local.is_empty()
            && is_valid_local(local)
        {
            return format!("{prefix}:{local}");
        }
    }
    format!("<{iri}>")
}

/// Read an IRI a person typed: `<iri>`, a prefixed name such as `k:Claim`, or
/// a full IRI.
pub fn parse_iri(input: &str) -> Result<NamedNode, Error> {
    let text = input.trim();
    let invalid = || Error::InvalidTerm(format!("'{text}' is not an IRI or a known prefixed name"));
    if text.is_empty() {
        return Err(Error::InvalidTerm("an IRI is required".into()));
    }
    if let Some(inner) = text.strip_prefix('<').and_then(|rest| rest.strip_suffix('>')) {
        return NamedNode::new(inner).map_err(|_| invalid());
    }
    if let Some((prefix, local)) = text.split_once(':') {
        if let Some((_, namespace)) = PREFIXES.iter().find(|(known, _)| *known == prefix) {
            return NamedNode::new(format!("{namespace}{local}")).map_err(|_| invalid());
        }
        if !local.starts_with("//") && !prefix.eq_ignore_ascii_case("urn") {
            return Err(invalid());
        }
    }
    NamedNode::new(text).map_err(|_| invalid())
}

/// Build a literal from typed parts. A language tag and a datatype cannot be
/// combined.
pub fn build_literal(
    value: &str,
    datatype: Option<&NamedNode>,
    language: Option<&str>,
) -> Result<Literal, Error> {
    match (datatype, language.map(str::trim).filter(|tag| !tag.is_empty())) {
        (Some(_), Some(_)) => {
            Err(Error::InvalidTerm("give a datatype or a language tag, not both".into()))
        }
        (None, Some(tag)) => Literal::new_language_tagged_literal(value, tag)
            .map_err(|_| Error::InvalidTerm(format!("'{tag}' is not a language tag"))),
        (Some(datatype), None) => Ok(Literal::new_typed_literal(value, datatype.clone())),
        (None, None) => Ok(Literal::new_simple_literal(value)),
    }
}

/// A one-line rendering of a term for lists and logs.
pub fn display_term(term: &Term) -> String {
    match term {
        Term::NamedNode(node) => compact(node.as_str()),
        Term::Literal(literal) => {
            let mut text = format!("\"{}\"", literal.value().replace('\n', " "));
            if let Some(language) = literal.language() {
                text.push_str(&format!("@{language}"));
            } else if literal.datatype().as_str() != format!("{XSD_NS}string") {
                text.push_str(&format!("^^{}", compact(literal.datatype().as_str())));
            }
            text
        }
        other => other.to_string(),
    }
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
        assert_eq!(compact(intent.as_str()), "intent:craftsperson.rust.preserve-msrv");
        let claim = mint(Kind::Claim, &["craftsperson/rust/preserve-msrv", "threat"]).unwrap();
        assert_eq!(compact(claim.as_str()), "claim:craftsperson.rust.preserve-msrv.threat");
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
        assert_eq!(compact(agent("Stacey Vetzal").as_str()), "agent:stacey-vetzal");
    }

    #[test]
    fn an_identifier_that_was_not_minted_here_keeps_its_angle_brackets() {
        let odd = format!("{}has/slash", Kind::Intent.namespace());
        assert_eq!(compact(&odd), format!("<{odd}>"));
    }

    #[test]
    fn every_kind_has_its_own_prefix_and_namespace() {
        for kind in Kind::ALL {
            assert!(PREFIXES.contains(&(kind.prefix(), kind.namespace())), "{kind:?}");
            assert!(kind.namespace().ends_with(&format!("/{}/", kind.prefix())));
        }
    }

    #[test]
    fn typed_iris_accept_prefixed_names_brackets_and_full_iris() {
        assert_eq!(parse_iri("k:Claim").unwrap(), k("Claim"));
        assert_eq!(parse_iri(" <http://example.com/a> ").unwrap().as_str(), "http://example.com/a");
        assert_eq!(
            parse_iri("https://example.com/a#b").unwrap().as_str(),
            "https://example.com/a#b"
        );
        assert_eq!(parse_iri("urn:isbn:1").unwrap().as_str(), "urn:isbn:1");
    }

    #[test]
    fn typed_iris_reject_unknown_prefixes_and_plain_words() {
        for (input, reason) in [
            ("", "an IRI is required"),
            ("nope:Thing", "'nope:Thing' is not an IRI or a known prefixed name"),
            ("just words", "'just words' is not an IRI or a known prefixed name"),
            ("<not an iri>", "'<not an iri>' is not an IRI or a known prefixed name"),
        ] {
            assert_eq!(parse_iri(input).unwrap_err().to_string(), reason);
        }
    }

    #[test]
    fn compact_names_expand_back_to_the_same_iri() {
        for iri in [
            k("Claim"),
            i("restsOn"),
            instance(Kind::Intent, &["a/b"]),
            dcterms("title"),
        ] {
            assert_eq!(parse_iri(&compact(iri.as_str())).unwrap(), iri);
        }
        assert_eq!(compact("http://example.com/x"), "<http://example.com/x>");
    }

    #[test]
    fn literals_take_a_datatype_or_a_language_but_not_both() {
        let integer = xsd("integer");
        assert_eq!(
            build_literal("5", Some(&integer), None).unwrap().to_string(),
            format!("\"5\"^^{integer}")
        );
        assert_eq!(build_literal("chat", None, Some("fr")).unwrap().to_string(), "\"chat\"@fr");
        assert_eq!(build_literal("plain", None, Some("  ")).unwrap().to_string(), "\"plain\"");
        for (datatype, language, reason) in [
            (Some(&integer), "en", "give a datatype or a language tag, not both"),
            (None, "not a tag", "'not a tag' is not a language tag"),
        ] {
            let error = build_literal("x", datatype, Some(language)).unwrap_err();
            assert_eq!(error.to_string(), reason);
        }
    }

    #[test]
    fn terms_display_on_one_line() {
        assert_eq!(display_term(&k("Claim").into()), "k:Claim");
        assert_eq!(display_term(&Literal::new_simple_literal("a\nb").into()), "\"a b\"");
        assert_eq!(display_term(&Literal::from(true).into()), "\"true\"^^xsd:boolean");
    }
}
