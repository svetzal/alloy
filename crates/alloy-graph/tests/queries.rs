//! Asking the store with SPARQL, and writing it out. The tests look into it so.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;
use alloy_graph::{
    Error,
    store::{ExportFormat, QueryOutcome},
    vocab,
};
use common::{INTENT, ask, build_fixture, column};

#[test]
fn import_provenance_is_reachable_by_sparql() {
    let store = build_fixture();
    let rows = store
        .query(&format!(
            "SELECT ?threat ?file ?revision ?time WHERE {{
               GRAPH ?g {{ {INTENT} i:restsOn ?claim . ?claim a k:Threat ; k:statement ?threat }}
               ?g a prov:Entity ; i:sourcePath ?file ; prov:wasGeneratedBy ?activity .
               ?activity a prov:Activity ; o:atRevision ?revision ; prov:startedAtTime ?time }}"
        ))
        .unwrap();
    let QueryOutcome::Solutions { variables, rows } = rows else {
        panic!("expected solutions");
    };
    assert_eq!(variables, ["threat", "file", "revision", "time"]);
    assert_eq!(rows.len(), 1);
    let cells: Vec<String> = rows[0]
        .iter()
        .map(|cell| match cell {
            Some(alloy_graph::model::Term::Literal(literal)) => literal.value().to_owned(),
            other => panic!("unexpected cell {other:?}"),
        })
        .collect();
    assert_eq!(
        cells,
        [
            "Logic tangled with effects is slow and fragile to test.",
            "intents/craftsperson/isolate-functional-core.toml",
            "abc123",
            "2026-12-01T09:30:00Z"
        ]
    );
}

#[test]
fn a_missing_atlas_revision_is_left_out() {
    let mut env = common::environment_on(&common::fixtures_in_memory());
    env.revisions = Box::new(common::FixedRevision::at(None));
    let store = alloy_graph::GraphStore::build(&common::fixture(), env).unwrap();
    assert!(ask(&store, "ASK { ?activity a prov:Activity ; prov:startedAtTime ?t }"));
    assert!(!ask(&store, "ASK { ?activity o:atRevision ?r }"));
}

#[test]
fn the_default_graph_is_the_union_unless_the_query_names_a_dataset() {
    let store = build_fixture();
    // The intent is in an import graph and the class label is in the ontology graph.
    assert!(ask(
        &store,
        &format!("ASK {{ {INTENT} a ?class . ?class rdfs:label 'Intent' }}")
    ));
    assert!(!ask(
        &store,
        &format!("ASK FROM <https://vetzal.com/id/graph/ontology> {{ {INTENT} a ?class }}")
    ));
}

#[test]
fn a_query_that_does_not_parse_is_a_query_error() {
    let store = build_fixture();
    assert!(matches!(store.query("SELEKT nothing"), Err(Error::Query(_))));
}

#[test]
fn a_construct_returns_triples() {
    let store = build_fixture();
    let outcome = store
        .query(&format!(
            "CONSTRUCT {{ {INTENT} rdfs:label ?t }} WHERE {{ {INTENT} dcterms:title ?t }}"
        ))
        .unwrap();
    let QueryOutcome::Graph(triples) = outcome else {
        panic!("expected a graph");
    };
    assert_eq!(triples.len(), 1);
    assert_eq!(triples[0].predicate, vocab::rdfs("label"));
}

#[test]
fn export_writes_every_graph_in_both_formats() {
    let store = build_fixture();
    let mut nquads = vec![];
    store.export(ExportFormat::NQuads, &mut nquads).unwrap();
    let nquads = String::from_utf8(nquads).unwrap();
    assert!(nquads.contains("<https://vetzal.com/id/graph/provenance>"));

    let mut trig = vec![];
    store.export(ExportFormat::TriG, &mut trig).unwrap();
    let trig = String::from_utf8(trig).unwrap();
    assert!(trig.contains("@prefix k: <https://vetzal.com/ns/knowledge#>"));
    assert_eq!(
        column(&store, "SELECT (COUNT(*) AS ?n) WHERE { GRAPH ?g { ?s ?p ?o } }")[0]
            .parse::<usize>()
            .unwrap(),
        nquads.lines().count()
    );
}
